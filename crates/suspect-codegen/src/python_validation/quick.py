"""A quick yes-or-no check, to accept a value that matches its schema.

The full engine keeps findings, paths, evaluated locations and exact budgets for
each step. Most values match, and then nobody reads any of that. So each schema
is first turned into plain functions that only answer whether a value matches. A
caller takes "yes" from here. For any other answer it runs the full engine from
the start, so findings, messages and failures always come from there.

A schema is compiled when a value first reaches it. ``Undecided`` means that only
the full engine can answer: the schema needs evaluated locations or a dynamic
scope, or a budget ran out.

The visits counted here are fewer than the steps of the full engine. A package
that was generated with a small budget wants those steps counted, so it always
uses the full engine.
"""
from __future__ import annotations

from collections.abc import Callable
from typing import Any, Protocol, TYPE_CHECKING

if TYPE_CHECKING or __package__:
    from . import json_runtime as _json
else:
    import json_runtime as _json


class Undecided(Exception):
    """The quick check has no answer for this schema or value."""


class Run(Protocol):
    """The part of a validation session that the checks use."""

    steps: int

    def scalar(self, check: dict[str, Any], value: Any, path: str) -> bool: ...
    def pattern(self, program: dict[str, Any], text: str, source: dict[str, Any], path: str) -> bool: ...


_Test = Callable[[Any, Run], bool]

_NATIVE: dict[str, tuple[type, ...]] = {
    'null': (type(None),), 'boolean': (bool,), 'string': (str,), 'array': (list,), 'object': (dict,),
    'number': (int, _json.JsonNumber),
}
# A shorter integer converts to a native int without any limit of the interpreter.
_SHORT = 300


def ample(limits: dict[str, int]) -> bool:
    """With smaller budgets than these, each step and each digit counts."""
    return min(limits['maxEvaluationSteps'], limits['maxEqualitySteps']) >= 1 << 20 and limits['maxNumberBytes'] >= _SHORT


def _int(value: Any) -> int:
    return value if type(value) is int else value.to_int(18)


def _spend(run: Run, amount: int) -> None:
    # A schema can test one value many times. This counts the visits that
    # can multiply, so the total work stays within the session's budget.
    run.steps -= amount
    if run.steps < 0:
        raise Undecided


def _whole(token: Any) -> int | None:
    """The value of a number in plain integer notation, or None for other notations."""
    if type(token) is int:
        return token
    text = token.token if type(token) is _json.JsonNumber else token
    if len(text) <= _SHORT and (text.isdigit() or text[:1] == '-' and text[1:].isdigit()):
        return int(text)
    return None


