# Benchmarks

Criterion micro-benchmarks and end-to-end measurements for the `suspect`
pipeline, built with the workspace release profile (`lto = "thin"`,
`codegen-units = 1`).

Run the workspace Criterion suite locally:

```console
cargo xtask fetch-corpus
cargo bench --workspace -- --quick
# Single suite:
cargo bench -p <crate> --bench <name> -- --quick
```

For quick stage-by-stage timing on any local document using the shipped binary:

```console
suspect dev bench <spec.yaml> --iters 10
```

## Corpus

Real-world OpenAPI specifications fetched into `corpus/` (gitignored) by
`cargo xtask fetch-corpus`, mirrored from upstream public sources rather than
vendor test trees:

| Spec | Size | Family | Schemas | Source / License |
|---|---|---|---|---|
| `stripe.yaml` (Stripe `spec3.yaml`) | 6.4 MB | OAS 3.0 | 1,440 | Upstream vendor terms |
| `stripe-sdk.yaml` (Stripe `spec3.sdk.yaml`) | 11.1 MB | OAS 3.0 | 1,721 | Upstream vendor terms |
| `api.github.com.yaml` (GitHub REST) | 9.4 MB | OAS 3.1 | 969 | Upstream vendor terms |
| `kubernetes-swagger.yaml` | 4.4 MB | Swagger 2.0 (JSON) | — | Upstream vendor terms |
| `digitalocean.yaml` | 111 KB | OAS 2.0/3.0 | — | Upstream vendor terms |
| `petstore-expanded.yaml` | 5 KB | OAS 3.0 | 4 | OAI OpenAPI-Specification (Apache-2.0) |

The fetched corpus also includes five additional OAI conformance examples
(`petstore`, `api-with-examples`, `callback-example`, `link-example`, `uspto`),
APIs.guru snapshots (`docusign`, `asana`, `gitlab` fallback; CC0-1.0), and
synthetic stress fixtures (`generated_100x100`, `generated_1000x1000`,
`generated_2000x2000` with circular `$ref` chains).

Every CI run validates the full corpus with a no-panic guarantee via
`cargo test -p suspect-cli --test corpus_suite` (`corpus-validation` job);
per-spec diagnostic counts are snapshotted in
`crates/suspect-cli/tests/fixtures/corpus-report.json`.

## Large-spec Criterion baseline

Measured with Criterion `--quick` on AMD Ryzen 9 7950X3D (32 threads),
Linux, release profile. Numbers below are observational baselines, not hard CI
gates (see [ADR 0033](docs/adr/0033-performance-numbers-are-observations.md)).

### Syntax layer (tree-sitter CST)

| Benchmark | Median |
|---|---|
| `corpus_parse/stripe_yaml` (6.4 MB, explicit YAML) | 343.3 ms |
| `corpus_parse/stripe_sdk_yaml` (11.1 MB) | 525.0 ms |
| `corpus_parse/github_yaml` (9.4 MB) | 548.0 ms |
| `corpus_parse/kubernetes_yaml` (4.4 MB JSON-in-`.yaml`) | 181.6 ms |
| `corpus_parse/stripe_yaml_autodetect` | 343.7 ms |
| `corpus_parse/kubernetes_yaml_autodetect` | 249.8 ms |
| `corpus_parse/petstore_expanded_yaml` | 265.5 µs |
| `syntax/json/1000x1000/with_format` (2.8 MB) | 94.6 ms |
| `syntax/yaml/2000x2000-circular/with_format` (2.7 MB) | 365.5 ms |
| `incremental_reparse/stripe_1kb_insert` | 1.5 ms |

Throughput is ~19 MiB/s for YAML (tree-sitter grammar-bound) and ~30 MiB/s for
JSON. An incremental 1 KB edit into the 6.4 MB Stripe document reparses in
~1.5 ms (~230× faster than a full parse), which drives the LSP edit loop.

### Low model and source layer

| Benchmark | Median |
|---|---|
| `corpus_low/stripe_yaml` (parse + low view) | 445.7 ms |
| `corpus_low/github_yaml` | 765.5 ms |
| `corpus_low/kubernetes_yaml` | 286.6 ms |
| `corpus_traverse/stripe_schemas_walk_100` | 843.8 µs |
| `low/pointer_lookup/paths_100_get_yaml_100x100` (100 lookups) | 4.7 ms |
| `low/entries/components_schemas_yaml_100x100` | 50.7 µs |
| `line_index/stripe_yaml` (6.4 MB) | 1.2 ms |
| `encoding_transcode/utf16le_to_utf8_1mb` | 1.7 ms |
| `uri_join/x10_000_fragment_refs` | 298.9 µs |

### `$ref` engine

