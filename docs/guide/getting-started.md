# Getting started

`suspect` is a single Rust binary for OpenAPI (3.0, 3.1, 3.2, plus Swagger 2.0),
Arazzo 1.0/1.1, and Overlay 1.0/1.1: validation, linting, overlays, breaking-change
diffs, contract and load testing, a mock/replay gateway, an LSP language server,
documentation generation, and twelve-language native SDK generation.

## 1. Install

Until `v0.1.0` is tagged, build from source with Cargo; once a release is tagged,
use the prebuilt installers or Homebrew:

```console
# From source (requires Rust; pinned version in rust-toolchain.toml)
$ cargo install --locked --git https://github.com/LukasParke/suspect suspect-cli

# Prebuilt binaries (macOS / Linux)
$ curl --proto '=https' --tlsv1.2 -LsSf https://github.com/LukasParke/suspect/releases/latest/download/suspect-cli-installer.sh | sh

# Homebrew
$ brew install LukasParke/tap/suspect

# Windows (PowerShell)
$ powershell -ExecutionPolicy Bypass -c "irm https://github.com/LukasParke/suspect/releases/latest/download/suspect-cli-installer.ps1 | iex"

$ suspect --version
```

In GitHub Actions, use `LukasParke/suspect/.github/actions/suspect` (see the
[GitHub Action reference](../reference/github-action.md)).

## 2. Check a specification

`suspect check` runs every check the editor runs — syntax, `$ref` resolution,
semantic validation, Spectral-compatible linting, Markdown checks, vendor
extensions, and (when configured) custom TypeScript rules and SDK readiness:

```console
$ suspect check examples/contract-testing/petstore.openapi.yaml
$ suspect validate examples/contract-testing/petstore.openapi.yaml   # structure and semantics
$ suspect lint examples/contract-testing/petstore.openapi.yaml       # lint, markdown, and TS rules
```

Exit codes are uniform across the toolchain: `0` clean, `1` findings or failed
checks, `2` usage or environment error, `130` interrupted.

## 3. Configure `.suspect.yaml`

Every CLI command, `suspect ci`, and `suspect lsp` reads one settings file,
`.suspect.yaml` (see the [configuration reference](../reference/config.md)):

```yaml
# .suspect.yaml
lint:
  min_severity: warning
  rules:
    oas-operation-missing-operationId: error
validate:
  strict_format: true
test:
  base_url: http://127.0.0.1:8080
  conformance: strict
gateway:
  port: 8080
```

Inspect every effective setting and the layer that supplied it
(`default < .suspect.yaml < env < editor = flag`):

```console
$ suspect config --explain --set-only
```

## 4. Open it in your editor

`suspect lsp` serves diagnostics, cross-file `$ref` navigation, hover,
completion, rename, quick fixes, formatting, semantic highlighting, and inlay
hints over stdio.

- **VS Code**: install the extension from `editors/vscode/` (or bundle it with
  `npm run package`).
- **Zed**: install the extension from `editors/zed/`.
- **Neovim, Helix, Emacs**: point your LSP client at `suspect lsp`.

See the [editors guide](editors.md) and the
[LSP feature matrix](../reference/lsp-features.md).

## 5. Run contract tests against a mock gateway

Start an enforcing mock server straight from the OpenAPI description and run an
Arazzo workflow suite against it:

```console
$ suspect traffic gateway examples/contract-testing/petstore.openapi.yaml \
    -p 8080 --mode mock --enforce &
$ suspect test run examples/contract-testing/flows.arazzo.yaml \
    --base-url http://127.0.0.1:8080 --coverage
```

You do not even need a handwritten suite to start:

```console
$ suspect gen arazzo examples/contract-testing/petstore.openapi.yaml -o flows.arazzo.yaml
$ suspect test stateful examples/contract-testing/petstore.openapi.yaml --base-url http://127.0.0.1:8080
$ suspect test fuzz examples/contract-testing/petstore.openapi.yaml --base-url http://127.0.0.1:8080 --runs 25
```

See the [contract testing guide](contract-testing.md) and
[gateway guide](gateway.md).

## 6. Generate an SDK or API docs

Generate a native SDK package for any of the twelve supported languages
(`suspect gen profiles` lists them) or render HTML/Markdown/SvelteKit API
reference docs:

```console
$ suspect gen sdk examples/contract-testing/petstore.openapi.yaml \
    --profile typescript-http \
    --package-name @example/petstore \
    --package-version 0.1.0 \
    -o generated/ts-sdk

$ suspect gen docs examples/contract-testing/petstore.openapi.yaml \
    --style html -o generated/api.html
```

Add `--check` to verify generated outputs in CI without rewriting files. See the
[SDK generation guide](sdk-generation.md) and
[documentation generation guide](docs-generation.md).

## 7. Wire a full project for CI

Create a `suspect.project.json` manifest to run overlays, publication profiles,
checks, contract packages, docs, SDKs, and contract tests as one pipeline:

```console
$ suspect project init
$ suspect project check
$ suspect project build
$ suspect ci --baseline origin/main
```

See the [projects and CI guide](projects-and-ci.md).

## Next steps

| Task | Guide |
|---|---|
| Configure rules, baselines, and suppressions | [Checking and linting](linting.md) |
| Write custom Spectral rulesets or Bun TypeScript rules | [Custom rules](custom-rules.md) |
| Format, bundle, upgrade Swagger 2.0, inspect stats, pin remotes | [Authoring and transforms](authoring-and-transforms.md) |
| Transform specs with Overlay 1.0/1.1 and JSONPath | [Overlays](overlays.md) |
| Catch breaking changes, traffic impact, route drift, and root causes | [Diff, breaking changes, and evolution](diff-and-evolution.md) |
| Run Arazzo contract tests, fuzzing, and offline cassette replay | [Contract testing](contract-testing.md) |
| Run phased load tests with SLO gates | [Load testing](load-testing.md) |
| Generate SDKs, Terraform providers, Go CLIs, or MCP servers | [SDK generation](sdk-generation.md), [Application targets](application-targets.md) |
| Automate multi-registry SDK releases | [Releasing SDKs](releasing-sdks.md) |
| Understand the 25-crate Rust architecture | [System architecture](../design/architecture.md) |
