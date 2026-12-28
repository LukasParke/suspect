"""A class from lazy_dataclass must behave like the same class from dataclasses,
whatever its first use is."""
import copy
import dataclasses
import inspect
import pickle
import sys
import threading

from python import lazy_dataclass as lazy


def movie(decorate, base):
    @decorate(kw_only=True)
    class Movie(base):
        "A movie."
        __qualname__ = 'Movie'
        title: str
        year: int = 0
        kind: str = dataclasses.field(init=False, default='movie')
        _extra: dict = dataclasses.field(default_factory=dict, init=False, repr=False)
    return Movie


def result(decorate, base):
    @decorate(frozen=True, kw_only=True)
    class Result(base):
        "A result."
        __qualname__ = 'Result'
        data: object
        status: int = 200
    return Result


class Plain:
    pass


def outcome(action, cls):
    try:
        value = action(cls)
    except Exception as error:
        return type(error).__name__, str(error)
    return value


def blank(cls, **values):
    """An instance as pickle makes it, without a call to the class."""
    instance = object.__new__(cls)
    instance.__dict__.update(values)
    return instance


def assign(instance, name, value):
    setattr(instance, name, value)
    return instance.__dict__


def remove(instance, name):
    delattr(instance, name)
    return instance.__dict__


def subclass(cls, **values):
    class Mine(cls):
        def __init__(self, **values):
            super().__init__(**values)
            object.__setattr__(self, 'own', 1)
    return Mine(**values)


def extended(cls):
    @dataclasses.dataclass(kw_only=True)
    class Longer(cls):
        minutes: int = 90
    return repr(Longer(title='a')).rpartition('.')[2], [field.name for field in dataclasses.fields(Longer)]


def matched(instance):
    match instance:
        case object(title='a', year=year):
            return year
    return None


m = {'title': 'a', 'year': 1, 'kind': 'movie', '_extra': {}}
r = {'data': [1], 'status': 200}
MOVIE = [
    lambda c: repr(c(title='a')),
    lambda c: c(title='a') == c(title='a'),
    lambda c: c(title='a') == c(title='b'),
    lambda c: c(title='a') != 1,
    lambda c: c(),
    lambda c: c('a'),
    lambda c: c(titel='a'),
    lambda c: hash(blank(c, **m)),
    lambda c: c.__hash__,
    lambda c: repr(blank(c, **m)),
    lambda c: blank(c, **m) == blank(c, **m),
    lambda c: blank(c, **m) == blank(c, **dict(m, year=2)),
    lambda c: assign(blank(c, **m), 'year', 3),
    lambda c: [(f.name, f.type, f.init, f.repr) for f in dataclasses.fields(c)],
    lambda c: [f.name for f in dataclasses.fields(blank(c, **m))],
    lambda c: dataclasses.is_dataclass(c),
    lambda c: dataclasses.is_dataclass(blank(c, **m)),
    lambda c: dataclasses.asdict(blank(c, **m)),
    lambda c: dataclasses.astuple(blank(c, **m)),
    lambda c: repr(dataclasses.replace(blank(c, **m), title='z')),
    lambda c: repr(copy.copy(blank(c, **m))),
    lambda c: repr(copy.deepcopy(blank(c, **m))),
    lambda c: str(inspect.signature(c)),
    lambda c: c.__match_args__,
    lambda c: c.__doc__,
    lambda c: c.__annotations__,
    lambda c: c.__dataclass_params__.frozen,
    lambda c: matched(blank(c, **m)),
    lambda c: c.nothing,
    lambda c: hasattr(c, '__replace__'),
    lambda c: hasattr(c, '__signature__'),
    lambda c: repr(subclass(c, title='a')).rpartition('.')[2],
    lambda c: subclass(c, title='a').own,
    extended,
]
RESULT = [
    lambda c: repr(c(data=1)),
    lambda c: assign(c(data=1), 'data', 2),
    lambda c: assign(blank(c, **r), 'data', 2),
    lambda c: assign(blank(c, **r), 'other', 2),
    lambda c: remove(blank(c, **r), 'data'),
    lambda c: hash(blank(c, data=1, status=2)) == hash(c(data=1, status=2)),
    lambda c: hash(blank(c, **r)),
    lambda c: len({c(data=1), c(data=1)}),
    lambda c: assign(subclass(c, data=1), 'data', 2),
    lambda c: assign(subclass(c, data=1), 'other', 2),
    lambda c: remove(subclass(c, data=1), 'own'),
    lambda c: remove(subclass(c, data=1), 'status'),
    lambda c: str(inspect.signature(c)),
    lambda c: dataclasses.asdict(c(data=1)),
]
for make, actions, base in ((movie, MOVIE, lazy.Record), (result, RESULT, lazy.FrozenRecord)):
    for number, action in enumerate(actions):
        # A new class each time, so that every action is the first use of one.
        ordinary, late = (outcome(action, make(*with_)) for with_ in ((dataclasses.dataclass, Plain), (lazy.dataclass, base)))
        assert ordinary == late, (make.__name__, number, ordinary, late)

# A placeholder on the base itself is not an attribute.
for base in (lazy.Record, lazy.FrozenRecord):
    assert not dataclasses.is_dataclass(base)

Movie = movie(lazy.dataclass, lazy.Record)
assert pickle.loads(pickle.dumps(Movie(title='a'))) == Movie(title='a')

# Threads that use a class for the first time at the same moment.
sys.setswitchinterval(1e-6)
problems = []
for _ in range(300):
    Movie, Result = movie(lazy.dataclass, lazy.Record), result(lazy.dataclass, lazy.FrozenRecord)
    start = threading.Barrier(6)

    def use(number, Movie=Movie, Result=Result, start=start):
        start.wait()
        try:
            if number % 2:
                assert repr(blank(Movie, **m)) == repr(Movie(**{'title': 'a', 'year': 1}))
            else:
                assert Result(data=Movie(title='a')).data == Movie(title='a')
        except BaseException as error:
            problems.append(repr(error))

    threads = [threading.Thread(target=use, args=(number,)) for number in range(6)]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()
assert not problems, problems[:3]
print('lazy-dataclass-ok')
