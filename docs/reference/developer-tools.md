# Developer tools, `xtask`, and verification scripts

Reference for internal benchmarking, evidence auditing, workspace automation
(`cargo xtask`), and native SDK verification tooling in `tools/`. For setup and
contributing guidelines, see [CONTRIBUTING.md](../../CONTRIBUTING.md).

## Built-in CLI developer commands (`suspect dev`)

### `suspect dev bench`

Times each stage of the pipeline on one fixture using `std::time::Instant` over
`--iters` runs (default `3`) and prints mean milliseconds per stage in `text`
or `json`:

```console
$ suspect dev bench examples/contract-testing/petstore.openapi.yaml --iters 5
$ suspect dev bench corpus/stripe.yaml --format json
```

Measured stages (`BenchReport`):

- `parse_ms` — raw source load + tree-sitter CST parse
- `low_model_ms` — CST + `suspect-low` ordered model + family sniffing
- `resolve_ms` — full `$ref` workspace closure build
- `validate_ms` — semantic OpenAPI validation (`suspect-validate`)
- `lint_ms` — Spectral-compatible lint pass (`suspect-lint`)
- `lsp_edit_ms` — incremental 1 KB insertion reparse simulating an LSP keystroke
- `schema_compile_ms` — compiling every component schema to JSON Schema 2020-12
- `jsonpath_ms` — evaluating `$..['$ref']` across the entire document
- `overlay_ms` — applying a 5-action overlay

### `suspect dev evidence`

Audits the twelve-language SDK feature matrix (`suspect-codegen::features`)
against the checked-in acceptance test files and behavioral fragments:

```console
$ suspect dev evidence
$ suspect dev evidence --format json
```

Exits `0` when every claimed `(backend, feature)` pair points to an existing
evidence file, and `1` if any declared claim is missing its test file.

## Workspace automation (`cargo xtask`)

Run `cargo xtask --help` from the repository root (source:
[`xtask/`](../../xtask/README.md)):

| Command | Purpose |
|---|---|
| `cargo xtask ci [JOB...] [--list] [--skip-missing]` | Runs the exact CI jobs locally (`fmt`, `clippy`, `test`, `docs`, `links`, `bench-smoke`, `corpus-validation`, `platform-smoke`, `vscode-extension`, `zed-extension`, `rules-runtime`, `check-versions`, etc.). |
| `cargo xtask bless` | Regenerates all checked-in generated files (`docs/reference/cli.md`, `diagnostics.md`, `config.md`, `environment.md`, `sdk-features.md`, `editors/vscode/schemas/*.schema.json`, CLI/LSP goldens, and the hashes of generated packages in `crates/suspect-codegen/tests/fixtures/frozen/`) under `SUSPECT_BLESS=1`. |
| `cargo xtask adr <slug>` | Scaffolds the next numbered ADR under `docs/adr/NNNN-<slug>.md` and reminds you to add it to `docs/adr/README.md`. |
| `cargo xtask verify-sdk [options]` | Runs the maintained twelve-language SDK verification plan (`--check-syntax` checks doc and suite path wiring). |
| `cargo xtask verify-sdk-demo [options]` | Verifies the five-backend M3/M6 demo scope (`examples/sdk-demo.json`). |
| `cargo xtask bump <version>` | Updates the synchronized toolchain version across Cargo manifests, lockfiles, `editors/vscode`, `editors/zed`, and `rules-runtime`, then prepends `CHANGELOG.md` via `git-cliff` if installed. |
| `cargo xtask check-versions [--tag vX.Y.Z]` | Fails if any workspace/editor/runtime version line (or release tag) drifts out of sync. |
| `cargo xtask fetch-corpus [--force]` | Downloads real-world OpenAPI specs (GitHub, Stripe, Kubernetes, DigitalOcean, GitLab, Petstore, etc.) into gitignored `corpus/`. |
| `cargo xtask gen-fixtures [options]` | Generates deterministic synthetic OpenAPI 3.1 benchmark fixtures (`--paths`, `--schemas`, `--format json|yaml`, `--circular`, `--seed`, `--all`). |

## Verification and performance scripts (`tools/`)

See [`tools/README.md`](../../tools/README.md) for usage details:

- **`tools/native-setup.sh`**: provisions pinned per-backend tool directories
  under `target/` (TypeScript compilers/bundlers, Python venvs, etc.) required
  by opt-in `#[ignore]` native SDK acceptance suites.
- **`tools/sdk-native-costs/`**: collects and verifies native SDK compile,
  bundle, and runtime cost measurements for `cargo xtask verify-sdk` across all
  twelve language drivers.
- **`tools/sdk-session-perf/`**: builds, calibrates, compares, and diagnoses
  incremental SDK generation session latency benchmarks
  ([SDK session performance](../design/sdk-session-performance.md)).
- **`tools/sdk-terraform-*.py`**: strict local Terraform provider acceptance,
  API-error ownership proofs, checksummed Go SDK module-boundary checks, and
  supplemental variant controls.

## Repository GitHub Actions workflows (`.github/workflows/`)

| Workflow | Triggers | Purpose |
|---|---|---|
| `ci.yml` | push (`main`), PR | Runs core Rust CI jobs (`fmt`, `clippy`, `test`, `test-windows`, `test-macos`, `docs`, `links`, `cargo-deny`, `bench-smoke`, `corpus-validation`, `check-versions`, `dist-check`) via `cargo xtask ci <job> --ci`. |
| `platform.yml` | push (`main`), PR | Runs `platform-smoke` (mock/record/replay contract tests), `vscode-extension`, `zed-extension`, and `rules-runtime`. |
| `application-targets.yml` | push (`main`), PR | Builds and verifies the Go/Cobra API CLI (`gen cli`) and TypeScript stdio MCP server (`gen mcp`) against loopback HTTP fixtures. |
| `site.yml` | push (`main`), PR, dispatch | Syncs docs, typechecks, prerenders `site/` (`suspect.dev`), and deploys to Cloudflare Workers Static Assets on `main`. |
| `docs.yml` | push (`main`), dispatch | Builds workspace Rustdoc (`RUSTDOCFLAGS="-D warnings"`) and publishes API docs to GitHub Pages. |
| `release.yml` | tag `v*`, PR (`plan`) | Generated by `cargo-dist` from `dist-workspace.toml`: builds 7-target release archives, SHA-256 checksums, installers, Homebrew formula, GitHub Release, and calls editor packaging/publishing. |
| `package-editors.yml` | `workflow_call` | Verifies versions against the release tag, builds/tests/packages the VS Code `.vsix`, and smoke-tests release archives. |
| `publish-editors.yml` | `workflow_call` | Publishes `.vsix` to VS Code Marketplace / Open VSX and opens the Zed registry submodule PR (in the `release` environment). |
| `action-smoke.yml` | dispatch / action edits | Exercises `.github/actions/suspect` across runner OSes with both release downloads and `version: source`. |
| `native-evidence.yml` | daily schedule (`04:17 UTC`) | Installs native language toolchains via `tools/native-setup.sh`, runs opt-in `#[ignore]` SDK acceptance suites, and publishes `suspect dev evidence` alongside run results. Opens one `native-suites` issue while a suite fails and closes it when all pass. `gh workflow run native-evidence.yml -f backend=go` runs a single backend from `.github/native-suites.json`. |
| `sdk-session-performance.yml` | dispatch (`smoke`/`calibrate`/`compare`) | Collects and compares attributable SDK session latency benchmarks via `tools/sdk-session-perf/`. |
