# Contributing

## Layout

- `crates/` — the 25-crate Rust workspace; `crates/suspect-cli` builds the
  `suspect` binary (CLI and `suspect lsp`). See
  [docs/design/architecture.md](docs/design/architecture.md) for the layered
  architecture.
- `editors/vscode`, `editors/zed` — editor clients for `suspect lsp`;
  `editors/multiclient` holds Neovim/Zed smoke scripts.
- `rules-runtime/` — the `@suspect/rules-sdk` TypeScript SDK and Bun worker
  for custom rules ([README](rules-runtime/README.md)).
- `site/` — the SvelteKit 2 + Svelte 5 documentation and playground site for
  `suspect.dev` ([README](site/README.md)).
- `examples/` — runnable OpenAPI, Arazzo contract testing, load testing, and
  SDK demo fixtures ([README](examples/README.md)).
- `tests-fixtures/` — shared repository integration fixtures for TypeScript
  custom rules ([README](tests-fixtures/README.md)).
- `tools/` — native SDK toolchain provisioning, cost/session benchmarks, and
  Terraform acceptance scripts ([README](tools/README.md)).
- `xtask/` — `cargo xtask ci`, `bless`, corpus fetching, and SDK verification
  tasks ([README](xtask/README.md),
  [developer tools reference](docs/reference/developer-tools.md)).
- `docs/` — see [docs/README.md](docs/README.md) for guides, references,
  per-language SDK notes, architecture specs, and [ADRs](docs/adr/README.md).

## Crates

| Crate | Purpose |
|---|---|
| `suspect-source` | Loading: mmap, encodings (UTF-8/16, BOM), line indexes, URIs |
| `suspect-syntax` | Lossless tree-sitter CSTs (vendored grammars, patched for >32k-line YAML) |
| `suspect-low` | Ordered model, source maps, YAML 1.2 typing, aliases/merge keys, pointers |
| `suspect-ref` | `$ref` engine: workspace graph, cycle census (legal vs illegal), memos |
| `suspect-jsonpath` | RFC 9535 JSONPath over low nodes |
| `suspect-schema` | Source-bound JSON Schema validation and checked owned programs for SDK codecs |
| `suspect-oas` | Typed OpenAPI 3.x views; `$ref`-transparent, cycle-safe |
| `suspect-ir` | Source-addressed SDK `Contract`, indexed platform snapshots, deterministic example values (`faker`) |
| `suspect-codegen` | Native SDK models, codecs, HTTP packages, docs, sessions and compatibility |
| `suspect-gen` | Markdown documentation preset and custom manifest/template rendering |
| `suspect-artifact` | Shared ownership-aware output, drift checks and changed-file writes |
| `suspect-overlay` | Overlay 1.0/1.1 models, apply/explain engine, and overlay synthesis |
| `suspect-arazzo` | Arazzo 1.0/1.1 models, AsyncAPI reader, runtime expressions, cross-ref validation |
| `suspect-test` | Arazzo plan compiler, observable executor, load generator (profiles, scheduler, metrics, SLO gates), reporters |
| `suspect-validate` | Source-located semantic checks with stable diagnostic codes |
| `suspect-lint` | Spectral-compatible rulesets and builtin rules |
| `suspect-diag` | `Finding`, `Severity`, rule metadata and the text/JSON/SARIF/JUnit renderers |
| `suspect-check` | The check pass: rule registry and aliases, policy, suppression, the per-check producers |
| `suspect-config` | One settings schema (`.suspect.yaml`) and precedence rule for the CLI and LSP |
| `suspect-runtime` | Shared contract runtime: one interpretation of a contract for every surface |
| `suspect-journal` | Structured JSONL journals, traffic records, Suspect Cassette format |
| `suspect-gateway` | HTTP contract gateway: mock, proxy, validate, record, replay |
| `suspect-rules` | TS/JS custom rule runtime (Bun sidecar) |
| `suspect-lsp` | tower-lsp server: diagnostics, goto-def/references, hover, symbols, completion |
| `suspect-cli` | `suspect` binary: authoring, SDK generation, tests, gateway and editor commands |

Two details worth knowing before changing the parse layer:

- **Vendored grammars**: `crates/suspect-syntax/grammars/` with a local patch
  widening the YAML scanner's `int16_t` row tracking to `int32_t` — upstream
  tree-sitter-yaml v0.7.2 corrupts parses beyond 32,767 lines; suspect handles
  100k+-line documents (guarded by `crates/suspect-low/tests/large_yaml.rs`).
- **Cycle taxonomy**: `$ref` loops are classified as legal schema recursion or
  illegal (unresolvable) loops with exact cycle paths — never stack overflow,
  never hangs.

## Checks

`cargo xtask ci` runs every job CI runs, with the same commands; `cargo xtask
ci --list` shows them, `cargo xtask ci clippy test` runs a subset, and a CI
failure names the job to rerun locally. Jobs whose tool is missing fail with
an install hint; `--skip-missing` reports them as skipped instead.