class Checks(dict[int, _Test]):
    """The compiled function of each schema, by its place in the program."""

    def __init__(self, nodes: Any) -> None:
        super().__init__()
        self._nodes = nodes

    def __missing__(self, index: int) -> _Test:
        # Two threads can compile the same schema. Both get the first result.
        return self.setdefault(index, self._node(self._nodes[index]))

    def _node(self, node: dict[str, Any]) -> _Test:
        # A type test is cheap and rejects most wrong branches, so it goes first.
        ordered = sorted(node['checks'], key=lambda check: check['op'] != 'type')
        tests = [self._check(check, node) for check in ordered]
        if not tests:
            return lambda value, run: True
        if len(tests) == 1:
            return tests[0]
        if len(tests) == 2:
            first, second = tests
            return lambda value, run: first(value, run) and second(value, run)

        def every(value: Any, run: Run) -> bool:
            for test in tests:
                if not test(value, run):
                    return False
            return True
        return every

    def _check(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        compiler = getattr(self, '_op_' + check['op'], None)
        if compiler is not None:
            test: _Test = compiler(check, node)
            return test
        if check['op'] in ('multipleOf', 'uniqueItems'):
            return lambda value, run: run.scalar(check, value, '')

        def undecided(value: Any, run: Run) -> bool:
            raise Undecided
        return undecided

    def _op_type(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        names = check['types']
        natives = tuple(native for name in names if name != 'integer' for native in _NATIVE[name])
        if 'integer' not in names or 'number' in names:
            if len(natives) == 1:
                only = natives[0]
                return lambda value, run: type(value) is only
            return lambda value, run: type(value) in natives

        def integer(value: Any, run: Run) -> bool:
            if type(value) is _json.JsonNumber:
                token = value.token
                return len(token) <= _SHORT and token.isdigit() or run.scalar(check, value, '')
            return type(value) in natives or type(value) is int and run.scalar(check, value, '')
        return integer

    def _op_always(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        answer = check['value'] is True
        return lambda value, run: answer

    def _op_enum(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        return self._literals(check, check['values'])

    def _op_const(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        return self._literals(check, [check['value']])

    def _literals(self, check: dict[str, Any], values: list[Any]) -> _Test:
        plain = (str, bool, type(None))
        known = frozenset(value for value in values if type(value) in plain)
        only_plain = len(known) == len(values)

        def member(value: Any, run: Run) -> bool:
            if type(value) in plain:
                return value in known
            return not only_plain and run.scalar(check, value, '')
        return member

    def _op_bound(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        limit, maximum, exclusive = _whole(check['value']), check['maximum'], check['exclusive']

        def bound(value: Any, run: Run) -> bool:
            if type(value) is not _json.JsonNumber and type(value) is not int:
                return True
            number = _whole(value)
            if number is None or limit is None:
                return run.scalar(check, value, '')
            if number == limit:
                return not exclusive
            return (number < limit) is maximum
        return bound

    def _op_count(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        limit, maximum = _whole(check['value']), check['maximum']
        native = _NATIVE[check['target']][0]

        def count(value: Any, run: Run) -> bool:
            if not isinstance(value, (str, list, dict)) or type(value) is not native:
                return True
            if limit is None:
                return run.scalar(check, value, '')
            return len(value) <= limit if maximum else len(value) >= limit
        return count

    def _op_pattern(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        program, at = check['program'], check['source']
        return lambda value, run: type(value) is not str or run.pattern(program, value, at, '')

    def _op_required(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        names = frozenset(check['names'])
        return lambda value, run: type(value) is not dict or value.keys() >= names

    def _op_dependentRequired(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        groups = [(trigger, frozenset(names)) for trigger, names in check['dependencies']]
        return lambda value, run: type(value) is not dict or all(
            trigger not in value or value.keys() >= names for trigger, names in groups)

    def _op_properties(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        targets = {property['name']: _int(property['target']) for property in check['properties']}

        def properties(value: Any, run: Run) -> bool:
            if type(value) is dict:
                _spend(run, len(value) + 1)
                for name, item in value.items():
                    target = targets.get(name)
                    if target is not None and not self[target](item, run):
                        return False
            return True
        return properties

    def _op_additionalProperties(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        declared, target = frozenset(check['declared']), _int(check['target'])

        def additional(value: Any, run: Run) -> bool:
            if type(value) is dict:
                _spend(run, len(value) + 1)
                test = self[target]
                for name, item in value.items():
                    if name not in declared and not test(item, run):
                        return False
            return True
        return additional

    def _op_additionalPropertiesWithPatterns(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        declared, target, at = frozenset(check['declared']), _int(check['target']), check['source']
        patterns = [entry[1] for other in node['checks'] if other['op'] == 'patternProperties' for entry in other['patterns']]

        def additional(value: Any, run: Run) -> bool:
            if type(value) is dict:
                _spend(run, len(value) + 1)
                for name, item in value.items():
                    if name not in declared and not any(run.pattern(pattern, name, at, '') for pattern in patterns) and not self[target](item, run):
                        return False
            return True
        return additional

    def _op_patternProperties(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        patterns, at = [(pattern, _int(target)) for _, pattern, target in check['patterns']], check['source']

        def matching(value: Any, run: Run) -> bool:
            if type(value) is dict:
                _spend(run, len(value) + 1)
                for name, item in value.items():
                    for pattern, target in patterns:
                        if run.pattern(pattern, name, at, '') and not self[target](item, run):
                            return False
            return True
        return matching

    def _op_propertyNames(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        target = _int(check['target'])

        def names(value: Any, run: Run) -> bool:
            if type(value) is dict:
                _spend(run, len(value) + 1)
                for name in value:
                    if not self[target](name, run):
                        return False
            return True
        return names

    def _op_items(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        target, start = _int(check['target']), _int(check['start'])

        def items(value: Any, run: Run) -> bool:
            if type(value) is list and len(value) > start:
                _spend(run, len(value) + 1)
                test = self[target]
                for item in value[start:] if start else value:
                    if not test(item, run):
                        return False
            return True
        return items

    def _op_prefixItems(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        targets = [_int(target) for target in check['targets']]

        def prefix(value: Any, run: Run) -> bool:
            if type(value) is list:
                _spend(run, len(targets) + 1)
                for target, item in zip(targets, value):
                    if not self[target](item, run):
                        return False
            return True
        return prefix

    def _op_contains(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        target = _int(check['target'])
        least = 1 if check['minimum'] is None else _whole(check['minimum'])
        most = None if check['maximum'] is None else _whole(check['maximum'])
        plain = least is not None and (check['maximum'] is None or most is not None)

        def contains(value: Any, run: Run) -> bool:
            if type(value) is not list:
                return True
            if not plain or least is None:
                raise Undecided
            _spend(run, len(value) + 1)
            count = sum(self[target](item, run) for item in value)
            return least <= count and (most is None or count <= most)
        return contains

    def _op_ref(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        target = _int(check['target'])
        return lambda value, run: self[target](value, run)

    def _op_allOf(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        targets = [_int(target) for target in check['targets']]

        def every(value: Any, run: Run) -> bool:
            _spend(run, len(targets))
            for target in targets:
                if not self[target](value, run):
                    return False
            return True
        return every

    def _op_anyOf(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        targets = [_int(target) for target in check['targets']]

        def some(value: Any, run: Run) -> bool:
            _spend(run, len(targets))
            found = False
            for target in targets:
                # The others still run: a branch that can't finish is a
                # failure, also when another one matches.
                if self[target](value, run):
                    found = True
            return found
        return some

    def _op_oneOf(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        targets = [_int(target) for target in check['targets']]

        def one(value: Any, run: Run) -> bool:
            _spend(run, len(targets))
            found = False
            for target in targets:
                if self[target](value, run):
                    if found:
                        return False
                    found = True
            return found
        return one

    def _op_not(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        target = _int(check['target'])

        def negated(value: Any, run: Run) -> bool:
            _spend(run, 1)
            return not self[target](value, run)
        return negated

    def _op_if(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        condition = _int(check['condition'])
        then, other = (None if check[name] is None else _int(check[name]) for name in ('thenTarget', 'elseTarget'))

        def choose(value: Any, run: Run) -> bool:
            _spend(run, 2)
            target = then if self[condition](value, run) else other
            return target is None or self[target](value, run)
        return choose

    def _op_dependentSchemas(self, check: dict[str, Any], node: dict[str, Any]) -> _Test:
        groups = [(entry['name'], _int(entry['target'])) for entry in check['dependencies']]

        def dependent(value: Any, run: Run) -> bool:
            if type(value) is dict:
                _spend(run, len(groups) + 1)
                for name, target in groups:
                    if name in value and not self[target](value, run):
                        return False
            return True
        return dependent
