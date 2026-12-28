"""Conversion from checked native model descriptors with shared per-call budgets."""
from __future__ import annotations
import functools
import pathlib
from collections.abc import Callable
from typing import Any, Generic, TypeVar, cast, TYPE_CHECKING, NoReturn
if TYPE_CHECKING or __package__:
    from . import json_rows, json_runtime as J, models as M, validation as V
else:
    import json_rows
    import json_runtime as J
    import models as M
    import validation as V

T = TypeVar('T')

class CodecError(Exception):
    def __init__(self, kind: str, source: str, path: str, message: str) -> None:
        super().__init__(f'{kind} at {source} {path}: {message}')
        self.kind, self.source, self.path, self.message = kind, source, path, message

@functools.lru_cache(maxsize=1)
def _plan() -> dict[str, Any]:
    return json_rows.read(pathlib.Path(__file__).with_name('codec-plan.json'))

def _json_limits() -> J.JsonLimits:
    return J.JsonLimits(**_plan()['json'])

class _Unusual(Exception):
    """This value needs the full conversion, to convert it or to say what is wrong."""

_Reader = Callable[[Any, V.ValidationSession], Any]

def _read_json(value: Any, session: V.ValidationSession) -> Any:
    return value

def _read_int(value: Any, session: V.ValidationSession) -> int:
    if type(value) is not J.JsonNumber: raise _Unusual
    return value.to_int(4096)

def _reads(native: type) -> _Reader:
    def read(value: Any, session: V.ValidationSession) -> Any:
        if type(value) is not native: raise _Unusual
        return value
    return read

_PRIMITIVES: dict[str, _Reader] = {
    'str': _reads(str), 'bool': _reads(bool), 'int': _read_int, '_json.JsonNumber': _reads(J.JsonNumber),
    'type(None)': _reads(type(None)), 'types.NoneType': _reads(type(None)),
}

class _Readers(dict[str, _Reader]):
    """Converts a checked document that ``parse_json`` made, without paths or budgets.

    Each model becomes a function when a value first needs it. The document
    belongs to this call, so its parts move into the result without a copy. The
    full conversion takes over from the start if a value isn't as expected.
    """
    def __missing__(self, name: str) -> _Reader:
        descriptor = _plan()['models'][name]
        return self.setdefault(name,self.type(descriptor['type']) if descriptor['kind'] == 'alias' else self.object(name,descriptor))

    def type(self, ty: dict[str, Any]) -> _Reader:
        kind = ty['kind']
        if kind == 'json': return _read_json
        if kind == 'primitive' and ty['name'] in _PRIMITIVES: return _PRIMITIVES[ty['name']]
        if kind == 'named':
            name = ty['name']
            return lambda value,session: self[name](value,session)
        if kind == 'literal': return self.literal(ty['values'])
        if kind == 'union': return self.union(ty['alternatives'])
        if kind in ('nullable','list','map'):
            inner = self.type(ty['inner'])
            if kind == 'nullable': return lambda value,session: None if value is None else inner(value,session)
            if kind == 'list':
                def read_list(value: Any, session: V.ValidationSession) -> Any:
                    if type(value) is not list: raise _Unusual
                    return [inner(item,session) for item in value]
                return read_list
            def read_map(value: Any, session: V.ValidationSession) -> Any:
                if type(value) is not dict: raise _Unusual
                return {key: inner(item,session) for key,item in value.items()}
            return read_map
        def unknown(value: Any, session: V.ValidationSession) -> Any: raise _Unusual
        return unknown

    def literal(self, values: list[Any]) -> _Reader:
        # The type is part of the key, because True == 1.
        known = {(type(value),value): value for value in values if type(value) in (str,bool,int,type(None))}
        def read(value: Any, session: V.ValidationSession) -> Any:
            if type(value) is J.JsonNumber: value = value.to_int(4096)
            if type(value) not in (str,bool,int,type(None)): raise _Unusual
            key = type(value),value
            if key not in known: raise _Unusual
            return known[key]
        return read

    def union(self, alternatives: list[dict[str, Any]]) -> _Reader:
        branches = [(alternative['root'],self.type(alternative['type'])) for alternative in alternatives]
        def read(value: Any, session: V.ValidationSession) -> Any:
            for root,reader in branches:
                answer = session.decide(root,value)
                if answer is None: raise _Unusual
                if answer: return reader(value,session)
            raise _Unusual
        return read

    def object(self, name: str, descriptor: dict[str, Any]) -> _Reader:
        cls = getattr(M,name)
        types = {field['wire']: field for field in descriptor['fields']}
        required = frozenset(field['wire'] for field in descriptor['fields'] if field['required'])
        extra = None if descriptor['extras'] is None else self.type(descriptor['extras'])
        fields: dict[str, tuple[str | None, _Reader]] = {}
        def read(value: Any, session: V.ValidationSession) -> Any:
            if type(value) is not dict or not value.keys() >= required: raise _Unusual
            output: dict[str, Any] = {}
            extras: dict[str, Any] = {}
            for key,item in value.items():
                field = fields.get(key)
                if field is None:
                    if key not in types:
                        if extra is None: raise _Unusual
                        extras[key] = extra(item,session)
                        continue
                    declared = types[key]
                    field = fields[key] = (None if declared['fixed'] else declared['name'],self.type(declared['type']))
                converted = field[1](item,session)
                if field[0] is not None: output[field[0]] = converted
            result = cls(**output)
            if extras: result._extra_fields.update(extras)
            return result
        return read

