# OpenAPI support matrix for SDK generation

Current OpenAPI 3.0, 3.1, and 3.2 coverage across all twelve native SDK
backends. Where a feature is bounded or refused, generation emits a
source-linked diagnostic before writing artifacts
([ADR 0010](../adr/0010-refuse-what-cannot-be-represented.md)).

## How to read the columns

- **Scope** describes the full OpenAPI feature area.
- **Evidence tier** records the strongest automated verification in the
  repository:
  - *generation* — verified through the shared Contract/protocol planner and
    located diagnostics;
  - *native runtime* — verified against emitted native code paths;
  - *installed-package* — verified by compiling and running installed native
    packages and consumers.
- **Status** summarizes current support and explicit boundaries.

## Matrix

| Feature family | Scope | Evidence tier | Status |
| --- | --- | --- | --- |
| Documents and references | JSON/YAML, split documents, components, reference siblings, canonical URIs, `$self`, `$id`, anchors, dynamic references, and dialect context. | generation | **Implemented** for OpenAPI 3.0, 3.1, and 3.2: source-addressed local/split inputs, acquired pinned/offline closures, stable URI/pointer identities, reference siblings, `$self`/`$id`/resource-local anchors, dynamic candidates, and dialect contexts. Runtime dynamic binding executes through the v3 validation program. OpenAPI 2.0 (Swagger) is detected for linting/upgrading (`suspect upgrade`) but is not an SDK generation frontend. |
| Schemas and native models | Schema constructs, compositions, recursion, discriminators, directions, presence/null, exact numbers, extras, XML annotations, and owned validation. | installed-package | **Implemented for the admitted construct set.** All twelve profiles emit native models with checked codecs (exact integers/decimals, explicit absence/null, source wire names, typed extras, finite recursion, bounded unions/intersections, encode-time validation of mutable models). Owned validation v1, v2 (scoped applicators), and v3 (resources/dynamic references) are adopted across all twelve runtimes. Directions (`oas31-required-applicability-v1` request/response views) are emitted in TypeScript/JavaScript and explicitly refused elsewhere. `xml` annotations are retained as source provenance and validated for well-formedness, never interpreted as JSON wire renames (`crates/suspect-codegen/tests/sdk_xml_media.rs`). |
| Operations | Named/unnamed operations, standard/custom methods, tags, deprecation, naming collisions, and source identity. | installed-package | **Implemented**, bounded by admission. Standard `GET`/`POST`/`PATCH`/`PUT`/`DELETE` compile into shared descriptors; OpenAPI 3.2 `additionalOperations` and `QUERY` are supported behind capability checks; `TRACE` bodies are checked; `CONNECT` is refused with a source-linked diagnostic; duplicate `operationId` is an error; summary, description, deprecation, tags, and `externalDocs` metadata flow into descriptors and native docs. |
| Servers and security | Server variables/relative bases, security overrides and OR/AND alternatives, API keys, HTTP schemes, mutual TLS, OAuth/OIDC, and environment credentials. | installed-package | **Implemented** except `mutualTLS`. Servers plan variables, enums, defaults, relative bases, and per-call/per-client selection with one URL policy ([ADR 0035](../adr/0035-one-server-url-policy.md)). Security plans OR/AND alternatives, anonymous alternatives, explicit credential hooks, and opt-in environment credentials ([credential-env.md](credential-env.md)). OAuth 2.0 client credentials (acquisition, refresh, 401 replay, revocation/introspection, and OIDC discovery) are emitted across all twelve backends ([SDK generation guide](../guide/sdk-generation.md)); deprecated implicit/password flows are described, never executed ([ADR 0027](../adr/0027-deprecated-oauth-flows-are-not-executed.md)). `mutualTLS` is refused (`http-security-mutual-tls`). |
| Parameters | Path, query, header, cookie, and querystring locations; styles, explode, content-based parameters, encoding, and exact wire names. | installed-package | **Implemented.** Shared descriptors cover path, query, header, and cookie parameters with scalar, scalar-array, and flat-object serialization, source styles, UTF-8 percent-encoding, `allowReserved` checks, exact wire names, content-based parameters (`ParameterSerialization::Content`), and optional empty form-query array omission. Framing collisions, ambiguous delimiters, control characters, and required empty composites fail before transport. |
| Media | JSON, text, binary, forms, multipart (positional/mixed), XML, and media negotiation. | installed-package | **Implemented** for JSON, text, binary, forms, and multipart. Form/multipart inputs emit native fields and per-part codecs with repeated-field arrays, mixed binary aggregates, positional multipart, and part metadata (`{data, headers, contentType, filename}`). Response media negotiation selects exact, range, then default declarations; undeclared success bodies stay bounded raw bytes. Streamed multipart and nested transfer encodings are refused. XML media with a declared structure fails planning with a source-linked diagnostic; XML without a representable schema is admitted only as bounded raw bytes (`Representation::Binary`), never parsed or serialized XML. |
| Responses | Exact/range/default dispatch, bodyless responses, multiple success representations, typed headers, links, and unexpected response handling. | installed-package | **Implemented.** Exact status precedes range, then default; success depends on actual 200–299 status; `HEAD` and body-forbidden statuses return no data; multiple success representations dispatch by media type; typed response headers plan with codecs and required checks; response links (`LinkPlan`) are planned as metadata and trigger no calls; unexpected responses raise the package's typed error family with HTTP context. |
| Sequential content | SSE (`text/event-stream`), JSON-lines, item schemas, event metadata, and binary streams. | installed-package | **Implemented** for OpenAPI 3.2 `itemSchema` SSE and JSON-lines streams. `crates/suspect-codegen/src/http_protocol/stream_plan.rs` compiles typed stream plans (decoded typed events from `data`, sentinel/completion handling, bounded item bytes) across all twelve backends (verified by `*_stream_typed.rs` in the [feature matrix](sdk-features.md)). Unsupported sequential media (such as RFC 7464 JSON text sequences) and non-item-schema complete-content streams are refused unless an explicit compatibility profile opts in. |
| Callbacks and webhooks | Incoming request decoding, response construction, and webhook payloads. | installed-package | **Implemented** for incoming webhooks (`crates/suspect-codegen/src/http_protocol/incoming.rs`): all twelve backends emit typed incoming webhook decoders and constructors (verified by `*_incoming.rs` in the [feature matrix](sdk-features.md)). Callbacks and webhooks remain excluded from outgoing client operation planning (`http-operation-not-found`). |
| Documentation and artifacts | Examples, descriptions, external docs, native reference docs, package metadata, deterministic regeneration, and compatibility reports. | installed-package | **Implemented.** Each profile emits native documentation artifacts (TSDoc/TypeDoc, Sphinx docstrings with `py.typed`, Go doc + Sphinx, DocC, Rustdoc with doctests, Javadoc, C# XML docs, Dokka, YARD/RBS/Steep, PHPStan/PHPDoc, dartdoc, Doxygen), package metadata, and schema-validated examples with deterministic ownership-aware output and `diff sdk` compatibility reports. |

## Boundaries and open items

- Unsupported selected features produce a located diagnostic before artifacts
  are written, never a silent raw-body fallback.
- Explicit remaining boundaries:
  - **XML codecs**: XML media with declared structure and `xml` annotations are
    not serialized/deserialized; declared XML schemas fail loudly.
  - **OpenAPI 2.0 (Swagger)**: use `suspect upgrade` to convert Swagger 2.0 to
    OpenAPI 3.1 before generating SDKs.
  - **Mutual TLS (`mutualTLS`)**: refused with `http-security-mutual-tls`.

## Related documentation

- [Generated-SDK feature matrix](sdk-features.md) (generated from acceptance tests)
- [SDK generation capabilities](sdk-capabilities.md)
- [Runtime environment credentials](credential-env.md)
- [SDK generation guide](../guide/sdk-generation.md)
- Implementation: `crates/suspect-codegen/src/http_protocol/`
