"""Dataclasses that are completed when they are first used.

``dataclasses.dataclass`` compiles ``__init__``, ``__repr__`` and ``__eq__`` for
each class. A program that imports a package with hundreds of classes, and uses
a few of them, would wait for all of them. ``dataclass`` here has the same
meaning, and a type checker sees the original. At run time it notes the options,
and the first use of a class (a call, ``repr``, ``==``, ``dataclasses.fields``)
applies the original decorator to that class.

The placeholders are on ``Record``, the base of the generated classes, so that
completing a class only adds attributes. Another thread sees either a
placeholder, which waits, or the finished method.
"""
from __future__ import annotations

import dataclasses
import threading
from collections.abc import Callable
from typing import TYPE_CHECKING, Any, TypeVar

_T = TypeVar('_T')

if TYPE_CHECKING:
    from dataclasses import dataclass as dataclass

    class Record:
        """Base of the generated dataclasses."""

    class FrozenRecord(Record):
        """Base of the generated dataclasses that cannot be changed."""
else:
    # Options of the classes that this module decorates, and those not completed yet.
    _known: set[type] = set()
    _waiting: dict[type, dict[str, Any]] = {}
    _lock = threading.RLock()

    def dataclass(**options: Any) -> Callable[[type[_T]], type[_T]]:
        def note(cls: type[_T]) -> type[_T]:
            _waiting[cls] = options
            _known.add(cls)
            return cls
        return note

    def _complete(cls: type) -> None:
        with _lock:
            options = _waiting.get(cls)
            if options is not None:
                dataclasses.dataclass(**options)(cls)
                del _waiting[cls]

    class _Placeholder:
        def __set_name__(self, owner: type, name: str) -> None:
            self.name = name

        def __get__(self, instance: Any, owner: type) -> Any:
            # A subclass that a caller wrote can come first in this order. It did
            # not define the attribute, or it asked for the inherited one.
            for cls in owner.__mro__:
                if cls in _known:
                    pending = cls in _waiting
                    _complete(cls)
                    if self.name in cls.__dict__ and (pending or not self.inherited):
                        value = cls.__dict__[self.name]
                        return value.__get__(instance, owner) if hasattr(value, '__get__') else value
                    break
            return self.fallback(instance, owner)

        inherited = False

        def fallback(self, instance: Any, owner: type) -> Any:
            raise AttributeError(f'type object {owner.__name__!r} has no attribute {self.name!r}')

    class _Assignment(_Placeholder):
        """``__setattr__`` or ``__delattr__``. The one of a frozen dataclass asks for
        the inherited one, to set an attribute that a subclass adds."""

        inherited = True

        def fallback(self, instance: Any, owner: type) -> Any:
            value = getattr(object, self.name)
            return value if instance is None else value.__get__(instance, owner)

    class Record:
        """Base of the generated dataclasses."""

        __init__ = _Placeholder()
        __repr__ = _Placeholder()
        __eq__ = _Placeholder()
        __dataclass_fields__ = _Placeholder()
        __dataclass_params__ = _Placeholder()
        __match_args__ = _Placeholder()
        __replace__ = _Placeholder()
        __signature__ = _Placeholder()

    class FrozenRecord(Record):
        """Base of the generated dataclasses that cannot be changed."""

        __hash__ = _Placeholder()
        __setattr__ = _Assignment()
        __delattr__ = _Assignment()
