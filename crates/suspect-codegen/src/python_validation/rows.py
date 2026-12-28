"""Reads a JSON file with one entry per line, and parses an entry when it is first used.

The file is ordinary JSON. Its writer puts each member of the document on a line
of its own, and also each entry of a member that is an array or an object. A
call to one operation needs a few of the thousands of entries, so the others
stay text.
"""
from __future__ import annotations

import json
from collections.abc import Callable
from pathlib import Path
from typing import Any

# The member name at the start of a line, and where it ends.
_name = json.JSONDecoder().raw_decode


class Rows(dict[Any, Any]):
    """The entries of one array, by position, or of one object, by name."""

    def __init__(self, lines: list[str], places: range | dict[str, int], parse: Callable[[str], Any]) -> None:
        super().__init__()
        self._lines, self._places, self._parse = lines, places, parse

    def __missing__(self, key: Any) -> Any:
        # Two threads can parse the same entry. Both get the first result.
        text = self._lines[self._places[key]].removesuffix(',')
        if type(key) is str:
            text = text[_name(text)[1] + 1:]
        return self.setdefault(key, self._parse(text))

    def __len__(self) -> int:
        return len(self._places)

    def every(self) -> list[Any]:
        """All entries of an array in order. This parses them together."""
        assert isinstance(self._places, range)
        entries: list[Any] = self._parse('[' + ''.join(self._lines[self._places.start:self._places.stop]) + ']')
        return entries


def read(file: Path, parse: Callable[[str], Any] = json.loads) -> dict[str, Any]:
    lines = file.read_text(encoding='utf-8').split('\n')
    document: dict[str, Any] = {}
    at = 1
    while lines[at] != '}':
        line = lines[at]
        at += 1
        if line[-1] not in '[{':
            document.update(parse('{' + line.removesuffix(',') + '}'))
            continue
        close = ']' if line[-1] == '[' else '}'
        try:
            end = lines.index(close + ',', at)
        except ValueError:  # the last member has no comma
            end = lines.index(close, at)
        entries = range(at, end)
        places = entries if close == ']' else {_name(lines[place])[0]: place for place in entries}
        document[json.loads(line[:-2])] = Rows(lines, places, parse)
        at = end + 1
    return document
