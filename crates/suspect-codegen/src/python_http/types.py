"""Public HTTP values and classified, value-redacted failures."""
from __future__ import annotations

import dataclasses
import re
from collections.abc import Awaitable, Callable, Mapping
from typing import Generic, Literal, TypeAlias, TypeVar
from .json_runtime import JsonValue
from .models import UNSET, Unset

T = TypeVar('T')
RawHeaders: TypeAlias = tuple[tuple[str, str], ...]


@dataclasses.dataclass(frozen=True)
class Source:
    document: str
    pointer: str


_OPERATION = re.compile(r'/paths/([^/]+)/(?:additionalOperations/)?([^/]+)')
_FAILURES = {
    'transport': 'the request failed',
    'timeout': 'the request took too long',
    'cancelled': 'the call was cancelled',
    'authentication': 'the credential could not be provided',
    'request-validation': 'the input is not valid',
    'request-representation': 'the input cannot be sent',
    'response-decoding': 'the response does not match the API description',
    'unexpected-response': 'the API description does not declare this response',
    'resource-limit': 'a size limit was reached',
}


def operation_name(source: Source) -> str:
    """The operation as people know it: ``GET /pets/{petId}`` for ``/paths/~1pets~1{petId}/get``."""
    found = _OPERATION.match(source.pointer)
    if found is None:
        return source.pointer or source.document
    path, method = found.groups()
    return method.upper() + ' ' + path.replace('~1', '/').replace('~0', '~')


def _reason(cause: BaseException | None) -> str:
    """The reason below a failure. It names places and rules, and never a value
    that was sent or received; other libraries' texts can hold a URL or a header."""
    if cause is None:
        return ''
    if type(cause).__module__.partition('.')[0] == __name__.partition('.')[0]:
        path = getattr(cause, 'instance_path', None) or getattr(cause, 'path', None)
        message = getattr(cause, 'message', None)
        if isinstance(message, str):
            offset = getattr(cause, 'offset', None)
            return (f'{path}: ' if path else '') + message + (f' at offset {offset}' if offset is not None else '')
    below: BaseException | None = cause
    for _ in range(6):
        if isinstance(below, OSError) and below.strerror:
            return f'{type(cause).__name__}: {below.strerror}'
        below = None if below is None else below.__cause__ or below.__context__
    return type(cause).__name__


class SdkError(Exception):
    def __init__(self, kind: str, source: Source, *, status: int | None = None,
                 headers: RawHeaders = (), capture: bytes = b'', truncated: bool = False,
                 cause: BaseException | None = None, code: str | None = None, detail: str | None = None) -> None:
        text = operation_name(source) + ': ' + _FAILURES.get(kind, kind)
        if status is not None:
            text += f' (HTTP {status})'
        reason = detail or _reason(cause) or (code or '').removeprefix('http-').replace('-', ' ')
        super().__init__(text + ': ' + reason if reason else text)
        self.kind, self.source, self.status = kind, source, status
        self.headers, self.capture, self.truncated, self.cause = headers, capture, truncated, cause
        self.code = code

    def __repr__(self) -> str:
        return f'SdkError({str(self)!r}, kind={self.kind!r})'


@dataclasses.dataclass(frozen=True, kw_only=True)
class Link:
    """Source link metadata. No expression evaluation or implicit invocation."""
    name: str
    source: Source
    target_source: Source
    operation_id: str | None
    operation_ref: str | None
    parameters: Mapping[str, JsonValue]
    request_body: JsonValue | Unset = UNSET
    description: str | None = None
    server: Mapping[str, JsonValue] | None = None


class ApiError(Exception, Generic[T]):
    def __init__(self, *, status: int, data: T, headers: RawHeaders, source: Source,
                 content_type: str | None = None, typed_headers: object = None,
                 links: tuple[Link, ...] = ()) -> None:
        super().__init__(f'{operation_name(source)}: the server answered with HTTP {status}')
        self.status, self.data, self.headers, self.source = status, data, headers, source
        self.content_type, self.typed_headers, self.links = content_type, typed_headers, links

    def __repr__(self) -> str:
        return f'{type(self).__name__}(status={self.status})'


@dataclasses.dataclass(frozen=True, kw_only=True)
class BasicAuth:
    """Explicit Basic credentials. Charset is caller policy, defaulting to UTF-8."""
    username: str = dataclasses.field(repr=False)
    password: str = dataclasses.field(repr=False)
    encoding: Literal['utf-8', 'latin-1'] = 'utf-8'


@dataclasses.dataclass(frozen=True)
class Authorization:
    """A complete Authorization field supplied for OAuth/OIDC, including its scheme."""
    value: str = dataclasses.field(repr=False)


@dataclasses.dataclass(frozen=True, kw_only=True)
class OAuthFlow:
    kind: str
    source: Source
    authorization_url: str | None
    token_url: str | None
    refresh_url: str | None
    device_authorization_url: str | None
    scopes: Mapping[str, str]


@dataclasses.dataclass(frozen=True, kw_only=True)
class CredentialRequest:
    """Located attachment metadata and effective HTTP server for literal endpoint URLs."""
    name: str
    operation: Source
    source: Source
    scheme_source: Source
    kind: str
    permissions_kind: Literal['scopes', 'roles']
    permissions: tuple[str, ...]
    flows: tuple[OAuthFlow, ...] = ()
    metadata_url: str | None = None
    discovery_url: str | None = None
    effective_server_url: str | None = None


AuthValue: TypeAlias = str | BasicAuth | Authorization
CredentialProvider: TypeAlias = Callable[[CredentialRequest], AuthValue | None | Awaitable[AuthValue | None]]
Credential: TypeAlias = AuthValue | CredentialProvider


@dataclasses.dataclass(frozen=True, kw_only=True)
class Part(Generic[T]):
    """One finite part value. Generated subclasses supply typed declared headers."""
    value: T
    content_type: str | None = None
    filename: str | None = None
    headers: object = None
    extra_headers: RawHeaders = ()
