# GitHub Action reference

The composite action `LukasParke/suspect/.github/actions/suspect` installs a
SHA-256-verified `suspect` binary (or builds from source when `version: source`
is set), puts `suspect` on `PATH`, and optionally runs `check`, `test`, or
`gen`.

Source: [`.github/actions/suspect/action.yml`](../../.github/actions/suspect/action.yml).

## Supported runners

| Runner OS / Arch | Downloaded release archive |
|---|---|
| `Linux` / `X64` | `suspect-cli-x86_64-unknown-linux-musl.tar.gz` |
| `Linux` / `ARM64` | `suspect-cli-aarch64-unknown-linux-musl.tar.gz` |
| `macOS` / `ARM64` | `suspect-cli-aarch64-apple-darwin.tar.gz` |
| `macOS` / `X64` | `suspect-cli-x86_64-apple-darwin.tar.gz` |
| `Windows` / `X64` | `suspect-cli-x86_64-pc-windows-msvc.zip` |

Every download verifies the `.sha256` checksum published alongside the release
before extracting.

## Inputs

| Input | Default | Applies to | Description |
|---|---|---|---|
| `version` | `''` (inferred from `@vX.Y.Z` tag) | all | Release tag (`0.2.0`, `v0.2.0`, `latest`), or `source` to build with Cargo from the action's checkout revision (required when referencing a branch, commit SHA, or local path). |
| `command` | `''` | all | `check`, `test` (`suspect test run`), `gen` (`suspect gen template`), or empty to install `suspect` onto `PATH` only. |
| `paths` | `''` | `check` | Space- or newline-separated documents to check. Passes `--format json`. |
| `fail-on-findings` | `'true'` | `check` | When `false`, exit code `1` (findings) does not fail the step; exit `2` (usage/config error) still fails. |
| `arazzo` | `''` | `test` | Space- or newline-separated Arazzo files or directories (directories run every `*.arazzo.{yaml,yml,json}`). |
| `base-url` | `'http://127.0.0.1:8080'` | `test` | Base URL prepended to operation paths. |
| `cassette` | `''` | `test` | Recorded Suspect Cassette (`.scj`) for offline replay instead of live HTTP. |
| `report` | `'text'` | `test` | Event stream format: `text` or `ndjson`. |
| `filter` | `''` | `test` | Run only workflows whose ID contains this substring. |
| `conformance` | `''` | `test` | Response contract conformance: `strict`, `schema`, or `off` (empty defers to `.suspect.yaml`, else `strict`). |
| `junit` | `''` | `test` | Path to write JUnit XML test report. |
| `report-file` | `''` | `test` | Path to write JSON run report. |
| `preset` | `''` | `gen` | Shipped template preset (`docs-md`; conflicts with `manifest`). |
| `manifest` | `''` | `gen` | Custom template manifest (`gen.toml`, `gen.yaml`, or `gen.json`). |
| `out-dir` | `'gen-out'` | `gen` | Output root directory for template generation. |
| `diff` | `'true'` | `gen` | When `true`, passes `--check --diff` (exits `1` on drift without writing). |
| `extra-args` | `''` | all | Additional raw CLI arguments appended to the subcommand (for `gen`, pass the OpenAPI spec path here). |

## Outputs

| Output | Description |
|---|---|
| `version` | Installed `suspect` version string (without leading `v`) |
| `path` | Absolute path to the installed `suspect` executable |
| `exit-code` | Exit code of the chosen subcommand (empty in install-only mode) |

## Workflow examples

### Validate, lint, and upload SARIF to GitHub Code Scanning

```yaml
jobs:
  api-lint:
    runs-on: ubuntu-latest
    permissions:
      security-events: write
    steps:
      - uses: actions/checkout@v4
      - uses: LukasParke/suspect/.github/actions/suspect@v0.1.0
      - name: Check API specs
        run: suspect check specs/openapi.yaml --format sarif > suspect.sarif
      - uses: github/codeql-action/upload-sarif@v3
        if: always()
        with:
          sarif_file: suspect.sarif
```

### Run Arazzo contract tests with JUnit report

```yaml
jobs:
  contract-tests:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: docker compose up -d --wait api
      - uses: LukasParke/suspect/.github/actions/suspect@v0.1.0
        with:
          command: test
          arazzo: tests/contract
          base-url: http://127.0.0.1:8080
          conformance: strict
          junit: out/contract.xml
          extra-args: --coverage --min-coverage 80
      - uses: actions/upload-artifact@v4
        if: always()
        with:
          name: contract-junit
          path: out/contract.xml
```

### Offline contract testing against a committed cassette

```yaml
- uses: LukasParke/suspect/.github/actions/suspect@v0.1.0
  with:
    command: test
    arazzo: tests/flows.arazzo.yaml
    cassette: tests/fixtures/recorded.scj
```

### Custom template drift check

```yaml
- uses: LukasParke/suspect/.github/actions/suspect@v0.1.0
  with:
    command: gen
    manifest: templates/gen.yaml
    out-dir: generated
    diff: 'true'
    extra-args: specs/openapi.yaml
```

### Install-only mode for `suspect ci` or breaking-change gates

Omit `command` to install `suspect` on `PATH` and run arbitrary commands in
later steps:

```yaml
- uses: actions/checkout@v4
  with:
    fetch-depth: 0
- uses: LukasParke/suspect/.github/actions/suspect@main
  with:
    version: source   # builds from the referenced commit when no release tag exists
- run: suspect ci --baseline origin/main --skip-tests
```
