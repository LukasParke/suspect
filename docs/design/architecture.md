# System architecture

`suspect` is organized as a 25-crate Rust workspace built around one invariant:
**parse once into a lossless, source-mapped representation and reuse it across
every surface** — validation, linting, overlays, diffing, contract testing, load
testing, mock/replay gateway, LSP language server, documentation generation,
and twelve-language native SDK generation.

Architectural trade-offs are recorded individually in [`docs/adr/`](../adr/README.md)
(`0001`–`0041`).

## Layered pipeline

```text
+---------------------------------------------------------------------------+
| Surfaces                                                                  |
|  suspect-cli (`suspect`)  |  suspect-lsp (`suspect lsp`)                  |
|  editors/vscode, editors/zed, rules-runtime (Bun), site (suspect.dev)     |
+---------------------------------------------------------------------------+
         |                 |                     |                |
         v                 v                     v                v
+-----------------+ +--------------+ +-------------------+ +----------------+
| Quality & Policy| | Execution &  | | Traffic & Gateway | | Generation     |
| suspect-check   | | Testing      | | suspect-gateway   | | suspect-codegen|
| suspect-validate| | suspect-test | | suspect-journal   | | suspect-gen    |
| suspect-lint    | +--------------+ +-------------------+ | suspect-artifact|
| suspect-rules   |         \                   /          +----------------+
| suspect-diag    |          v                 v                    |
| suspect-config  |         +-------------------+                   |
+-----------------+         |  suspect-runtime  |                   |
         |                  +-------------------+                   |
         v                            |                             v
+---------------------------------------------------------------------------+
| Models, Schemas & IR                                                      |
|  suspect-oas    |  suspect-schema  |  suspect-ir (`IrSpec` & `Contract`)  |
|  suspect-overlay|  suspect-arazzo                                         |
+---------------------------------------------------------------------------+
                                      |
                                      v
+---------------------------------------------------------------------------+
| Parsing, References & Queries (zero-copy over source bytes)               |
|  suspect-source -> suspect-syntax -> suspect-low -> suspect-ref           |
|                                              \----> suspect-jsonpath      |
+---------------------------------------------------------------------------+
```

## Crate responsibilities

### 1. Parsing, references, and queries

| Crate | Role |
|---|---|
| [`suspect-source`](../../crates/suspect-source/README.md) | File/mmap loading (`MMAP_THRESHOLD`), UTF-8/UTF-16 decoding and BOM stripping, O(log n) `LineIndex`, strict RFC 3986 `Uri` canonicalization ([ADR 0015](../adr/0015-strict-rfc3986-uris.md)). |
| [`suspect-syntax`](../../crates/suspect-syntax/README.md) | Lossless tree-sitter CSTs for JSON and YAML using vendored grammars, patched to widen YAML row tracking from `int16_t` to `int32_t` so 100k+-line specs never corrupt ([ADR 0001](../adr/0001-own-the-yaml-stack.md), [ADR 0002](../adr/0002-fail-closed-fast-yaml-reader.md)). |
| [`suspect-low`](../../crates/suspect-low/README.md) | Generic ordered document model (`LowDoc`, `NodeRef`, `Pointer`) with byte-accurate source maps, YAML 1.2 scalar typing, transparent alias and `<<` merge-key resolution, duplicate-key diagnostics, and spec-family sniffing (`Oas2`, `Oas30`, `Oas31`, `Oas32`, `Arazzo10`, `Overlay10`, `Load10`). |
| [`suspect-ref`](../../crates/suspect-ref/README.md) | Multi-document `Workspace` `$ref` engine with memoized resolution, legal vs illegal cycle classification (never overflows or hangs), explicit allowlists, and hash-pinned offline acquisition ([ADR 0013](../adr/0013-remote-references-are-pinned.md), [ADR 0014](../adr/0014-acquisition-uses-a-sandboxed-curl.md)). |
| [`suspect-jsonpath`](../../crates/suspect-jsonpath/README.md) | Iterative RFC 9535 JSONPath engine (`Path::parse`, `Path::query`) with §2.4 function extensions (`length`, `count`, `match`, `search`, `value`) returning deduplicated, document-ordered `NodeRef`s. |

### 2. Models, schemas, and intermediate representation

