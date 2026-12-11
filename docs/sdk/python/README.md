# Python SDK backend

Generates a typed Python 3.11+ package (`python-http`) built with `hatchling`
and `httpx`, shipping `py.typed`, synchronous `Client` and asynchronous
`AsyncClient`, exact numeric JSON codecs, Sphinx docs, and validated examples.

## Generate

```sh
suspect gen sdk examples/contract-testing/petstore.openapi.yaml \
  --profile python-http \
  --package-name example-petstore \
  --package-version 0.1.0 \
  --import-name example_petstore \
  -o generated
```

Output is rooted under `generated/python/` (`pyproject.toml`, `README.md`,
`src/<import>/` with `py.typed`, `models.py`, `model_codecs.py`, `operations`,
Sphinx `docs/`, and `examples/validated.py`). Omitting `--import-name` derives
the import package by normalizing `-` to `_`.

## Key capabilities

- **Sync & async clients**: `Client` and `AsyncClient` with `httpx` transport
  injection, exact per-status response classes, and typed `ApiError` /
  `SdkError` / `ValidationError` exceptions.
- **Exact numbers & presence**: `int` for integer schemas, lossless
  `JsonNumber` for general numbers, and explicit `UNSET` sentinel for absent
  vs `None` fields.
- **Owned validation**: adopts v1, v2 scoped applicators, and v3 resources and
  dynamic references; verified under strict `mypy` on Python 3.11 and 3.14.
- **Opt-in features**: `sdk_defaults` pagination and OAuth 2.0 lifecycles,
  `credential_env` creation-time snapshots (`Client()` / `AsyncClient()`),
  typed SSE/JSON-lines streams (`SyncStream` / `AsyncStream`), and incoming
  webhooks.

See the [SDK generation guide](../../guide/sdk-generation.md) for shared
defaults and [SDK capabilities](../../reference/sdk-capabilities.md) to compare
backends.

## Deep-dive notes

- [http](http.md): Python HTTP SDK
- [protocol](protocol.md): Python HTTP protocol adapter
- [dx](dx.md): Python SDK: public results and executable task guides
- [model-plan](model-plan.md): Python model foundation
- [codecs](codecs.md): Source-bound Python codecs
- [json](json.md): Exact JSON for generated Python SDKs
- [validation](validation.md): Python portable validation
- [resources](resources.md): Python native resource/dynamic adoption
- [credential-env](credential-env.md): Python runtime environment credentials — v1