| Benchmark | Median |
|---|---|
| `ref/corpus_load/stripe` (cold `load_all`, 6.4 MB) | 589.1 ms |
| `ref/corpus_load/stripe-sdk` (11.1 MB) | 883.8 ms |
| `ref/corpus_load/api.github.com` | 986.5 ms |
| `ref/corpus_load/kubernetes-swagger` | 359.3 ms |
| `ref/corpus_cycles/stripe` (cycle census) | 157.4 ms |
| `ref/corpus_cycles/api.github.com` | 274.6 ms |
| `ref/corpus_resolve/stripe_yaml_schema_pointers_50` (warm memo) | 31.5 ms |
| `ref/cold_load_all/yaml_2000x2000_circular` (2.7 MB) | 669.9 ms |
| `ref/cycle_census/yaml_2000x2000_circular` | 175.5 ms |
| `ref/warm_resolve_pointer/schema_pointers_100_yaml_2000x2000` | 85.0 ms |

Stripe's 708 folded-block-scalar `$ref`s (`$ref: >-`) decode and resolve as
local edges (regression-tested by `block_scalar_refs_resolve`).

### JSONPath (RFC 9535)

| Benchmark | Median | Matches |
|---|---|---|
| `$..['$ref']` over `stripe.yaml` | 237.2 ms | 3,895 |
| `$..schema` over `stripe.yaml` | 242.7 ms | 3,160 |
| `$.components..properties.*` over `api.github.com.yaml` | 416.9 ms | 36,517 |
| `$.paths.*.get.responses` over `api.github.com.yaml` | 5.8 ms | 637 |

### Schema validation (JSON Schema 2020-12)

| Benchmark | Median |
|---|---|
| `compile_corpus/all_stripe_component_schemas` (1,440 schemas) | 120.4 ms |
| `validate_instances/25_stripe_schemas_3_instances_each` | 698.4 µs |
| `validate/medium_instance` | 27.2 µs |
| `validate_first/invalid_instance` | 3.7 µs |

~83 µs per schema compile; all 1,440 Stripe component schemas compile cleanly.

### Semantic validation, linting, overlay, and Arazzo

| Benchmark | Median | Notes |
|---|---|---|
| `corpus_validate/stripe` | 3,514 ms | 6.4 MB OAS 3.0 |
| `corpus_validate/api.github.com` | 13,013 ms | 9.4 MB OAS 3.1 |
| `corpus_validate/petstore-expanded` | 1.1 ms | 5 KB OAS 3.0 |
| `corpus_lint/stripe` | 4,787 ms | Captured on initial 21-rule OAS pack (now 52 built-in rules across OAS, security, Overlay, and Arazzo) |
| `corpus_lint/api.github.com` | 10,260 ms | Initial 21-rule pack |
| `corpus_lint/digitalocean` | 1,076 ms | Initial 21-rule pack |
| `corpus_lint/petstore-expanded` | 1.4 ms | Initial 21-rule pack |
| `overlay/corpus_apply/10_actions_over_digitalocean_yaml` | 45.3 ms | — |
| `overlay/apply/11_actions_over_yaml_100x100` | 168.5 ms | — |
| `arazzo/new_and_validate_2_workflows_x_5_steps` | 242.9 µs | — |
| `arazzo/parse_embedded_10_exprs_x1000` | 983.4 µs | — |

### Typed OAS traversal and LSP operations

| Benchmark | Median |
|---|---|
| `typed_traversal/stripe_yaml/load_and_walk` (589 ops, 416 paths) | 12.7 ms |
| `typed_traversal/github_yaml/load_and_walk` (1,221 ops) | 35.3 ms |
| `did_open/stripe_yaml/parse` | 320.2 ms |
| `did_change/stripe_yaml/incremental_100` | 1.5 ms |
| `did_change/stripe_yaml/incremental_1000` | 1.5 ms |
| `did_change/stripe_yaml/incremental_10000` | 1.9 ms |
| `did_change/stripe_yaml/full_reparse_control_10kb` | 163.9 ms |
| `goto_def/stripe_yaml/node_at` | 1.5 µs *(after O(log n) probe rewrite; previously 109.8 ms)* |
| `goto_def/stripe_yaml/goto_definition` | 3.6 ms *(after O(log n) probe rewrite; previously 114.5 ms)* |
| `hover/stripe_schema_node/hover_markdown` | 227.1 ms |
| `completion/petstore/context_at_ref_candidates` | 97.0 µs |
| `symbols_folding/github_yaml/document_symbols` | 9.9 ms |
| `symbols_folding/github_yaml/folding_ranges` | 180.3 ms |
| `diagnostics_pipeline/stripe_yaml/compute_diagnostics` | 11,057 ms |
| `diagnostics_pipeline/digitalocean/compute_diagnostics` | 1,063 ms |

Re-measured on Apple M5 Pro (18 cores, macOS 27, rustc 1.99.1) for incremental
edits on `stripe.yaml`: `incremental_100` 1.49 ms, `incremental_1000` 1.68 ms,
`incremental_10000` 1.79 ms (upper bound 1.83 ms), full reparse 106.6 ms.

## Editor check-pass latency (63k-line OAS 3.1 workspace)

Measured with `crates/suspect-cli/tests/lsp_bench.rs` (release build) on a
63k-line (2.5 MB) OpenAPI 3.1 workspace (`SUSPECT_BENCH_ROOT`), Apple M5 Pro
(18 cores, macOS 27, rustc 1.99.1). Cold open is the median of 7 runs; edit
churn, mixed load, and open burst are single-run observations.

