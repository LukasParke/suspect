# Projects, workspaces, and CI gates

A `suspect.project.json` manifest wires overlays, publication profiles,
validation, contract packages, documentation, SDK generation, and contract
tests into one repeatable pipeline. `suspect ci` discovers every project under
a workspace root and gates all of them in a single run.

Every flag is in the [command reference](../reference/cli.md#suspect-project)
and every manifest field is in the
[configuration reference](../reference/config.md#suspectprojectjson).

## Configuration vs project manifest

Suspect separates **how tools behave** from **what a project builds**
([ADR 0003](../adr/0003-one-configuration-schema.md)):

- **`.suspect.yaml`** holds lint, validation, formatting, test, gateway, diff,
  rules, and editor settings shared across CLI commands, `suspect ci`, and
  `suspect lsp`.
- **`suspect.project.json`** declares the entry spec, overlay pipeline,
  publication views, contract package, docs, SDK targets, release targets, and
  Arazzo suites.

If an older `suspect.project.json` still contains `lint`, `validate`, or
`editor` sections, `suspect` warns and ignores them (`suspect project check`
fails on them). Move them into `.suspect.yaml` automatically with:

```console
$ suspect config migrate suspect.project.json
```

Both files are validated against checked-in JSON Schemas
([`suspect.schema.json`](../../editors/vscode/schemas/suspect.schema.json) and
[`suspect.project.schema.json`](../../editors/vscode/schemas/suspect.project.schema.json)).

## Creating and checking a project

```console
$ suspect project init                 # creates suspect.project.json and .suspect.yaml
$ suspect project check                # validates manifest, inputs, config, and release section
$ suspect project build                # runs the full build pipeline
$ suspect project build --skip-tests   # build everything without running live contract tests
```

### Annotated `suspect.project.json`

```json
{
  "version": 1,
  "name": "petstore",
  "entry": "openapi.yaml",
  "config": ".suspect.yaml",
  "overlays": ["overlays/normalize.yaml"],
  "publish": {
    "output": "build/spec.yaml",
    "profiles": {
      "public": ["overlays/strip-internal.yaml"]
    }
  },
  "contract": { "output": "build/contract" },
  "docs": { "style": "markdown", "output": "build/docs" },
  "codegen": [
    {
      "name": "typescript",
      "profile": "typescript-http",
      "package_name": "@example/petstore",
      "package_version": "0.1.0",
      "out": "sdk/ts",
      "operation_id": [],
      "check": false
    }
  ],
  "tests": {
    "arazzo": ["tests/flows.arazzo.yaml"],
    "base_url": "http://127.0.0.1:8080",
    "inputs": { "petName": "Rex" }
  }
}
```

### Build pipeline order (`suspect project build`)

Stages execute in fixed order:

1. **overlays** — apply `overlays[]` in order to `entry`.
2. **publish** — write the post-overlay spec to `publish.output` (default
   `build/spec.yaml`).
3. **profiles** — apply each `publish.profiles.<name>` overlay list on top of
   the published spec.
4. **validate** — validate the published spec and each profile under the
   resolved `.suspect.yaml` policy.
5. **contract** — emit the machine-readable contract package to
   `contract.output` (when declared).
6. **docs** — render reference documentation (`html`, `markdown`, or
   `sveltekit`) into `docs.output`.
7. **codegen** — generate (or `--check` drift on) every declared `codegen[]`
   target from the published spec.
8. **tests** — run every declared `tests.arazzo` suite against `tests.base_url`
   or offline `tests.cassette` (skipped with `--skip-tests`).

When publication moves a spec to another directory, Suspect adjusts relative
`$ref` paths in the published spec and its profiles to keep pointing at the same
source files. Local fragments and literal example data stay unchanged. To
distribute a self-contained copy, emit a contract package instead.

## Workspace CI gate: `suspect ci`

`suspect ci` walks a root directory (up to depth 8, skipping `node_modules`,
`target`, `.git`, `vendor`, `dist`, `build`, and `.next`) to discover every
`suspect.project.json` and runs every configured stage across every project:

```console
# Gate every project under the current directory
$ suspect ci

# Build first, then gate against origin/main
$ suspect ci --build --baseline origin/main --skip-tests

# Run selected stages only
$ suspect ci --stage check --stage breaking --baseline v1.0.0

# Machine-readable scorecard (format: suspect.ci.v1)
$ suspect ci --format json
```

One failing service never hides the status of other services in a monorepo.
`--build` reports a separate build result. If it fails, Suspect skips the
remaining stages for that project rather than checking stale artifacts. The
build leaves live suites to the test stage, so a suite runs once, and only
when selected. Available stage names for `--stage`:

- `check` — full `suspect check` pass (respecting `check.baseline`)
- `validate` / `lint` — filtered check stages matching `suspect validate` / `suspect lint`
- `contract` — verifies `contract.output` matches the source closure
- `breaking` — compares against `--baseline`, `diff.baseline`, or `SUSPECT_GIT_BASE`;
  warnings block the gate, just as they do for `suspect diff breaking`
- `codegen` — checks generated SDK targets for drift and ownership conflicts
- `test` — runs declared Arazzo suites (skipped with `--skip-tests`)

Without `--stage`, checks with no configured target (for example, no baseline
for `breaking`) are skipped. Naming a stage explicitly requires it in every
project: `suspect ci --stage breaking` with no baseline blocks the gate.
Repeated stages run once in pipeline order. An unknown name or a conflicting
`--stage test --skip-tests` is rejected before any build runs.

In the JSON scorecard, each stage's `status` is `passed`, `failed`, `skipped`
or `unknown`. Only a successful check sets `passed: true`. A skipped optional
stage is neutral. An unknown result (such as an unavailable Git baseline or
missing required input) blocks the gate. A project cannot pass with no checks.

Exit codes: `0` every project passed, `1` a stage failed or its result is
unknown, `2` no project found or invalid stage selection.

## Contract packages: `suspect gen contract`

A contract package is a self-contained, hash-pinned distribution of an OpenAPI
description:

```console
$ suspect gen contract api.yaml -o build/contract
$ suspect gen contract api.yaml --overlay public.overlay.yaml --to json -o build/contract
$ suspect gen contract api.yaml -o build/contract --check   # exit 1 on drift
```

Files emitted into `--output`:

- `openapi.yaml` (or `openapi.json` with `--to json`) — self-contained spec
  with the full `$ref` closure inlined (cycles marked with `x-suspect-cyclic`).
- `manifest.json` (`format: "suspect.contract.v1"`) — SHA-256 `revision` over
  the source closure, document list, operation/schema/`$ref`/cycle counts,
  applied overlays, and any unresolved refs.
- `contract.lock.json` — per-file digests keyed by relative path for fast
  `--check` drift verification.

## Server stubs, live bridge, and admission pre-flight

### Server stubs (`suspect gen stubs`)

Scaffolds typed route registrations and request/response structures from an
OpenAPI description:

```console
$ suspect gen stubs api.yaml --backend rust-axum  -o server/src/generated   # emits routes.rs
$ suspect gen stubs api.yaml --backend ts-express -o server/src/generated   # emits server.ts
```

### Live contract bridge (`suspect gen bridge`)

Watches an OpenAPI document on a polling interval (`--interval-ms`, default
`250`) and emits regeneration plans (mocks, docs, validators, SDK targets),
evolution proposals, and traffic reconciliation conflicts as human-readable
lines or NDJSON:

```console
$ suspect gen bridge api.yaml --format ndjson
```

Ctrl-C exits cleanly with status `0`.

### SDK admission pre-flight (`suspect gen admission`)

Runs the shared SDK admission layer — HTTP admission, incoming webhook/callback
admission, contract limitations, and cross-convention naming checks — without
writing any files:

```console
$ suspect gen admission api.yaml --format sarif
```

Findings classify into `Refusal` (error, exit `1`), `Contract` (warning), and
`Advice` (info).

## GitHub Actions

Use the bundled composite action `LukasParke/suspect/.github/actions/suspect`
for checksum-verified CLI installs and `check`, `test`, or `gen` steps, or
install only (`command: ''`) to call `suspect ci`, `suspect diff breaking`, or
any other command in subsequent shell steps:

```yaml
jobs:
  api-gate:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
        with: { fetch-depth: 0 }
      - uses: LukasParke/suspect/.github/actions/suspect@v0.1.0
      - run: suspect ci --baseline origin/main --skip-tests
```

See the [GitHub Action reference](../reference/github-action.md) for every
input, output, and SARIF/JUnit upload pattern.