`cargo xtask ci fmt clippy test` is the quick loop. The full run includes
`bench-smoke`, `corpus-validation` (downloads real-world specs),
`platform-smoke`, the editor extensions, `rules-runtime` and `links` (lychee
0.24.2, offline; see `lychee.toml`). `rust-toolchain.toml` pins the Rust
version CI uses.

The real-host VS Code smoke needs a desktop session and stays manual (macOS
app path by default, `SUSPECT_VSCODE_BIN` overrides it):

```sh
cargo build -p suspect-cli && (cd editors/vscode && npm run test:host:smoke)
```

## Generated files

`cargo xtask bless` regenerates every checked-in generated file in one step;
each is compared with its renderer by a test that rewrites it under
`SUSPECT_BLESS=1`:

- `docs/reference/cli.md`, from the clap command tree
  (`cargo test -p suspect-cli --test reference_docs`). Regenerate it after
  changing a command or flag.
- `docs/reference/sdk-features.md`, from the codegen feature registry
  (`cargo test -p suspect-codegen --test feature_manifest`).
- `editors/vscode/schemas/*.schema.json`, from the `suspect-config` setting
  tables (`cargo test -p suspect-config --test json_schema`).
- The finding-output and editor-diagnostics goldens under
  `crates/suspect-cli/tests/fixtures/golden/` (`finding_output`,
  `lsp_diagnostics_golden`).

`editors/vscode/dist` and `node_modules` are build output and are not
committed.

## Native SDK gates

Tests that compile and run generated SDKs need real toolchains (Go, JDK/Maven,
.NET, Swift, Dart, Node, Ruby, PHP, Python). The rule:

- A test in the default suite may skip when a tool is missing. It prints one
  `skipped:` line naming the tool and how to install it.
- A test marked `#[ignore]` is an explicit gate. When you run it
  (`cargo test -p suspect-codegen -- --ignored`), a missing tool or input
  fails it. No gate passes by skipping.
- CI sets `SUSPECT_REQUIRE_TOOLS` for the tools it installs, so a skip there
  is a failure.

Use `suspect_codegen::toolchain::optional` in default-suite tests and
`toolchain::require` in `#[ignore]` gates; `toolchain.rs` declares each tool,
its minimum version and its `SUSPECT_*_BIN` override. Gates that read the
OpenRouter specification need `OPENROUTER_WEB_ROOT=/path/to/openrouter-web`
and get it from `suspect_codegen::test_inputs`.

The corpus suite skips without `corpus/` (`cargo xtask fetch-corpus`), unless
`SUSPECT_REQUIRE_CORPUS=1`, which `cargo xtask ci corpus-validation` sets.

## Releasing

One version covers the binary, the LSP, both editor extensions, the playground
validator and the rules SDK; the tag is `v<version>`. Before 1.0, a release
that removes or renames a command, flag, config key or exit code bumps the
minor version; anything else bumps the patch.