| Crate | Role |
|---|---|
| [`suspect-oas`](../../crates/suspect-oas/README.md) | Zero-copy lazy typed views over OpenAPI 2.0/3.0/3.1/3.2 documents (`OpenApi`, `Operation`, `Schema`, etc.), `$ref`-transparent and cycle-safe through a shared `Session`. |
| [`suspect-schema`](../../crates/suspect-schema/README.md) | Two validation boundaries: a source-bound JSON Schema 2020-12 `Compiler` (with `$id`, `$dynamicRef`, OpenAPI 3.0 dialect normalization) and an immutable `OwnedCompiler` emitting versioned validation programs (`v1`/`v2`/`v3`) for generated SDK codecs ([owned validation](owned-validation.md), [ADR 0019](../adr/0019-owned-validation-program.md)–[ADR 0024](../adr/0024-directional-annotations-relax-requiredness-only.md)). |
| [`suspect-ir`](../../crates/suspect-ir/README.md) | Two representations over a loaded workspace: owned `IrSpec` snapshots (indexed operations, flattened component schemas, schema dependency graph, deterministic `faker`) used by testing/gateway/templates, and lossless source-addressed `Contract` views used by SDK codegen ([ADR 0008](../adr/0008-sdks-generate-from-the-source-addressed-contract.md), [OAS 3.2 contract](oas32-contract.md)). |
| [`suspect-overlay`](../../crates/suspect-overlay/README.md) | Overlay 1.0/1.1 document parsing, validation, sequential `apply` and `explain` over an owned ordered `Value` tree, canonical YAML/JSON emission, and revision-to-overlay synthesis (`synthesize_overlay`). |
| [`suspect-arazzo`](../../crates/suspect-arazzo/README.md) | Arazzo 1.0/1.1 document models, full runtime-expression grammar (`Expr`, `rex`, embedded `{...}`), AsyncAPI channel/message reader for Arazzo 1.1 message steps, and structural/cross-reference validation. |

### 3. Quality, policy, and configuration

| Crate | Role |
|---|---|
| [`suspect-diag`](../../crates/suspect-diag/README.md) | Shared `Finding`, `Severity`, rule metadata, and `text`, `json`, `sarif` (2.1.0), and `junit` renderers. |
| [`suspect-config`](../../crates/suspect-config/README.md) | Single settings schema (`schema::SETTINGS`) for `.suspect.yaml` and `suspect.project.json`, JSON Schema generator, and unified precedence (`default < .suspect.yaml < env < editor = flag`) ([ADR 0003](../adr/0003-one-configuration-schema.md)). |
| [`suspect-validate`](../../crates/suspect-validate/README.md) | Deterministic semantic validation battery over OpenAPI 3.x (operations, paths, parameters, responses, security, servers, tags, schemas, examples, webhooks, info). |
| [`suspect-lint`](../../crates/suspect-lint/README.md) | Spectral-compatible ruleset compiler and native rule packs (OpenAPI, security, Arazzo, Overlay, Markdown, quality). |
| [`suspect-rules`](../../crates/suspect-rules/README.md) | Rust host for the Bun TypeScript custom rule worker (`rules-runtime/`), evaluating selectors natively on `LowDoc` and enforcing per-run deadlines ([ts-rule-runtime](ts-rule-runtime.md), [ADR 0005](../adr/0005-custom-rules-in-a-bun-sidecar.md)). |
| [`suspect-check`](../../crates/suspect-check/README.md) | Single check pass and canonical rule registry (with Spectral aliases, suppression comments, and baselines) consumed identically by `suspect check`, `suspect ci`, and `suspect lsp`. |

### 4. Shared contract runtime, execution, traffic, and generation

| Crate | Role |
|---|---|
| [`suspect-runtime`](../../crates/suspect-runtime/README.md) | Single contract compliance engine (`check_response`, `check_request`, `Conformance`, `Dialect`, `Direction`) shared by the Arazzo executor, gateway, fuzzer, drift checker, and impact analyzer ([ADR 0004](../adr/0004-one-contract-runtime.md), [ADR 0036](../adr/0036-undeclared-replies-fail-contract-tests.md), [ADR 0037](../adr/0037-openapi-30-schemas-are-normalized-for-conformance.md)). |
| [`suspect-journal`](../../crates/suspect-journal/README.md) | Structured JSONL `Journal`, credential `Redactor`, append-only Suspect Cassette (`.scj`) format, and `causal` failure tracer (`suspect why`). |
| [`suspect-gateway`](../../crates/suspect-gateway/README.md) | Axum HTTP contract gateway (`mock`, `scenario`, `proxy`, `validate`, `record`, `replay`), deterministic hash-based fault injection, and the live `ContractBridge`. |
| [`suspect-test`](../../crates/suspect-test/README.md) | Arazzo plan compiler, observable executor (`ExecObserver`, retries, gotos, sub-workflows, AsyncAPI message broker, coverage), stateful DAG sequence generator, Arazzo suite synthesizer (`arazzo_gen`), phased open-loop load generator (`load`), and reporters ([ADR 0006](../adr/0006-load-testing-runs-the-arazzo-executor.md), [ADR 0038](../adr/0038-a-cassette-replays-by-request.md), [ADR 0041](../adr/0041-a-step-is-counted-once.md)). |
| [`suspect-artifact`](../../crates/suspect-artifact/README.md) | Confined (`cap-std`), atomic, content-addressed file writer with versioned `.suspect-artifacts.json` ownership tracking ([artifact ownership](../reference/artifact-ownership.md)). |
| [`suspect-gen`](../../crates/suspect-gen/README.md) | MiniJinja custom template engine, built-in filters, `suspect:begin:user-code` preservation splicing, and the `docs-md` starter preset. |
| [`suspect-codegen`](../../crates/suspect-codegen/README.md) | Shared SDK planner (HTTP protocol, models, owned validation programs, examples, admission, incremental sessions, compatibility reports) plus twelve native language backends, Terraform provider generation, Go/Cobra CLI generation, and TypeScript MCP server generation ([ADR 0008](../adr/0008-sdks-generate-from-the-source-addressed-contract.md)–[ADR 0035](../adr/0035-one-server-url-policy.md)). |