| Workload | Without codegen admission | With codegen admission |
|---|---|---|
| Cold open (first hover, symbols, folds, diagnostics) | 2,218 ms | 2,262 ms |
| Edit-churn diagnostics mean | 1,458 ms | 1,458 ms |
| Mixed-load p95 | 1,949 ms | 1,928 ms |
| Open-burst worst | 4,151 ms | 4,404 ms |

`check_document` runs semantic validation and SDK admission on scoped threads
alongside linting, so enabling codegen admission adds negligible wall-clock
time beyond lint (~1.1–1.25 s on that 63k-line file; policy, suppression, and
LSP mapping take < 4 ms combined).

## Runtime and throughput benchmarks (small fixtures)

Measured separately on small/synthetic fixtures and loopback HTTP workloads
(`crates/suspect-cli/examples/platform_bench.rs`, gateway/load Criterion
suites). These are not directly comparable to the multi-megabyte single-file
corpus numbers above.

| Workload | Target | Measured |
|---|---|---|
| Fast-path parse + IR (small spec) | < 10 ms | 7.5 ms |
| Lint p95/file (small spec) | ≤ 50 ms | 42 ms |
| Validate p95/file (small spec) | ≤ 50 ms | 44 ms |
| Gateway startup | < 1 s | ~880 ms |
| Arazzo executor per step | ≤ 100 µs | 3.6 µs |
| Load generator per request (in-process, incl. metrics) | ≤ 15 µs | ~4 µs CPU, 0.5 µs wall @ 8 workers |
| Load generator sustained vs local mock gateway | ≥ 20k req/s | 43k req/s (0 dropped samples, p99 1.15 ms) |
| Load metrics aggregator ingest | ≥ 200k samples/s | 64M samples/s |
| Gateway mock throughput | ≥ 30k req/s | 95–127k req/s |
| Gateway replay throughput | ≥ 50k req/s | 88–146k req/s |
| Prepared docs rendering | ≥ 400 MiB/s | 1.6–1.9 GB/s |
| Watch save-to-rerun event latency | < 150 ms | ~10 ms |

For incremental SDK session measurements, see
[SDK session performance](docs/design/sdk-session-performance.md).

## Bottleneck profiles and target status

Sampling profiles (`perf`, top self symbols) on the 6.4 MB `stripe.yaml`
corpus highlight two distinct ceilings:

- **Parse (`corpus_parse/stripe_yaml`)** — bound by vendored tree-sitter
  runtime and YAML scanner (`ts_subtree_release`/`retain`,
  `external_scanner_scan`, `ts_lexer__advance`). Application-level leverage is
  the incremental reparse path (~1.5 ms vs 164–343 ms full).
- **Lint & `$ref` scan (`corpus_lint/stripe`, `corpus_load/stripe`)** — bound
  by CST traversal allocation and cursor overhead under
  `SNode::{mapping_entries, kind, content, scalar_bytes}`. Switching
  `mapping_entries` to cursor-based iteration without per-node `Vec`
  materialization is the primary optimization lever.

| Target | Large-corpus measurement | Status |
|---|---|---|
| LSP keystroke reparse ≤ 3 ms p99 | 1.49–1.83 ms incremental on 6.4 MB | **PASS** |
| Parse + index 1 MB YAML ≤ 15 ms | ~50 ms/MB YAML (tree-sitter grammar-bound) | MISS (grammar-bound) |
| 10 MB multi-file load ≤ 80 ms | 0.9–1.0 s cold for 9–11 MB single files | MISS (grammar + traversal) |
| Validate 10 MB ≤ 300 ms | 3.5 s on 6.4 MB `stripe.yaml` | MISS (CST traversal) |
| Lint 10 MB ≤ 500 ms | 4.8 s on 6.4 MB `stripe.yaml` | MISS (CST traversal) |
| Peak memory ≤ 4× input | Not yet systematically measured | UNMEASURED |

## Optimization highlights

- **Cycle census**: laminar-interval successor build + single-pass pointer
  resolution reduced `generated_2000x2000.yaml` from 10.97 s to 168 ms (65×).
- **Semantic tokens**: single DFS with incremental path snapshots reduced
  `stripe.yaml` from 42 s to 170 ms (250×).
- **`node_at` / go-to-definition**: two `O(log n)` byte-range probes reduced
  `node_at` from 110 ms to 1.5 µs and full `goto_definition` from 114 ms to
  3.6 ms.
- **LSP diagnostics pipeline**: per-document generation counters, lock-free
  diagnostic computation, `did_close` cache eviction, and parallel
  validate/admission/lint execution in `check_document`.
- **Lint query cache**: `Arc`-shared `NodeList` per distinct JSONPath `given`
  expression evaluates shared queries once per document instead of once per
  rule.
- **Folded block-scalar `$ref` decoding**: fixed 708 misclassified Stripe
  `$ref: >-` edges uncovered by the corpus benchmarks.
