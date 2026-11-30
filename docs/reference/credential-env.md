# Runtime environment credentials

Generated SDKs read credentials from the environment only when generation opts
in; see [ADR 0026](../adr/0026-environment-credentials-are-opt-in.md).
There are two opt-ins: an explicit `credential_env` mapping (below) or the
`sdk_defaults.env_prefix` convention described in the
[SDK generation guide](../guide/sdk-generation.md), which binds
`<ENV_PREFIX>_API_KEY` when exactly one bearer or API-key scheme is used. An
explicit `credential_env` mapping takes precedence over `env_prefix`.

## Generation configuration

SDK defaults or session configuration accepts an optional top-level
`credential_env` field:

```json
{
  "credential_env": {
    "version": "v1",
    "schemes": { "apiKey": "ACME_API_KEY" }
  }
}
```

`schemes` keys are source Security Scheme names from the OpenAPI document.
Values are **environment variable names**, never credential values. OpenAPI
supplies the attachment semantics (for example, HTTP bearer or header/query/cookie
API key). Package identities remain explicit target configuration; titles, URLs,
operation names, and extensions never infer an environment-variable convention.

V1 admits HTTP bearer tokens and API-key strings (header, query, or cookie).
Basic, OAuth/OIDC credential structures, and other attachment shapes are refused
by this policy. No vendor extension metadata or `.env` files are interpreted. A
mapping requires a non-empty map (at most 64 entries), non-empty bounded scheme
names, and portable variable names matching `[A-Za-z_][A-Za-z0-9_]{0,127}`.
Duplicate keys and unknown versions or fields are rejected.

## Shared module and interface

`suspect_codegen::credential_env` owns syntax, source binding, and typed
metadata:

```rust
CredentialEnv { version: CredentialEnvVersion::V1, schemes: BTreeMap<String, String> }
CredentialEnv::v1(schemes)
credential_env::plan(&Contract, &ProtocolPlan, Option<&CredentialEnv>)
    -> Result<Option<CredentialEnvPlan>, Vec<HttpDiagnostic>>
```

The binder consumes the native adapter's already-admitted protocol plan. Each
configured name must identify exactly one used Security Scheme declaration
(`requirement.scheme().use_site().source()`) across the selected operations.
Repeated requirements for that declaration deduplicate. Identically named
declarations in different documents are ambiguous, including aliases to a common
terminal; unknown, unselected, or unsupported schemes fail before artifacts are
written.

`CredentialEnvPlan::bindings()` returns sorted immutable bindings with `name()`,
`variable()`, `kind()`, and `scheme()` getters. `semantic_descriptor()` returns
typed version/name/variable/kind metadata excluding physical provenance so
interface equality stays stable. The module performs no environment access or
I/O.

## Runtime semantics

1. Configured omitted-credential construction (or a dedicated native env
   factory where the ordinary constructor requires credentials) snapshots mapped
   variables at **client creation**. Import and generation never read their
   values. A later environment change affects a newly created client, not an
   existing one.
2. An explicit credential argument is authoritative for the entire argument.
   Empty or null values, an empty credentials object, or missing members are
   never supplemented from environment variables. Existing explicit constructors
   remain unchanged.
3. Missing, empty, or unavailable environment values remain unavailable
   credentials. Existing security selection handles OR/AND alternatives,
   explicit alternative selection, disabled security, and anonymous
   alternatives. Anonymous operations run without environment access, and one
   missing unused alternative never blocks a satisfiable alternative.
4. Missing credentials fail **before HTTP** with a bounded, secret-free error.
   Failure may be deferred to the protected operation so a client with both
   protected and anonymous operations remains usable for the latter. Errors may
   name the configured variable or scheme, never its value or raw auth header.
5. Only strings usable by the declared attachment are supplied to native
   credentials handling. No acquisition, refresh, retry, server rewrite, or
   per-call environment lookup is added.
6. Browser TypeScript/JavaScript and portable Dart retain explicit-credential
   operation without unconditional Node `process` or `dart:io` imports. When
   runtime environment access is unavailable, protected calls fail clearly
   before transport and anonymous calls continue to work.

Unconfigured generation keeps its ordinary constructor behavior and identical
output bytes. Environment helpers and constructor branches are emitted only when
a policy is configured and bound.

## Configuration identity and compatibility

The optional policy is part of `GenerationOptions`, so cache keys, revision
identities, input/config reports, and compatibility metadata include it.
Serialization omits an absent policy. A policy change is reported as a native
client-default change, not an OpenAPI wire change or interpretation profile.
Environment values never appear in generated artifacts or fingerprints.

## Native APIs by backend

All twelve backends emit a configured environment client form when a policy is
enabled:

| Backend | Configured API | Notes |
| --- | --- | --- |
| TypeScript / JavaScript | `createClient(options: ClientOptions = {})` | Own `auth` property truly omitted; explicit `undefined`/`null` retain native behavior; works in Node and browsers |
| Python | `Client()` / `AsyncClient()` | Omitted `auth` only; existing `httpx` transport keywords remain |
| Go | `NewClientFromEnv(options ...ClientOptions) (*Client, error)` | Zero or one options value; explicit constructor remains authoritative |
| Rust | `Client::from_env()`, `Client::with_transport_from_env(T)`, `Credentials::from_env()` | `reqwest` factory returns its initialization `Result`; supplied-transport and credential factories use the `http` feature |
| Swift | `Client()` / `Client.fromEnvironment(transport:options:)` | Nonthrowing `Sendable` construction; explicit whole `nil` is a compile-time error |
| Java | `Client.fromEnv()`, `fromEnv(HttpClient)`, `fromEnv(HttpClient, Function<String, String>)` | Injected transport is caller-owned; null accessor stays unavailable |
| Kotlin | `Client(transport:options:)` / `Client.fromEnv(transport:options:environment:)` | Optional `CredentialEnvironment` reader; existing transport lifetime rules remain |
| PHP | `Client::fromEnv(Transport, ClientOptions)` (both defaulted) | Disabled `getenv` yields missing credentials; explicit constructor remains authoritative |
| Dart | `Client(transport: IoTransport())` | Non-nullable `Credentials` with typed omission sentinel; optional `environment` reader; VM reads platform environment, browser uses unavailable stub |
| Ruby | `Client.new` / `Client.open` with `auth:` omitted | Explicit `nil` retains `ArgumentError` without reading `ENV` |
| C# | `Client.FromEnvironment(ClientOptions? options = null, HttpClient? httpClient = null)` | Injected `HttpClient` is caller-owned; parameterless constructor remains anonymous |
| C++ | `Client::from_env(ClientOptions = {}, CurlOptions = {})`; `Client::from_env_with_transport(shared_ptr<const Transport>, ClientOptions = {})` | C++20/libcurl factory returns `Result<Client, TransportError>`; supplied-transport factory returns `Client` and works in core-only builds |

These APIs exist only in packages generated with an environment policy.

## Verification

- Shared binder tests: `cargo test -p suspect-codegen --test shared`
- Per-backend tests: `cargo test -p suspect-codegen --test <lang>_credential_env`
  (generation-only tests run by default; native-toolchain tests are marked
  `#[ignore]` and run with `-- --ignored`).
