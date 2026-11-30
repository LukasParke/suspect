# SDK generation capabilities

Matrix version: **`suspect-sdk-capabilities-v5`**.

SDK generation uses one pipeline: source-addressed `Contract` → typed native
plans → models, checked codecs, HTTP clients, packages, and documentation →
ownership-aware artifacts. `suspect gen sdk`, `suspect gen session`, editor
generation, and `suspect diff sdk` all use the same twelve-backend registry. All
twelve backends are compiled in by default; run `suspect gen profiles --format json`
to inspect the profiles available in a binary.

## Native profiles

| Language | `gen sdk --profile` | Package and docs | Verified native scope |
| --- | --- | --- | --- |
| Python | `python-http` | Wheel-source package, `py.typed`, docstrings, and Sphinx | Installed sync/async consumers, strict package/consumer `mypy`, examples, and docs on Python 3.11 / 3.14 |
| Go | `go-http` | Standard-library module, Go doc, and Sphinx | Independent consumers, native type controls, examples, and docs on Go 1.23 / 1.27 |
| Swift | `swift-http` | Swift Package Manager, native comments, and DocC | Exact codecs, cancellation, types, docs, and shared vectors on Swift 6.0 / 6.3 (macOS SDK 15.4+) |
| Rust | `rust-http` | Cargo package, Rustdoc, and doctests | Installed consumers, codecs, native types, wire/security/docs tests on Rust 1.88+; dependency-free models, opt-in custom HTTP and `reqwest`/`rustls` |
| TypeScript / JavaScript | `typescript-http` | ESM package with `.d.ts`, TSDoc, and TypeDoc | Installed TS/JS consumers, strict positive/negative types, Node/browser support, native docs, exact codecs, and bounded request/response views |
| Java | `java-http` | Maven packages and Javadoc | Installed JDK 21 / 25 consumers, immutable models, sync/`CompletableFuture` calls, exact codecs, native docs, and source metadata |
| C# | `csharp-http` | NuGet, compiler XML docs, and native reference pages | .NET 8 / 10 consumers, `Task`/cancellation, exact codecs, wire/resource controls, and positional multipart |
| Kotlin | `kotlin-http` | Maven and Dokka | JDK 21 / 25, Kotlin 2.4 / coroutines 1.11 / Dokka 2.2; installed typed coroutine consumers and protocol matrices |
| Ruby | `ruby-http` | Gems, YARD, RBS, and Steep | Ruby 3.3 / 4.0 installed keyword-model consumers, exact codecs, protocols, and native docs/types |
| PHP | `php-http` | Composer, PHPStan, and PHPDoc | PHP 8.3 / 8.5 installed typed consumers, protocol tests, and strict static analysis |
| Dart | `dart-http` | `pub` packages and `dartdoc` | Dart 3.9 / 3.13 VM and compiled JavaScript, strict analysis, native docs, and browser consumers |
| C++ | `cpp-http` | CMake, `libcurl`, and Doxygen | C++20/`libcurl` profile; installed CMake consumers, RAII/resource controls, exact codecs, and protocol exchanges |

## Contract and runtime scope

Admission succeeds only for implemented representations and validation
profiles. Unsupported selected features produce source-linked diagnostics before
artifacts are written ([ADR 0010](../adr/0010-refuse-what-cannot-be-represented.md)).