### 5. User-facing surfaces

| Component | Role |
|---|---|
| [`suspect-lsp`](../../crates/suspect-lsp/README.md) | `tower-lsp` LSP 3.17 server over stdio with incremental tree-sitter reparsing, pull/push diagnostics, cross-file navigation/rename, semantic Markdown tokens, inlay hints, code lenses, and custom `suspect/*` requests ([LSP feature matrix](../reference/lsp-features.md)). |
| [`suspect-cli`](../../crates/suspect-cli/README.md) | The `suspect` executable exposing every command with uniform exit codes (`0`/`1`/`2`/`130`) and graceful Ctrl-C draining ([command reference](../reference/cli.md)). |
| [`editors/vscode`](../../editors/vscode/README.md), [`editors/zed`](../../editors/zed/README.md) | Native editor extensions wrapping `suspect lsp` plus testing views, mock gateway controls, and live SDK/doc previews. |
| [`rules-runtime`](../../rules-runtime/README.md) | `@suspect/rules-sdk` TypeScript SDK, testing harness, and Bun NDJSON worker. |
| [`site`](../../site/README.md) | SvelteKit 2 + Svelte 5 static documentation and playground site (`suspect.dev`) synced directly from `docs/`, `BENCHMARKS.md`, and `CHANGELOG.md`. |

## Core design invariants

1. **Zero silent fallbacks**: unsupported OpenAPI features in SDK generation
   emit a source-linked admission diagnostic before writing any file
   ([ADR 0010](../adr/0010-refuse-what-cannot-be-represented.md)).
2. **Offline by default**: workspaces never fetch remote URLs during linting,
   testing, or generation; remote closures require an explicit SHA-256 pin
   manifest populated via `suspect acquire`
   ([ADR 0013](../adr/0013-remote-references-are-pinned.md)).
3. **One truth across CLI, CI, and editor**: `suspect-check` and
   `suspect-config` guarantee that `suspect check`, `suspect ci`, and
   `suspect lsp` report identical diagnostic codes, spans, and severities.
4. **One contract runtime**: `suspect-runtime` ensures `test run`, `test
   stateful`, `test fuzz`, `traffic gateway --mode validate`, `traffic drift`,
   and `diff impact` evaluate contract conformance identically
   ([ADR 0004](../adr/0004-one-contract-runtime.md)).
5. **Pure, deterministic, ownership-checked generation**: every generator runs
   without network or clock side effects, writes only changed bytes atomically,
   and refuses to clobber unowned files
   ([ADR 0009](../adr/0009-generation-is-pure.md)).

## Detailed normative specifications

- [Shared HTTP protocol plan](http-protocol.md)
- [OpenAPI 3.2 HTTP Contract indexing](oas32-contract.md)
- [Owned validation boundary](owned-validation.md)
- [Owned applicators (v2)](schema-applicators.md)
- [Owned resources and dynamic references (v3)](schema-resources.md)
- [Owned SDK schema dialect admission](schema-dialects.md)
- [Native scoped-validation adoption](schema-native-adoption.md)
- [Standalone schema URI references](schema-uris.md)
- [Pinned remote acquisition and offline closure](pinned-closure.md)
- [Validated SDK example planning](sdk-examples.md)
- [SDK session performance](sdk-session-performance.md)
- [SDK elimination audit](elimination-audit.md)
- [TypeScript custom rules on Bun](ts-rule-runtime.md)
