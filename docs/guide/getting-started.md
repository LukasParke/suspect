# Getting started

`suspect` is a single Rust binary for OpenAPI (3.0, 3.1, 3.2, plus Swagger 2.0),
Arazzo 1.0/1.1, and Overlay 1.0/1.1: validation, linting, overlays, breaking-change
diffs, contract and load testing, a mock/replay gateway, an LSP language server,
documentation generation, and twelve-language native SDK generation.

## 1. Install

Build from source with Cargo (the Rust version is pinned in
`rust-toolchain.toml`):

```console
$ cargo install --locked --git https://github.com/LukasParke/suspect suspect-cli
$ suspect --version
```

Prebuilt installers and Homebrew require a published
[release](https://github.com/LukasParke/suspect/releases).
In GitHub Actions, use `LukasParke/suspect/.github/actions/suspect@main`
with `version: source` until a release is tagged (see the
[GitHub Action reference](../reference/github-action.md)).

## Try a real test without a server

```console
$ suspect demo
```

The bundled Petstore workflow lists pets and opens the first one. The second
run deliberately removes the pet's required `name` from a successful HTTP 200
reply. Watch the contract check catch it, then pass after the repair. All
three runs happen in memory without a checkout, credentials or network.

To use the files in the examples below, preview and then save them:

```console
$ suspect demo -o examples/contract-testing
$ suspect demo -o examples/contract-testing --yes
```

## Set up an existing API

Start with your own OpenAPI 3.x file, or use
`examples/contract-testing/petstore.openapi.yaml` in place of `api.yaml`.

```console
$ suspect init --from api.yaml --mock
$ suspect init --from api.yaml --mock --yes
```

The first command checks the spec, compiles starter workflows and previews
the files. It does not run custom TypeScript rules, write files or start a
server. Error findings stop setup. Use `suspect check api.yaml` for all
configured checks and `suspect fix api.yaml` to preview safe edits before
applying them with `--write`.

With `--yes`, Suspect creates these files beside your spec:

- `.suspect.yaml` unless an existing settings file already applies
- `suspect.project.json` and `suspect.published.yaml`, a published copy kept
  beside the source so relative references still work
- `tests/suspect.arazzo.yaml`, an editable contract test suite
- `suspect-api.html`, a standalone API reference with expandable operation details

Both `demo` and `init` keep identical files and refuse to overwrite different
content. Edit the original spec, not the published copy. To regenerate the
copy and docs after edits, run `suspect project build --skip-tests`.

Use `--mock` to serve an enforcing mock until Ctrl-C. In another terminal,
from the spec's directory, run:

```console
$ suspect project check
$ suspect test run tests/suspect.arazzo.yaml --base-url http://127.0.0.1:8080 --coverage
```

If you set `--port` or `gateway.port`, use the URL printed by `init`. Review
generated workflows before targeting a live service: they can create, update
and delete resources. Add `--github-actions` to the preview and write commands
to include `.github/workflows/suspect.yml` in the nearest Git root, or beside
the spec when outside Git. It builds Suspect from source and runs the workspace
check without live tests.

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

Use the manifest from `suspect init`, or run `suspect project init` to write
a blank starter that expects an existing `openapi.yaml`. From the manifest's
directory, run the pipeline without live tests:

```console
$ suspect project check
$ suspect project build --skip-tests
$ suspect ci --build --skip-tests --baseline origin/main
```

The last command compares against an existing Git ref containing the API.
Omit `--baseline origin/main` if you don't have one yet.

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