| Area | Scope |
| --- | --- |
| Input | Source-addressed local/split documents and explicitly acquired pinned/offline closures, exact values, stable physical URI/pointer identities, and source spans |
| Dialects | OpenAPI 3.0, 3.1, and 3.2 context with dialect-aware owned compilation. Ignored OpenAPI 3.0 reference siblings cannot alter the effective closure. OpenAPI 2.0 (Swagger) is upgraded via `suspect upgrade` rather than compiled directly |
| Values and models | Explicit absence vs `null`, exact integer/decimal representations, source wire names, typed extras, finite recursive graphs, bounded native unions/intersections, and encode-time validation of mutable models. `xml` annotations are retained as provenance and never rename JSON properties |
| Validation | Checked owned programs retain exact operands, source identity, and finite evaluation policies across three frozen, additive envelopes ([ADR 0020](../adr/0020-validation-programs-are-versioned-and-frozen.md)): v1 static subset (`compile`), v2 scoped applicators (`compile_v2`), and v3 resources/dynamic references (`compile_v3`). Incomplete evaluation never becomes a pass |
| Resources | Contract indexes `$self`, `$id`, resource-local anchors, and dynamic candidates without acquisition authority. Runtime dynamic binding executes through the v3 program ([schema resources](../design/schema-resources.md)) |
| Directions | TypeScript/JavaScript supports `oas31-required-applicability-v1` request/response views; other HTTP profiles refuse active directional projections explicitly |
| HTTP | Shared descriptors cover standard/custom methods, server selection, OR/AND security, credential hooks, opt-in `sdk_defaults` OAuth token lifecycle and pagination ([SDK generation guide](../guide/sdk-generation.md)), parameter encodings, exact/range/default response dispatch, bodyless/binary/text/JSON media, headers/links, forms, multipart, typed SSE/JSON-lines streams, and incoming webhooks. Structured XML media is refused with a source-linked diagnostic; schema-less XML media is carried as bounded raw bytes |
| Interpretation | Standard OpenAPI semantics by default; non-standard idioms require an explicit [interpretation profile](#interpretation-profiles) |
| Examples | Source and synthesized examples lowered through native symbol/codec plans, with located diagnostics for invalid examples |
| Artifacts | Deterministic file sets, owner conflict detection, read-only drift checks, zero unchanged rewrites, and removal of obsolete owned files |
| Iteration | Shared `Contract` per snapshot, SHA-256 source/config identity, in-process caching, target-specific reuse, watch, check, and read-only preview |
| Compatibility | Separate source-aware native and wire findings across all twelve backends via `suspect diff sdk` |

## Interpretation profiles

Ordinary OpenAPI semantics are the default. Non-standard idioms are accepted
only through a named, versioned compatibility profile
([ADR 0012](../adr/0012-dialect-quirks-need-a-compatibility-profile.md)). The
set is closed; an unknown name fails configuration before emission:

| Profile | Meaning |
| --- | --- |
| `legacy-binary-string-v1` | In OpenAPI 3.1/3.2 binary media or parts, `type: string, format: binary` means raw bytes. JSON media keep string models. |
| `oas30-nullable-in-3.1-v1` | The OpenAPI 3.0 `nullable` keyword on 3.1/3.2 schemas adds or removes `"null"` from the same-object type. |
| `colon-path-parameters-v1` | A `/keys/:hash` segment becomes `/keys/{hash}` when a required path parameter of that name is declared; otherwise it is refused. |
| `schemaless-stream-events-v1` | A `text/event-stream` response with no event structure is admitted as an untyped frame stream. |
| `all-of-scoped-mode-v1` | Schemas with `allOf` intersections use the scoped (checked) model/codec path instead of unscoped projection. |

Select profiles with the repeatable `suspect gen sdk --compatibility-profile NAME`
flag or a top-level `compatibility_profiles` array in a `suspect gen session`
configuration (omitted means none). `suspect gen profiles --format json` lists
them under `compatibilityProfiles`. Profiles participate in revision and cache
keys; changing a profile between compared snapshots reports
`wire-interpretation-profile-changed` and
`native-interpretation-profile-changed`.

## Commands

```sh
suspect gen sdk examples/contract-testing/petstore.openapi.yaml \
  --profile typescript-http --package-name @example/petstore \
  --package-version 0.1.0 --output generated
```

Package name and version are required configuration. Repeat `--operation-id NAME`
for exact operation selection; omit it to attempt all outgoing operations. Add
`--check --format json` for read-only ownership/drift checking. Generation never
invokes native package managers ([ADR 0009](../adr/0009-generation-is-pure.md)).

`--import-name` configures Python/Swift identities, JVM packages, and native
Ruby/C#/PHP/C++ namespaces. TypeScript, Rust, and Dart derive their import
identity from the package name; Go uses package `sdk` within its configured
module. Those four targets reject an inapplicable import override.

Use [`suspect gen session`](../guide/sdk-incremental-generation.md) for
multi-target configuration, watch, and previews, and
[`suspect diff sdk`](../guide/sdk-compatibility-reports.md) for snapshot
comparison. `suspect gen template` renders the `docs-md` starter preset or
custom manifests; `suspect gen docs` renders HTML, Markdown, or SvelteKit API
documentation.

## Related documentation

- [Generated-SDK feature matrix](sdk-features.md) and [OpenAPI support matrix](openapi-matrix.md)
- Per-language notes:
  [TypeScript/JavaScript](../sdk/typescript/http.md),
  [Python](../sdk/python/http.md),
  [Go](../sdk/go/http.md),
  [Rust](../sdk/rust/http.md),
  [Swift](../sdk/swift/README.md),
  [Java](../sdk/java/README.md),
  [Kotlin](../sdk/kotlin/README.md),
  [C#](../sdk/csharp/README.md),
  [Ruby](../sdk/ruby/README.md),
  [PHP](../sdk/php/README.md),
  [Dart](../sdk/dart/README.md),
  [C++](../sdk/cpp/README.md)
- Architecture:
  [native schema adoption](../design/schema-native-adoption.md),
  [owned validation](../design/owned-validation.md),
  [validated SDK examples](../design/sdk-examples.md),
  [artifact ownership](artifact-ownership.md),
  [SDK session performance](../design/sdk-session-performance.md)
- Guides:
  [SDK generation](../guide/sdk-generation.md),
  [interpretation profiles](../guide/sdk-interpretation-profiles.md),
  [editor preview](../guide/sdk-editor-preview.md)
