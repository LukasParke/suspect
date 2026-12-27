# suspect

High-performance Rust toolkit for OpenAPI (3.0, 3.1, 3.2, plus Swagger 2.0),
Arazzo 1.0/1.1, and Overlay 1.0/1.1: lossless tree-sitter parsing, native `$ref`
resolution with cycle classification, JSON Schema 2020-12 validation,
Spectral-compatible linting, contract and load testing, a mock/replay gateway,
an LSP server, and multi-language SDK generation.

Built to parse once and reuse everywhere — zero-copy scalars, arena-indexed
nodes, and lazy memoized `$ref` resolution. See [BENCHMARKS.md](BENCHMARKS.md)
for measured performance and profiles.

## Try it

Run `suspect demo` after installing. It runs an offline Petstore workflow,
removes a required field from a successful reply, and shows the test failing
and passing again. No checkout, credentials or running service needed.

```console
$ suspect init --from api.yaml                   # preview a starter project
$ suspect init --from api.yaml --yes --mock      # write new files and run an enforcing mock
$ suspect fix api.yaml                           # preview edits; --write to apply
$ suspect review before/api.yaml api.yaml        # compare two complete revisions offline
$ suspect review --base origin/main --consumers .  # from a Suspect project
```

When a request field becomes required, `review` can show an old request
that the new API rejects. When a response enum grows, it can show a new
reply an old client cannot decode. Save verified examples as regression
tests, or add recorded traffic, SDK sessions and local consumer code to
the [review](docs/guide/diff-and-evolution.md#review-an-api-change).

## Multi-language SDK generation

One shared OpenAPI contract pipeline generates native SDK packages for twelve
languages — **TypeScript/JavaScript, Python, Go, Rust, Swift, Java, Kotlin, C#,
Ruby, PHP, Dart, and C++** — including native models, checked codecs, HTTP
clients, pagination, OAuth token lifecycles, opt-in environment credentials,
attribution headers, and API documentation.
Start with the [SDK generation guide](docs/guide/sdk-generation.md) or compare
backends in [SDK capabilities](docs/reference/sdk-capabilities.md).

## Install

Until `v0.1.0` is published, install from source with Rust:

```console
cargo install --locked --git https://github.com/LukasParke/suspect suspect-cli
suspect --version
suspect demo
```

For an unpublished local checkout, use `cargo install --locked --path crates/suspect-cli`.

<details>
<summary>Prebuilt installers (available after the first release)</summary>

Prebuilt binaries for macOS, Linux (glibc and static musl), and Windows (tier 2)
are attached to every [release](https://github.com/LukasParke/suspect/releases):

```console
# macOS and Linux
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/LukasParke/suspect/releases/latest/download/suspect-cli-installer.sh | sh
# Homebrew
brew install LukasParke/tap/suspect
# Windows
powershell -ExecutionPolicy Bypass -c "irm https://github.com/LukasParke/suspect/releases/latest/download/suspect-cli-installer.ps1 | iex"
suspect --version
```

The installers place `suspect` in `~/.cargo/bin`, matching `cargo install`.
Every archive (`suspect-cli-<target>.tar.gz`, `.zip` on Windows) ships with a
`.sha256` checksum and build provenance verifiable via
`gh attestation verify <file> --repo LukasParke/suspect`.

</details>

In GitHub Actions, `LukasParke/suspect/.github/actions/suspect@v<version>`
downloads the release binary and runs `check`, `test`, or `gen`
([`action.yml`](.github/actions/suspect/action.yml)). With `version: source` on
a branch or commit ref, it builds the CLI from that revision instead.

## Tour

Check a spec. `check` runs every check the editor runs and exits `1` on errors;
`validate` and `lint` are filtered views of it:

```console
$ suspect check api.yaml
api.yaml:8:7 [WARNING] oas-operation-missing-operationId: get operation is missing an operationId
how to fix: Add an `operationId` so generated SDK methods carry a stable name.
$ suspect check api.yaml --format sarif --baseline .suspect-baseline.json
```

All commands, CI, and editors share one settings file, `.suspect.yaml`. Run
`suspect config --explain` to inspect every effective value and its origin.
Findings can be suppressed inline or tracked in a baseline
([linting guide](docs/guide/linting.md)).

Open the same spec in an editor. `suspect lsp` serves diagnostics, cross-file
`$ref` navigation, hover, completion, rename, quick fixes, formatting, semantic
highlighting, and inlay hints to VS Code, Zed, Neovim, Helix, and Emacs
([editors guide](docs/guide/editors.md)):

![Diagnostics in VS Code](docs/images/lsp-diagnostics.png)

Generate an SDK, API docs, or custom templates:

```console
$ suspect gen sdk examples/contract-testing/petstore.openapi.yaml \
    --profile typescript-http --package-name @example/petstore \
    --package-version 0.1.0 -o generated
$ suspect gen docs api.yaml --style markdown -o docs/api
```

Run `suspect gen profiles` to list all twelve backends. Add `--check` to turn
`gen sdk`, `gen template`, and other file generators into a read-only drift
check ([SDK generation](docs/guide/sdk-generation.md),
[docs generation](docs/guide/docs-generation.md)).

Run Arazzo workflows as contract tests or load tests, live or offline against
recorded traffic. Every reply is checked against its operation's declared
contract (status, content type, required headers, and JSON body schema) in
addition to the workflow's own success criteria:

```console
$ suspect test run flows.arazzo.yaml --base-url http://localhost:8080 --input petName=Rex
$ suspect test run tests/ --junit out/contract.xml          # every suite under tests/, one gate
$ suspect test load profile.load.yaml
$ suspect traffic gateway api.yaml -p 9000 --mode record --upstream http://staging:80 --cassette rec.scj
$ suspect test run flows.arazzo.yaml --cassette rec.scj     # offline, from the recording
$ suspect traffic gateway api.yaml -p 8080 --mode mock --enforce   # contract-enforcing mock server
```

See [contract testing](docs/guide/contract-testing.md) with
[`examples/contract-testing/`](examples/contract-testing/),
[load testing](docs/guide/load-testing.md) with
[`examples/load/`](examples/load/), and the [gateway guide](docs/guide/gateway.md).

## Command map

```text
suspect demo          try a complete offline example
suspect init          preview or create a starter project from an existing API
suspect check         every check the editor runs; exit 1 on errors
suspect fix           preview verified edits; --write to apply
suspect review        compare revisions, prove breaks and trace local consumers
suspect validate      check, structure and semantics only
suspect lint          check, lint, markdown, and TypeScript rules only
suspect fmt | bundle | upgrade | stats
suspect overlay       apply | explain | diff
suspect diff          structural | breaking | impact | sdk | routes
suspect gen           docs | arazzo | sdk | stubs | contract | terraform | cli | mcp
                      template | session | bridge | profiles | admission
suspect test          run | gaps | mutate | stateful | fuzz | load | replay
suspect traffic       gateway | drift | har
suspect release       plan | publish | workflow
suspect project       init | check | build
suspect ci            every project under a root, as one gate
suspect why           trace a validation failure to its origin
suspect rules         check | new | bench   (TypeScript rules on Bun)
suspect config        [--explain] | migrate
suspect auth          check
suspect acquire | watch | lsp
suspect dev           bench | evidence
```

Every command and flag is documented in the generated
[command reference](docs/reference/cli.md). Exit codes are uniform across
commands: `0` clean, `1` findings or failed checks, `2` usage or environment
error, `130` interrupted.

## Documentation

- [Documentation index](docs/README.md): guides, references, per-language SDK
  notes, architecture specs, and ADRs (also published via [`site/`](site/README.md)
  for `suspect.dev`).
- Core guides: [getting started](docs/guide/getting-started.md),
  [linting](docs/guide/linting.md), [custom rules](docs/guide/custom-rules.md),
  [authoring & transforms](docs/guide/authoring-and-transforms.md),
  [overlays](docs/guide/overlays.md),
  [diff & evolution](docs/guide/diff-and-evolution.md),
  [projects & CI](docs/guide/projects-and-ci.md),
  [editors](docs/guide/editors.md),
  [contract testing](docs/guide/contract-testing.md),
  [gateway](docs/guide/gateway.md), [spec audit](docs/guide/spec-audit.md), [load testing](docs/guide/load-testing.md),
  [docs generation](docs/guide/docs-generation.md),
  [SDK generation](docs/guide/sdk-generation.md),
  [releasing SDKs](docs/guide/releasing-sdks.md).
- Reference: [CLI](docs/reference/cli.md), [diagnostic codes](docs/reference/diagnostics.md),
  [configuration](docs/reference/config.md), [environment variables](docs/reference/environment.md),
  [Arazzo & expressions](docs/reference/arazzo-and-expressions.md),
  [exit codes & formats](docs/reference/formats.md),
  [GitHub Action](docs/reference/github-action.md),
  [LSP features](docs/reference/lsp-features.md), [SDK features](docs/reference/sdk-features.md),
  [developer tools](docs/reference/developer-tools.md).
- Architecture: [system architecture](docs/design/architecture.md) and
  [architecture decision records](docs/adr/README.md).
- [CONTRIBUTING.md](CONTRIBUTING.md): development setup, crate map, and
  `cargo xtask ci`.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT](LICENSE-MIT), at your option.
