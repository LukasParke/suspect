# Python runtime environment credentials — v1

Python HTTP generation supports the explicit policy in
[runtime environment credentials](../../reference/credential-env.md). The
source OpenAPI Security Scheme determines wire attachment (HTTP bearer or
header/query/cookie API key); configuration supplies **environment variable
names**:

```json
{
  "credential_env": {
    "version": "v1",
    "schemes": { "apiKey": "ACME_API_KEY" }
  }
}
```

Or enable `sdk_defaults.env_prefix` (for example `"ACME"`) to bind
`ACME_API_KEY` when the selected operations use a single bearer or API-key
scheme. An explicit `credential_env` mapping takes precedence over
`env_prefix`.

## Public Python API

When a policy is configured, both `Client` and `AsyncClient` accept omitted
`auth` using a private sentinel (`_OMITTED_AUTH`) while retaining all standard
`httpx` transport, server, timeout, and attribution keyword arguments:

```python
from example_sdk import AsyncClient, Client

with Client() as client:
    result = client.list_pets()

async with AsyncClient() as client:
    result = await client.list_pets()
```

### Snapshot and precedence

- `os.getenv` runs only inside `_credential_env._credentials(auth)` when `auth`
  is omitted at **client construction**. Importing the generated package never
  reads the environment.
- Each client snapshots mapped variables once on creation; later mutations to
  `os.environ` affect only newly constructed clients.
- Passing `auth=...` explicitly — including `auth=None` or `auth={}` — is
  authoritative for the whole argument and never reads or merges environment
  variables.
- Absent, empty, or inaccessible environment variables remain unavailable
  credentials. Anonymous operations continue to run without credentials;
  protected operations without a complete credential alternative fail before
  HTTP with a secret-free validation error.

## Emitted artifacts

Configured generation adds `src/<import>/_credential_env.py`, updates the
`Client.__init__` / `AsyncClient.__init__` signatures, and records variable
names (never secret values) in `http-manifest.json`, `README.md`, and Sphinx
reference documentation. Unconfigured generation omits `_credential_env.py` and
keeps identical output bytes.

## Verification

```sh
cargo test -p suspect-codegen --test python_credential_env
cargo test -p suspect-codegen --test python_credential_env -- --ignored
```
