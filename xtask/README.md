# Workspace automation (`xtask`)

Workspace maintenance, local CI mirroring, generated-file blessing, ADR
scaffolding, version synchronization, corpus fetching, and SDK verification
tasks run via `cargo xtask <TASK>`.

See [CONTRIBUTING.md](../CONTRIBUTING.md) and the
[developer tools reference](../docs/reference/developer-tools.md).

## Tasks

```sh
cargo xtask --help
```

| Task | Description |
|---|---|
| `cargo xtask ci [JOB...] [--list] [--skip-missing]` | Runs every CI job locally with the exact same commands (`fmt`, `clippy`, `test`, `docs`, `links`, `bench-smoke`, `corpus-validation`, `platform-smoke`, `vscode-extension`, `zed-extension`, `rules-runtime`, `check-versions`, `dist-check`, etc.). |
| `cargo xtask bless` | Runs every bless test with `SUSPECT_BLESS=1` to regenerate `docs/reference/cli.md`, `diagnostics.md`, `config.md`, `environment.md`, `sdk-features.md`, `editors/vscode/schemas/*.schema.json`, and CLI/LSP goldens. |
| `cargo xtask adr <slug>` | Creates the next numbered ADR under `docs/adr/NNNN-<slug>.md` (validated by `cargo test -p xtask`). |
| `cargo xtask verify-sdk [options]` | Runs the maintained twelve-language SDK verification plan (`--check-syntax` verifies all referenced doc and suite paths). |
| `cargo xtask verify-sdk-demo [options]` | Verifies the five-backend demo scope (`examples/sdk-demo.json`). |
| `cargo xtask bump <version>` | Updates the single toolchain version across all workspace crates, lockfiles, `editors/vscode`, `editors/zed`, and `rules-runtime`, and prepends `CHANGELOG.md` via `git-cliff` when installed. |
| `cargo xtask check-versions [--tag vX.Y.Z]` | Fails when any version line (or release tag) differs. |
| `cargo xtask fetch-corpus [--force]` | Downloads real-world OpenAPI specs into gitignored `corpus/` for `corpus-validation` and benchmarks. |
| `cargo xtask gen-fixtures [options]` | Generates deterministic synthetic OpenAPI 3.1 fixtures (`--paths N`, `--schemas N`, `--format json\|yaml`, `--circular`, `--seed S`, `--out FILE`, `--all`). |

## Repository guards (`cargo test -p xtask`)

`xtask/src/docs_paths.rs` enforces three repository-wide invariants on every CI
run:

1. Every `docs/...` path cited in non-Markdown source files exists on disk.
2. `verify-sdk --check-syntax` reports `readyToBuild: true`.
3. Every ADR under `docs/adr/` follows `NNNN-kebab-case.md`, starts with `# `,
   has no duplicate numbers, and is listed in `docs/adr/README.md`.