1. **Bump PR.** `cargo xtask bump 0.2.0` sets every version line (crates,
   all three Cargo lockfiles, `editors/vscode`, `editors/zed`, `site/validator`,
   `rules-runtime`) and, with
   [git-cliff](https://git-cliff.org) installed, prepends the `0.2.0` section
   to `CHANGELOG.md` from the conventional commits since the last tag
   (`cliff.toml`). Edit the section into readable release notes, then open
   the PR. `cargo xtask check-versions` (CI job `check-versions`) keeps the
   lines in step. For `0.1.0` there is no bump: set the date on the
   hand-written `CHANGELOG.md` entry instead.
2. **Rehearse and tag.** Run `action-smoke` with `version: source` to
   exercise the installer, offline demo, archive verification and contract
   example without fetching a release. After the PR merges and the rehearsal
   passes, tag the merge commit on `main` and push the
   tag: `git tag v0.2.0 && git push origin v0.2.0`. A tag with a pre-release
   suffix (`v0.2.0-rc.1`) builds everything and creates a pre-release, but
   skips Homebrew and the editor registries.
3. **What `.github/workflows/release.yml` does** (generated by
   [cargo-dist](https://opensource.axo.dev/cargo-dist/) from
   `dist-workspace.toml`):
   - builds `suspect` for the seven targets in `dist-workspace.toml` and
     packs `suspect-cli-<target>.tar.gz` (`.zip` on Windows) with a `.sha256`
     each, the licenses, `README.md`, `CHANGELOG.md` and
     `THIRD-PARTY-NOTICES.md`, plus GitHub attestations;
   - builds the shell and PowerShell installers and the Homebrew formula;
   - runs `package-editors.yml`: checks every version line against the tag,
     builds, tests and packages `suspect-vscode-<version>.vsix`, installs it
     into a headless VS Code and checks every asset name. Before publication
     each target in the dist matrix verifies its archive checksum, executable
     layout, licenses and notices. The runner copies out only the executable,
     checks the exact version, runs `suspect demo` in an empty directory and
     runs `suspect check` on the contract-testing example;
   - creates the GitHub release with the `CHANGELOG.md` section as its body;
   - pushes `suspect.rb` to `LukasParke/homebrew-tap`;
   - runs `publish-editors.yml`: the `.vsix` to the VS Code Marketplace and
     Open VSX, and a PR to `zed-industries/extensions` that moves the
     `suspect` submodule to the tag.

   On pull requests the workflow only runs `dist plan`. Never edit
   `release.yml` by hand: change `dist-workspace.toml` and run `dist
   generate` (the CI job `dist-check` fails when they drift). Upgrading dist
   is `dist init` with the new version, in its own PR.
4. **After the release.** Run the `action-smoke` workflow (Actions tab,
   manual) with the new version to check the GitHub Action's released
   downloads. Only after checking the published installers
   should the site offer them alongside the source install.

To smoke-test a native archive from the repository root, keep its
`.sha256` file beside it. The helper below rejects a bad digest or layout
before the executable runs. Substitute your platform's archive path:

```sh
archive=target/distrib/suspect-cli-aarch64-apple-darwin.tar.gz
work=$(mktemp -d)
bin=$(bash .github/scripts/unpack-release.sh "$archive" "$work/unpacked") &&
  cp "$bin" "$work/suspect" &&
  "$work/suspect" --version &&
  (cd "$work" && ./suspect demo) &&
  "$work/suspect" check examples/contract-testing/petstore.openapi.yaml
```

`THIRD-PARTY-NOTICES.md` is generated; after a dependency change run
`cargo about generate --locked -m crates/suspect-cli/Cargo.toml -o
THIRD-PARTY-NOTICES.md about.hbs` (cargo-about with `--features cli`).

### Manual prerequisites

The workflows cannot create these; set them up once before the first tag.
Every publish step that lacks its secret prints a notice and skips, so a
release without them still produces the GitHub release.

- **Homebrew tap**: create the public repository `LukasParke/homebrew-tap`
  and a fine-grained token with contents write on it, stored as the
  `HOMEBREW_TAP_TOKEN` secret. Without it the `publish-homebrew-formula` job
  fails (it is dist's job and has no skip).
- **GitHub environment** `release` with required reviewers. The editor
  publish jobs run in it; store their secrets there, not as repository
  secrets.
- **VS Code Marketplace**: the publisher `suspect` (or change `publisher` in
  `editors/vscode/package.json` before the first publish if the id is
  taken) and an Azure DevOps token scoped to Marketplace (Manage), stored as
  `VSCE_PAT`.
- **Open VSX**: an account, the `suspect` namespace (`npx ovsx
  create-namespace suspect`) and an access token, stored as `OVSX_PAT`.
- **Zed registry**: the first submission is a manual PR to
  `zed-industries/extensions` adding this repository as a submodule with
  `path = "editors/zed"` (see Zed's publishing guide). Once it is merged,
  create a fork of that repository, set the repository variable
  `ZED_REGISTRY_FORK` to its `owner/name`, and store a token that can push
  to the fork and open PRs as `ZED_EXTENSIONS_TOKEN`.

## Architecture decision records

Architectural decisions live in [`docs/adr/`](docs/adr/README.md) using the
minimal Matt Pocock ADR format (`NNNN-slug.md`: a short title, 1–3 sentences
covering context, decision, and why, plus optional `Considered Options` and
`Consequences` only when they add value).

- Check [`docs/adr/README.md`](docs/adr/README.md) before changing core
  boundaries or behaviors.
- Write an ADR only when a decision is hard to reverse, surprising without
  context, and a real trade-off between alternatives. Run
  `cargo xtask adr <slug>` to create the next numbered file and add it to
  `docs/adr/README.md` (checked by `cargo test -p xtask`).
- When a decision changes, write a new `NNNN+1` ADR noting the old approach
  under `Considered Options`, delete the old ADR, and update
  `docs/adr/README.md` (git preserves the history).

## Conventions

- Exit codes: `0` clean, `1` findings or failed checks, `2` usage or
  environment error, `130` interrupted. Long-running servers (`traffic gateway`,
  `lsp`, `watch`, `gen bridge`, `gen session --watch`) exit `0` on Ctrl-C.
  Commands return `suspect_cli::Exit`; `std::process::exit` is banned by
  `crates/suspect-cli/clippy.toml`, and `exit::abort` is the one immediate
  exit. Ctrl-C goes through `suspect_cli::interrupt`: call
  `interrupt::graceful()` to drain, never `tokio::signal::ctrl_c`.
- Settings belong in `crates/suspect-config` so the CLI and the language
  server read them the same way.

## License

By contributing you agree that your contributions are licensed under either
of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at
your option.