_readers = _Readers()

def _decode_quickly(name: str, value: Any) -> Any:
    # A small budget asks for the full conversion, which counts each step.
    if _plan()['maxSteps'] < 1 << 20 or _plan()['maxDepth'] < 64: raise _Unusual
    session = V.ValidationSession()
    if not session.decide(_plan()['models'][name]['root'],value): raise _Unusual
    try: return _readers[name](value,session)
    except (J.JsonError,RecursionError): raise _Unusual from None

class _Context:
    def __init__(self, name: str) -> None:
        self.plan = _plan()
        self.validation = V.ValidationSession()
        self.remaining: int = self.plan['maxSteps']
        self.active: set[int] = set()
        self.location: dict[str, Any] = self.plan['models'][name]['source']
        self.source: str = self.location['document'] + '#' + self.location['pointer']
        self.json_limits = _json_limits()
    def step(self, path: str, depth: int, count: int = 1) -> None:
        self.remaining -= count
        if self.remaining < 0 or depth > self.plan['maxDepth']:
            raise CodecError('resource', self.source, path, 'conversion budget exhausted')
    def fail(self, path: str, message: str) -> NoReturn:
        raise CodecError('conversion', self.source, path, message)
    def check(self, index: int, value: Any) -> None:
        try:
            self.validation.check(index, value)
        except V.ValidationError as error:
            raise CodecError('resource' if error.kind == 'evaluation_failure' else 'invalid',error.source,error.instance_path,error.message) from error
    def equal(self, left: Any, right: Any, path: str) -> bool:
        try:
            return self.validation.equal(left,right,self.location,path)
        except V.ValidationError as error:
            raise CodecError('resource' if error.kind == 'evaluation_failure' else 'invalid',error.source,error.instance_path,error.message) from error
    def text(self, value: str, path: str, depth: int) -> None:
        self.step(path,depth,len(value))
        if not value.isascii():
            try: extra = len(value.encode('utf-8','strict')) - len(value)
            except UnicodeEncodeError: self.fail(path,'string contains a lone surrogate')
            self.step(path,depth,extra)
    def charge_json(self, value: Any, path: str, depth: int) -> None:
        self.step(path,depth)
        kind = type(value)
        if kind is str: self.text(value,path,depth)
        elif kind is J.JsonNumber: self.text(value.token,path,depth)
        elif kind is int: self.step(path,depth,max(1,value.bit_length() // 3 + 1))
        elif kind is list or kind is dict:
            marker = id(value)
            if marker in self.active: self.fail(path,'cyclic JSON value')
            self.active.add(marker)
            try:
                if kind is list:
                    for index,item in enumerate(value): self.charge_json(item,_child(path,str(index)),depth + 1)
                else:
                    for key,item in value.items():
                        if type(key) is not str: self.fail(path,'object key is not a string')
                        self.text(key,path,depth)
                        self.charge_json(item,_child(path,key),depth + 1)
            finally: self.active.remove(marker)
        elif value is not None and kind is not bool: self.fail(path,'value is outside the exact JSON representation')
    def clone_json(self, value: Any, path: str = '', depth: int = 0) -> J.JsonValue:
        self.charge_json(value,path,depth)
        try: return J.parse_json(J.stringify_json(value,self.json_limits),self.json_limits)
        except J.JsonError as error:
            raise CodecError('resource' if error.kind == J.RESOURCE_LIMIT else 'conversion',self.source,path,error.message) from error
    def expression(self, ty: dict[str, Any], value: Any, path: str, depth: int, encode: bool) -> Any:
        self.step(path,depth)
        kind = ty['kind']
        if kind == 'named': return self.model(ty['name'],value,path,depth + 1,encode)
        if kind == 'nullable': return None if value is None else self.expression(ty['inner'],value,path,depth + 1,encode)
        if kind == 'json': return self.clone_json(value,path,depth)
        if kind == 'primitive':
            name = ty['name']
            if name == 'str' and type(value) is str:
                self.text(value,path,depth); return value
            if name == 'bool' and type(value) is bool: return value
            if name in ('type(None)','types.NoneType') and value is None: return None
            if name == '_json.JsonNumber' and type(value) is J.JsonNumber:
                self.text(value.token,path,depth); return J.JsonNumber(value.token)
            if name == 'int':
                if encode and type(value) is int:
                    self.step(path,depth,max(1,value.bit_length() // 3 + 1))
                    return J.JsonNumber(J.stringify_json(value,self.json_limits))
                if not encode and type(value) is J.JsonNumber:
                    self.text(value.token,path,depth)
                    try: return value.to_int(4096)
                    except J.JsonError as error: raise CodecError('resource' if error.kind == J.RESOURCE_LIMIT else 'conversion',self.source,path,error.message) from error
                if not encode and type(value) is int: return value
            return self.fail(path,'native scalar does not match its representation')
        if kind == 'literal':
            wire = self.clone_json(value,path,depth)
            for literal in ty['values']:
                candidate = self.clone_json(literal,path,depth)
                if self.equal(wire,candidate,path):
                    return wire if encode else literal
            return self.fail(path,'value is outside the declared literal set')
        if kind == 'union':
            for alternative in ty['alternatives']:
                if encode:
                    try: candidate = self.expression(alternative['type'],value,path,depth + 1,True)
                    except CodecError as error:
                        if error.kind == 'resource': raise
                        continue
                else: candidate = value
                try: self.validation.check(alternative['root'],candidate)
                except V.ValidationError as error:
                    if error.kind == 'evaluation_failure': raise CodecError('resource',error.source,path,error.message) from error
                    continue
                return candidate if encode else self.expression(alternative['type'],candidate,path,depth + 1,False)
            return self.fail(path,'no source branch matches this native value')
        if kind in ('list','map'):
            if type(value) is not (list if kind == 'list' else dict): return self.fail(path,'wrong container type')
            marker = id(value)
            if marker in self.active: return self.fail(path,'cyclic native value')
            self.active.add(marker)
            try:
                if kind == 'list': return [self.expression(ty['inner'],v,_child(path,str(i)),depth + 1,encode) for i,v in enumerate(value)]
                output = {}
                for key,item in cast(dict[Any, Any],value).items():
                    if type(key) is not str: return self.fail(path,'object key is not a string')
                    self.text(key,path,depth)
                    output[key] = self.expression(ty['inner'],item,_child(path,key),depth + 1,encode)
                return output
            finally: self.active.remove(marker)
        return self.fail(path,'unknown conversion instruction')
    def model(self, name: str, value: Any, path: str, depth: int, encode: bool) -> Any:
        self.step(path,depth)
        descriptor = self.plan['models'][name]
        previous = self.source,self.location
        source = descriptor['source']; self.location = source; self.source = source['document'] + '#' + source['pointer']
        try:
            # The outermost model's schema covers every value inside it.
            if not encode and depth == 0: self.check(descriptor['root'],value)
            if descriptor['kind'] == 'alias': result = self.expression(descriptor['type'],value,path,depth + 1,encode)
            else:
                cls = getattr(M,name)
                if type(value) is not (cls if encode else dict): return self.fail(path,'value has the wrong native model type')
                marker = id(value)
                if marker in self.active: return self.fail(path,'cyclic native model')
                self.active.add(marker)
                try:
                    known = {field['wire'] for field in descriptor['fields']}
                    output: dict[str, Any] = {}
                    for field in descriptor['fields']:
                        item = getattr(value,field['name']) if encode else value.get(field['wire'],M.UNSET)
                        if item is M.UNSET:
                            if field['required']: return self.fail(path,'required native field is absent')
                            continue
                        converted = self.expression(field['type'],item,_child(path,field['wire']),depth + 1,encode)
                        if encode or not field['fixed']: output[field['wire'] if encode else field['name']] = converted
                    extras = cast(Any,value)._extra_fields if encode and descriptor['extras'] is not None else {} if encode else {key:item for key,item in value.items() if key not in known}
                    extra_values = {}
                    for key,item in extras.items():
                        if type(key) is not str or key in known: return self.fail(path,'invalid or colliding extra key')
                        if descriptor['extras'] is None: return self.fail(path,'closed model contains extra fields')
                        self.text(key,path,depth)
                        extra_values[key] = self.expression(descriptor['extras'],item,_child(path,key),depth + 1,encode)
                    if encode:
                        output.update(extra_values);result = output
                    else:
                        result = cls(**output)
                        if descriptor['extras'] is not None: result._extra_fields.update(extra_values)
                finally: self.active.remove(marker)
            if encode and depth == 0: self.check(descriptor['root'],result)
            return result
        finally: self.source,self.location = previous

def _child(path: str, key: str) -> str:
    return path + '/' + key.replace('~','~0').replace('/','~1')

class ModelCodec(Generic[T]):
    """A typed source-bound codec; every call starts fresh finite budgets."""
    def __init__(self,name: str) -> None: self._name = name
    def decode(self,text: str | bytes | bytearray | memoryview) -> T:
        return self._decode(J.parse_json(text,_json_limits()))
    def decode_value(self,value: J.JsonValue) -> T:
        context = _Context(self._name)
        return self._decode(context.clone_json(value))
    def _decode(self,value: J.JsonValue) -> T:
        try: return cast(T,_decode_quickly(self._name,value))
        except _Unusual: return cast(T,_Context(self._name).model(self._name,value,'',0,False))
    def encode(self,value: T) -> str:
        context = _Context(self._name)
        return J.stringify_json(context.model(self._name,value,'',0,True),context.json_limits)
    def encode_value(self,value: T) -> J.JsonValue:
        context = _Context(self._name)
        return cast(J.JsonValue,context.model(self._name,value,'',0,True))
