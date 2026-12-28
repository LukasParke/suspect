# SDK generation

`suspect gen sdk` generates native SDK packages from OpenAPI 3.0, 3.1, and 3.2
documents across twelve languages (TypeScript/JavaScript, Python, Go, Rust,
Swift, Java, Kotlin, C#, Ruby, PHP, Dart, and C++):

```sh
suspect gen sdk examples/contract-testing/petstore.openapi.yaml \
  --profile typescript-http --package-name @example/petstore \
  --package-version 0.1.0 --output generated
```

Add `--defaults FILE` (or configure `sdk_defaults` in a `suspect gen session`
file) to enable the `sdk_defaults` v1 generation policy: one stable
environment-variable convention for credentials, automatic pagination helpers,
automatic retries, headers that are set once on the client, a versioned
attribution header on every request, and an explicit OAuth lifecycle policy. Absent fields resolve to documented defaults, unknown fields
are errors, and every accepted value participates in the generation
fingerprint, compatibility reports, and captures.

For credential runtime semantics, see
[runtime environment credentials](../reference/credential-env.md); for OpenAPI
coverage across backends, see the
[OpenAPI support matrix](../reference/openapi-matrix.md) and
[SDK capabilities](../reference/sdk-capabilities.md).

- Applies to: all twelve language packages.
- Configuration only: `sdk_defaults` never reads an environment variable, a
  file, or a remote resource at generation time. Values are resolved per client
  at construction in the generated package.

## What a package tells its users

Every language has the same README, in the same order, so that a person or a
coding agent who knows one package can use the next:

| Section | What it answers |
| --- | --- |
| Install, First request | A complete program that runs after you set two environment variables. The file it names is the same program. |
| Client parameters, Credentials | What the client needs once, and which variables it reads. |
| When a call fails | The error types, and code that reads the HTTP status of any failed call. |
| How calls behave, Timeouts and retries | What is specific to the language, and what happens on a bad day. |
| Find an operation, Reference | Where the rest is. |

`API.md` has one line for each operation: the method that calls it, its HTTP
method and path, its summary and the inputs it needs. Search it instead of the
source. It is part of the published package where the registry allows that.

The long explanations are in `GUIDE.md` (Python, Java, C#, Kotlin, Dart and PHP)
or in the documentation that the README lists.

The first request calls the simplest operation that shows what most calls need.
To choose another one, set `x-speakeasy-usage-example: true` on it.

## The `sdk_defaults` configuration

Pass `sdk_defaults` through `suspect gen sdk --defaults FILE` or as a top-level
field of a `suspect gen session` configuration:

```json
{
  "sdk_defaults": {
    "version": "v1",
    "env_prefix": "ACME",
    "pagination": {
      "mode": "auto",
      "patterns": ["limit-offset", "cursor", "page-number", "next-link"],
      "aliases": {
        "limit": ["batch_size"],
        "offset": ["from_row"],
        "cursor": ["continuation"]
      },
      "operations": {
        "listInvoices": {
          "pattern": "limit-offset",
          "request": { "limit": "maxRows", "offset": "fromRow" },
          "response": { "items": "/entries", "total": "/paging/count" },
          "initial_offset": 0,
          "advance": "items-returned"
        },
        "listAuditEvents": {
          "pattern": "cursor",
          "request": { "limit": "batchSize", "cursor": "continuation" },
          "response": { "items": "/payload/events", "next_cursor": "/paging/next" },
          "stop": "missing-or-null-cursor"
        },
        "getReport": false
      },
      "page_size": 100
    },
    "retries": {
      "max": 2,
      "operations": { "createReport": true, "getNextJob": false }
    },
    "client_parameters": {
      "client_id": "X-Client-Id",
      "product": "X-Product"
    },
    "oauth": {
      "mode": "auto",
      "storage": "memory",
      "refresh": "on-demand",
      "schemes": {
        "userOAuth": {
          "client_id_env": "EXAMPLE_CLIENT_ID",
          "client_secret_env": "EXAMPLE_CLIENT_SECRET",
          "refresh_skew_seconds": 30,
          "revocation_endpoint": "https://auth.example.com/oauth/revoke",
          "introspection_endpoint": "https://auth.example.com/oauth/introspect",
          "discovery_url": "https://auth.example.com/.well-known/openid-configuration"
        }
      }
    }
  }
}
```

### Field reference

| Field | Values | Notes |
| --- | --- | --- |
| `version` | `"v1"` | Required. Closed version of the policy; unknown versions are errors. |
| `env_prefix` | `1..=64` bytes, `[A-Za-z_][A-Za-z0-9_]*` | Enables the automatic `<ENV_PREFIX>_API_KEY` convention. See §2. |
| `pagination` | `"auto"`, `"off"`, or the expanded object | Shorthand strings normalize to the expanded form. See §4. |
| `pagination.mode` | `"auto"` (default) or `"off"` | `off` disables inference; explicit per-operation entries still apply. |
| `pagination.patterns` | list of `limit-offset`, `cursor`, `page-number`, `next-link` | Restricts automatic detection to this subset (default: all four). A matched pattern outside the subset leaves the operation single-page with an explanation; explicit per-operation mappings are unaffected. |
| `pagination.aliases` | `limit`/`offset`/`cursor`/`page` → list of request-key synonyms | Extends the built-in vocabulary. One name cannot be claimed by two roles. |
| `pagination.operations` | per-operation mapping or `false` | Mapping object or explicit disable, keyed by `operationId` (or `METHOD /path` for unnamed operations). |
| `pagination.page_size` | `1..=10000` | SDK fallback page size, sent on the first request only when the caller omits the limit-role parameter and the source declares no `default` for it. A size above the parameter's declared `maximum`/`exclusiveMaximum` is a generation error. It never asserts a server default. |
| `retries` | `max` (`0..=10`, default 2) and `operations` | See [Timeouts and retries](#timeouts-and-retries). |
| `client_parameters` | option name in `snake_case` → header name | See [Client parameters](#client-parameters). |
| `oauth` | `"auto"`, `"off"`, or the expanded object | Lifecycle policy for used OAuth 2.0/OIDC schemes. See §5. |
| `oauth.storage` | `"memory"` (only value in v1) | The enum is closed; future stores are explicit configuration. |
| `oauth.refresh` | `"on-demand"` (only value in v1) | Refresh-before-expiry gate; background refresh is future work. |
| `oauth.schemes` | source Security Scheme name → scheme config | `client_id_env`, `client_secret_env` (portable variable names), `refresh_skew_seconds` (`0..=3600`, default 30), `revocation_endpoint`, `introspection_endpoint`, `discovery_url` (absolute http(s) URLs; plain http only for loopback hosts). |

Every mapping is validated at configuration time: request keys must be actual
parameter names of the selected operation, response values must be RFC 6901
JSON Pointers that resolve inside the declared success schema with a
role-appropriate type, and required roles per pattern must be present.
Contradictory or ambiguous configuration is a located generation error, not a
silent guess.

## Automatic API-key environment credentials

With `env_prefix` configured, ordinary client construction resolves
`<ENV_PREFIX>_API_KEY` automatically — no credential argument, no special
factory. For `env_prefix: "ACME"`, a generated Python client reads
`ACME_API_KEY` at construction; a TypeScript client reads it from the
runtime environment; Go uses `NewClientFromEnv`; Rust uses `Client::from_env`,
and so on in every package's documented idiom (see
[runtime environment credentials](../reference/credential-env.md) for the exact
per-language constructor forms).

Binding rules:

- The automatic variable binds when the selected operations use **exactly one**
  unambiguous bearer/API-key scheme. Zero or multiple string-credential schemes
  produce no default binding; generation continues without it rather than
  guessing.
- OpenAPI's declaration decides how the value is attached (bearer header,
  named header, query, or cookie). The scheme's *name* never decides
  attachment.
- Explicit `credential_env` mappings always win entirely; the prefix applies
  only when no explicit mapping exists. Multiple or unusual schemes should use
  `credential_env`.

Precedence at runtime, in order:

1. An explicit credential argument is authoritative. Empty/null values, an
   empty credentials object, or missing members are **never** supplemented from
   the environment.
2. An explicit credential provider, where the package exposes one.
3. The configured environment snapshot — taken once at client construction.
   Later environment changes affect newly created clients only. Importing or
   generating an SDK never reads credential values.
4. Nothing: missing/empty environment values remain unavailable credentials.

Missing credentials fail **before HTTP** with a bounded, secret-free error that
may name the variable and scheme but never the value. Public (anonymous)
operations stay usable without any credential, and a client containing both
protected and anonymous operations can serve the latter. Browser TypeScript and
portable Dart never require process/`dart:io` access: environment readers are
injectable, and absent access produces the same unavailable-credential state.

## Attribution: the `ua/v1` User-Agent

Every request issued by a generated package — operations, pagination pages,
and streaming reads — carries a programmatically assembled User-Agent:

```text
suspect/<suspect-version> <identity>/<identity-version> (<language>/<language-version>; openapi/<spec-version>)
```

```text
User-Agent: suspect/0.1.0 acme-python/1.2.0 (python/3.12.1; openapi/3.1.0)
User-Agent: suspect/0.1.0 acme-chatbot/7 (python/3.12.1; openapi/3.1.0)
```

- `suspect/<version>` is always the first token: the generator version captured
  at generation time.
- The identity slot is the SDK package name and version by default. A
  client-supplied application identifier **replaces** it, so raw SDK usage and
  identified application adoption are separable in API traffic while every
  request still carries the suspect token.
- The trailing comment names the language/runtime version (discovered at client
  construction) and the source document's declared OpenAPI/Swagger version. The
  format is versioned (`ua/v1`); changes are compatibility events.

### Client options

| Package | Override (wins entirely) | Suppress | Application identity (replaces the SDK token) |
| --- | --- | --- | --- |
| TypeScript/JS | `userAgent: string` | `userAgent: null` | `applicationId: string` |
| Python | `user_agent=...` | `user_agent=None` | `application_id="acme-chatbot/7"` |
| Go | `ClientOptions.UserAgent *string` | non-nil empty string | `ClientOptions.ApplicationID string` |
| Rust | `ClientOptions.user_agent` | explicit empty string | `ClientOptions.application_id` |
| Swift | `ClientOptions.userAgent` | empty string | `ClientOptions.applicationId` |
| Java | `HttpRuntime.Builder.userAgent(value)` | empty string | `applicationId(value)` |
| Kotlin | `ClientOptions.userAgent` | explicit empty | `ClientOptions.applicationId` |
| C# | `ClientOptions.UserAgent` | explicit empty string | `ClientOptions.ApplicationId` |
| Ruby | `user_agent:` keyword | `nil` or empty string | `application_id:` keyword |
| PHP | `ClientOptions(userAgent: ...)` | explicit empty string | `ClientOptions(applicationId: ...)` |
| Dart | `Client(userAgent: ...)` | explicit empty string | `Client(applicationId: ...)` |
| C++ | `ClientOptions.user_agent` | empty value | `ClientOptions.application_id` |

- An application identifier is `<name>` or `<name>/<version>` — RFC 9110
  tokens, at most 128 bytes. Invalid values never reach the wire: packages
  either reject them up front or omit the automatic header.
- An explicit caller-supplied `User-Agent` header (for example a declared
  header parameter) keeps precedence over the automatic value.
- Setting the generator version to empty at generation time disables the
  automatic header for that package entirely.

### What the server sees, and privacy

The header contains only: the generator version, the package/application
identity, the language/runtime version, and the source spec version. It never
contains hostnames, paths, user identity, or other environment-derived values.
The runtime version is discovered natively per platform:
`platform.python_version()` (Python), `runtime.Version()` (Go), `RUBY_VERSION`
(Ruby), `PHP_VERSION` (PHP), `java.version` (Java/Kotlin), `Environment.Version`
(C#), the OS version (Swift), the Node runtime version for TypeScript packages
(`node/<version>`, `unknown` in browsers), and `unknown` where a platform has
no discoverable version (C++, Dart today) rather than breaking the format.

**`applicationId` is visible on the wire.** Choose an identifier you are willing
to send to the API server on every request; do not put private information in
it.

## Automatic pagination

When the generation configuration carries `sdk_defaults` (any section),
list-style operations get native pagination helpers with zero per-operation
configuration. Detection runs at generation time against the resolved query
parameters and the declared success response schemas — never at runtime, and
never by guessing.

### Detection rules

A pattern is selected only with a **complete** request/response continuation
rule. Detection order within one operation: `cursor`, then `limit-offset`, then
`page-number`. Names are matched after deterministic normalization (lowercase,
`_`/`-` removed), so `pageSize`, `page_size`, and `pagesize` are one key; the
emitted helpers keep the actual wire names and case.

| Pattern | Request evidence (query parameters) | Response evidence (declared success schema) |
| --- | --- | --- |
| `cursor` | a string-typed `cursor`, `pageToken`, `continuationToken`, `after`, or `startingAfter` (plus optional size parameter) | a `next_cursor`, `nextCursor`, `next_page_token`, `nextToken`, or `continuation` string field (or an integer `next_offset`) |
| `limit-offset` | an integer `limit`, `pageSize`, `per_page`, `take`, or `max_results` **and** an integer `offset`, `skip`, or `start_index` | a collection: a top-level array or a recognized array field (`data`, `items`, `results`, `records`); optional `total`, `has_more`, `next_offset` |
| `page-number` | an integer `page`/`pageNumber` **plus** a size parameter (never one parameter doing both jobs) | the collection; optional `total`, `total_pages`, `has_more` |
| `next-link` | — (manual mapping only) | — |

Additional rules:

- User `aliases` extend the built-in vocabulary per role; a name claimed by two
  roles is a configuration error.
- Type evidence is required: a `limit` parameter must be integer-typed, a
  cursor string-typed. Wrong types do not match.
- Manual `operations` mappings bind request names against the operation's query
  parameters and response pointers against the declared success schema; a
  pointer that resolves to nothing, or to the wrong type for its role, is a
  located error. Cursor tokens stay opaque and keep their original type.
- Operations that stay ordinary single-page calls get a source-linked
  explanation ("no query parameters to paginate with", "no JSON success
  response schema to inspect", "no complete request/response continuation rule
  matched", or an explicit disable).
- v1 detection covers **query parameters only**. Paginated POST/search
  operations, body-carried pagination, and header controls need a manual
  mapping today.
- `next-link` is admitted as a manual mapping pattern; v1 walkers do not follow
  links. Depending on the backend, such a mapping yields a helper that stops
  after the first page or no helper at all (Go rejects it with a generation
  diagnostic).
- `pagination.patterns` restricts which detected patterns are admitted, and
  `pagination.page_size` supplies the first-request limit fallback described in
  the field table above.

Precedence: an explicit per-operation entry (mapping **or** `false` disable)
wins; otherwise detection runs with the built-in + alias vocabulary; otherwise
the operation remains a documented single-page call.

### Traversal semantics

- One request in flight. The first page is exactly the direct call's result,
  included once; every later request rebuilds **only** the pagination controls
  and preserves filters, sort order, headers, representation, and credentials.
- Laziness is guaranteed: a request starts only when a not-yet-fetched page is
  required. Early `break`, `close()`, drop, cancellation, or timeout issues no
  further request.
- Caller values win: an explicitly set pagination control is honored for the
  first request; an explicit zero-valued offset is a value, not "unset".
- A repeated identical continuation value fails the walk with a typed
  pagination error instead of looping forever.

### Stop rules and the empty-page fallback

| Pattern | Stops when |
| --- | --- |
| `limit-offset` (advance `items-returned`) | the compiled `has_more` pointer reads `false`, or a page yields **zero items** (the documented fallback when the source has no explicit end marker — a short page continues, an empty page ends the walk) |
| `limit-offset` with a compiled `next_offset` pointer | the pointer reads absent, `null`, or empty |
| `cursor` (`stop: missing-or-null-cursor`) | the continuation pointer reads absent, `null`, or the empty string |
| `page-number` | zero items, `has_more` reading `false`, or the last declared page (`total_pages`) |
| `next-link` / pointer-less cursor mappings | after the first page (no followable pointer in v1) |

An empty cursor page with a valid next cursor **continues**; only the
continuation value itself decides. Server-clamped page sizes are handled by the
items-returned advance (the walk uses what the page actually returned, not the
requested size).

### Native helpers per package

`<op>` is the operation name in each language's native casing. All helpers are
generated only for operations the planner actually paginated.

| Package | Page iteration | Item iteration | Explicit next page |
| --- | --- | --- | --- |
| TypeScript/JS | `<op>Pages(client, input): AsyncIterable<Page>` | `<op>Items(client, input): AsyncIterable<Item>` | `await <op>NextPage(client, input): Promise<Input \| null>` (the rebuilt next-page input, not a page) |
| Python | `iter_<op>_pages(**kwargs)` (sync `Client`; `async def` on `AsyncClient`) | `iter_<op>_items(**kwargs)` (sync + async) | — (iterate pages) |
| Go | `<Op>Pages(ctx, input) *<Op>PageIterator` with `Next() bool` / `Page()` / `Err() error` / `Close()` | `<Op>Items(ctx, input) *<Op>ItemIterator` with `Next()` / `Item()` / `Err()` | `<Op>NextPage(ctx, input) (Input, bool)` |
| Rust | `<op>_pages(&client, input) -> <Op>Pages` with `async fn next(&mut self)` | `<op>_items(&client, input) -> <Op>Items` pull pager | `<op>_next_page(&client, input) -> Result<Option<Input>, Error>` |
| Swift | `<Op>PageSequence` (pull-driven async sequence) | `<Op>ItemSequence` | `<op>NextPage(...)` |
| Java | `<Op>Pages implements Iterator<Page>, AutoCloseable` (`hasNext`/`next`/`close`) | `<Op>Items implements Iterator<Item>, AutoCloseable` | `<Op>NextPage(...)` |
| Kotlin | `<op>Pages(input): Flow<Page>` | `<op>Items(input): Flow<Item>` | suspending `<op>NextPage(input)` |
| C# | `<Op>PagesAsync(input, cancellationToken): IAsyncEnumerable<Page>` | `<Op>Items(input, ...): IAsyncEnumerable<Item>` | `await <Op>NextPageAsync(input)` (+ `<Op>Continuation`) |
| Ruby | `<op>_pages(**kwargs): Enumerator` (with RBS signatures) | `<op>_items(**kwargs): Enumerator` | explicit next-input builder on the client |
| PHP | `<op>Pages(input): Generator` | `<op>Items(input): Generator` | `<op>NextPage(input)` |
| Dart | `<op>Pages(input): Stream<Page>` (single-subscription, lazy) | `<op>Items(input): Stream<Item>` | `<op>NextPage(input)` |
| C++ | `<op>_pages(input)` RAII pager with `next`/`value`/`error` | `<op>_items(input)` item pager | `<op>_next_page(input)` |

Every backend has native behavioral tests that compile and execute the emitted
helpers where a toolchain exists on the host.

## Timeouts and retries

Every call has a deadline: 30 seconds unless the client sets another one. It
covers the whole call, including the waits between attempts and reading the
body. For a stream, see the package's own guide: some languages stop the clock
once the stream has started, others count its whole lifetime.

With `sdk_defaults`, a client repeats a failed call by itself, twice at most:

| | Rule |
| --- | --- |
| Which calls | `GET`, `HEAD`, `OPTIONS`, `TRACE`, `PUT`, `DELETE` and `QUERY`, which may be sent twice (RFC 9110, section 9.2.2). `retries.operations` adds or removes single operations by `operationId`. |
| After what | A connection that failed, or status 408, 429, 500, 502, 503 or 504. Never after a timeout or a cancellation, and never once a response has started. |
| How long it waits | What `Retry-After` says, as seconds or a date. Otherwise 0.5, 1, 2, 4, then 8 seconds, each shortened at random by up to half. |
| When it gives up | After `retries.max` repetitions, when `Retry-After` asks for more than 60 seconds, or when the wait does not fit in the deadline. The caller gets the last answer. |

`operations` is where you correct a contract's methods. Set a `GET` that changes
something on the server to `false`, and a `POST` that can be sent twice, for
example because it carries an idempotency key, to `true`. An `operationId` that
the contract does not have is an error, `sdk-retries-operation-unknown`.

`max` takes 0 to 10; 0 leaves retries off until a client asks for them. A client
can always choose its own number (`maxRetries`, `max_retries` or `MaxRetries`),
but it never repeats an operation that is not safe to send twice. Without
`sdk_defaults` the setting exists and starts at 0.

## Client parameters

Some APIs ask for the same headers with nearly every operation: which app is
calling, its version, the device. They belong to the client and not to a call.
`client_parameters` names them, and a developer sets them once:

```ts
const client = createClient({ parameters: { clientId: "abc123" } });
await client.listThings();
```

- The parameters leave the inputs of every operation. The client sends each one
  with the operations that declare it, and with no others.
- They keep their description, example and deprecation from the contract. The
  README of the package lists them.
- `required` keeps its meaning. A call that needs a parameter the client does not
  have fails before it is sent, and the message names the parameter. Where every
  operation that declares it needs it, TypeScript asks for it at compile time.
- A value can't be replaced for one call. Create a second client instead; clients
  are cheap.

An option name is the same in every language apart from its spelling: `client_id`
is `clientId`, `ClientId` or `client_id`. A name that is a reserved word in any of
the languages is refused.

Only a header whose schema is a plain `type: string` qualifies. One with an
`enum`, a pattern or a length is refused with `sdk-client-parameters-type`,
because the client could not check it. A header that no selected operation
declares is refused with `sdk-client-parameters-unknown`.

## OAuth lifecycle

### Compiled descriptors

`http_protocol` compiles one lifecycle descriptor per **used** OAuth 2.0/OIDC
security scheme. The descriptor carries exactly what the source declares plus
what `sdk_defaults.oauth.schemes` supplements; endpoints are never invented:

- The scheme kind (`oauth2` or OpenID Connect) and its declared flows
  (`implicit`, `password`, `client-credentials`, `authorization-code`,
  OAS 3.2 `device-authorization`), each with its declared authorization/token/
  refresh/device URLs and scopes, in declaration order.
- The token-endpoint client authentication derived per flow
  (`client-secret-basic` for confidential clients with a configured secret;
  none for public clients).
- The configured `client_id_env`/`client_secret_env` variable names,
  `refresh_skew_seconds` (default 30), and — configuration-supplied only, since
  OpenAPI flow objects do not declare them — `revocation_endpoint`,
  `introspection_endpoint`, and `discovery_url`. For OpenID Connect the
  declared `openIdConnectUrl` is the known discovery document; for OAuth2 the
  declared `oauth2MetadataUrl` or the configured `discovery_url`.
- Implicit and password flows are **represented but never executed**;
  authorization-code with PKCE is the normal interactive default and
  client-credentials the normal service default.

### First-party token lifecycle

Every backend lowers the compiled descriptors into one generated OAuth module
(for example `_oauth.py`, `oauth.go`, `OAuth.java`, `src/OAuth.g.cs`,
`include/<package>/oauth.hpp`). The module is emitted only when `sdk_defaults`
is configured and at least one scheme is usable: a non-deprecated flow whose
declared endpoints satisfy its grant (client-credentials needs a token URL;
authorization-code needs authorization and token URLs; device authorization
needs device-authorization and token URLs), or a compiled discovery URL.
Schemes with only implicit/password flows emit nothing, and packages without a
usable scheme stay byte-identical. The runtime never parses OpenAPI; every
endpoint is a frozen generation-time constant.

- **Token store.** A native `TokenSet`, a caller-implementable token store
  interface, and an instance-owned in-memory store (`oauth.storage: "memory"`).
  There is no process-global token cache; tokens are partitioned per scheme,
  token endpoint and client identity.
- **Client credentials.** Skew-aware acquisition cached until
  `expiry − refresh_skew_seconds`, single-flight per scheme/token-endpoint/
  client identity, with atomic replacement of the stored token set.
- **Refresh.** Explicit refresh targets the declared refresh URL, else the
  flow's token URL. A rotated refresh token in the response replaces the stored
  one.
- **Authorization code with PKCE (S256)** and **RFC 8628 device
  authorization** (interval, `authorization_pending`, `slow_down` and expiry
  handling), each only when the compiled scheme carries that flow.
- **Revocation (RFC 7009) and introspection (RFC 7662)** helpers only when the
  corresponding endpoint is configured or discovered.
- **Discovery.** A compiled discovery URL resolves the endpoints the compiled
  plan omits through RFC 8414 / OpenID Connect discovery; a compiled endpoint
  always wins over a discovered one.
- Client identity comes from explicit call arguments or the compiled
  `client_id_env`/`client_secret_env` names, read at call time; generated code
  never embeds credential values. Token requests use the client's own
  transport, so caller transport policy covers the lifecycle too. Typed
  authentication errors never carry token or secret values.

Without the lifecycle module (no `sdk_defaults`, `oauth: "off"`, or no usable
scheme),
packages pass the descriptors to **caller credential hooks** and perform no
discovery, acquisition, refresh, or retry on their own. An OAuth credential is
attached exactly as the source declares (for example a bearer `Authorization`
value supplied by your callback).

### Opt-in 401 replay

On top of the plain provider — which only attaches and never retries — every
backend emits an opt-in *replaying* variant of the client-credentials provider
when a compiled scheme carries an executable client-credentials flow. When a
protected request answers HTTP 401 (and only 401) with a token the replaying
provider itself attached, it performs exactly **one coordinated refresh**
(concurrent 401s share one token request through the same single-flight round)
and exactly **one replay** of the request with the fresh token, preserving
method, URL and body while regenerating headers through the normal attach path.
The second response is surfaced whatever it is: a second 401 reaches the caller
as the declared error, and the budget is one refresh plus one replay for each
attempt; [automatic retries](#timeouts-and-retries) never react to a 401
([ADR 0046](../adr/0046-clients-repeat-only-what-is-safe.md)). Attaches for
**stream-protected requirements are never replayed**, because delivered stream
data prevents a transparent restart, and lifecycle endpoints are never
replayed; a failed refresh surfaces as the typed authentication failure instead
of a replay. Replay is wired per call site: the provider is passed as the
scheme's `auth` member and its transport wrapper as the client's transport, so
existing packages and callers are unaffected unless they opt in.

## Migrating from earlier generated SDKs

Regenerating a package with `sdk_defaults` changes three observable behaviors
(plus an additive OAuth module when a used scheme is usable; see OAuth lifecycle
above). All are configuration-driven: regenerate without an `sdk_defaults`
section (or with the relevant section removed) to keep the previous behavior.

1. **Generated packages now send a User-Agent by default.** Every request
   carries the `ua/v1` attribution header. Servers and tests that assert on
   `User-Agent` will see the new value. Disable it per client with the
   suppression spelling for your language (`userAgent: null` on TypeScript,
   `user_agent=None` on Python, a non-nil empty `UserAgent` string on Go, …),
   or override it with your own value. A declared User-Agent header parameter
   still wins over the automatic value.
2. **Pagination helpers appear only when `sdk_defaults` is configured.** A
   regeneration with an `sdk_defaults` section may add per-operation
   `<op>Pages`/`<op>Items`/`<op>NextPage`-style helpers and a pagination module
   to packages that previously had none. No-policy generation stays
   byte-identical to the previous output — the helpers are additive files and
   methods, and existing operation methods keep their names and signatures.
   Disable individual operations with `operations: { "<opId>": false }` or
   switch detection off entirely with `pagination: "off"`.
3. **`<ENV_PREFIX>_API_KEY` resolves automatically when `env_prefix` is
   configured.** Ordinary construction now snapshots the composed variable at
   client creation for a single unambiguous bearer/API-key scheme. Existing
   explicit constructors and explicit `credential_env` mappings are unchanged
   and take precedence; an explicit empty/null credential is never supplemented
   from the environment. If you already construct clients with explicit
   credentials, nothing changes; if you relied on factory-only env resolution,
   the ordinary constructor now does it too.

## Related documentation

- [Runtime environment credentials](../reference/credential-env.md) —
  environment-credential semantics and per-language constructor forms.
- [OpenAPI support matrix](../reference/openapi-matrix.md) — OpenAPI 3.0/3.1/3.2
  coverage across backends.
- [Generated-SDK feature matrix](../reference/sdk-features.md) — automated
  acceptance coverage by backend.
- [SDK capabilities](../reference/sdk-capabilities.md) — twelve-backend
  capability overview and interpretation profiles.
- [SDK release checklist](sdk-release-checklist.md) — per-package publication
  runbook.
