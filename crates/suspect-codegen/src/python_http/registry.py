"""The generated native bindings accompany, and never reinterpret, the protocol plan."""
from __future__ import annotations
import functools
import json
from pathlib import Path
from typing import Any, cast
from . import json_rows, json_runtime as J, model_codecs
from .codec_runtime import ModelCodec
from ._types import Source
from ._wire import location


class _Plan:
    """The protocol plan. It states repeated parts once, and an entry refers to
    earlier entries by number. A part is put back when it is first asked for."""

    def __init__(self, document: dict[str, Any]) -> None:
        self.document = document
        self.key: str = document['key']
        self.shared: dict[int, Any] = {}

    def part(self, value: Any) -> Any:
        if type(value) is dict:
            if self.key not in value:
                return {name: self.part(child) for name, child in value.items()}
            index = value[self.key]
            if index not in self.shared:
                self.shared[index] = self.part(self.document['shared'][index])
            return self.shared[index]
        if type(value) is list:
            return [self.part(child) for child in value]
        return value

    def entry(self, member: str, name: str | int) -> Any:
        return self.part(self.document[member][name])


def restore(document: dict[str, Any]) -> Any:
    """Put back the parts that a large document of this package, such as
    ``http-manifest.json``, states once."""
    return _Plan(document).part(document['value'])


@functools.lru_cache(maxsize=1)
def _plan() -> _Plan:
    file = Path(__file__).with_name('protocol-plan.json')
    return _Plan(json_rows.read(file, json.JSONDecoder(parse_float=J.JsonNumber).decode))


@functools.lru_cache(maxsize=None)
def group(name: str) -> dict[str, Any]:
    """The native fields of an input or header class."""
    return cast(dict[str, Any], _plan().entry('groups', name))


def limit(name: str) -> int:
    return cast(int, _plan().entry('limits', name))


def codec(reference: dict[str, Any]) -> ModelCodec[Any]:
    if 'codec' in reference:
        # Given by a caller that changed its copy of the plan, for typed stream events.
        return cast(ModelCodec[Any], reference['codec'])
    schema = reference['schema']['id']
    name: str = _plan().entry('models', schema['document'] + '#' + schema['pointer'])
    return cast(ModelCodec[Any], getattr(model_codecs, name + 'Codec'))


def native_class(name: str) -> type[Any]:
    from . import operations
    return cast(type[Any], getattr(operations, name))


class Operation:
    def __init__(self, index: int) -> None:
        self.wire: dict[str, Any] = _plan().entry('operations', index)
        self.binding: dict[str, Any] = _plan().entry('bindings', index)
        self.source = location(self.binding['source'])
        # Default repetitions after a failure, or None for a call that must be sent once.
        self.retries: int | None = self.binding['retries']
        self.max_request_bytes: int = limit('request')
        self.max_response_bytes: int = limit('response')
        self.max_part_bytes: int = limit('part')
        self.max_parts: int = limit('parts')


@functools.lru_cache(maxsize=None)
def operation(index: int) -> Operation:
    return Operation(index)
