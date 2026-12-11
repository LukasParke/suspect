# Authoring and document transforms

Beyond checking and testing, `suspect` ships commands for day-to-day authoring:
canonical formatting, cycle-safe bundling, Swagger 2.0 upgrades, structural
stats and `$ref` censuses, hash-pinned remote acquisition, vendor extension
schemas, and file-watching loops. Every flag is in the
[command reference](../reference/cli.md).

## Canonical formatting: `suspect fmt`

`suspect fmt` parses a JSON or YAML document through the lossless tree-sitter
CST and re-emits it in canonical form:

```console
$ suspect fmt api.yaml -o api.yaml           # canonical YAML in place
$ suspect fmt api.yaml --to json -o api.json # convert YAML to pretty JSON
$ suspect fmt api.json --to yaml             # print YAML to stdout
```

Output format defaults to the `--output` extension, else the input extension
(`.yaml`/`.yml` → YAML, `.json` → JSON). `--to json|yaml` overrides the
extension.

In `.suspect.yaml`:

```yaml
format:
  sort_keys: true    # reorder object keys into canonical OpenAPI order
```

The language server (`suspect lsp`) uses the same formatter and respects
`format.sort_keys` and any custom `extensions` ordering anchors.

## Bundling `$ref` closures: `suspect bundle`

`suspect bundle` loads an entry document and its entire reachable `$ref`
closure and emits a single document:

```console
$ suspect bundle specs/entry.yaml --strategy keep   -o dist/entry.yaml
$ suspect bundle specs/entry.yaml --strategy inline -o dist/bundled.yaml
$ suspect bundle specs/entry.yaml --strategy inline --to json -o dist/bundled.json
```

| Strategy | Behavior |
|---|---|
| `keep` (default) | Loads every reachable document, verifies every `$ref` edge resolves, and emits the entry document unchanged (passthrough validation). |
| `inline` | Materializes the entry document and replaces every `$ref` mapping with a deep copy of its resolved target. |

Inlining is **cycle-safe**: when expanding a `$ref` would recurse — either the
target is already on the active expansion stack or it participates in a cycle in
the reference graph — `suspect bundle` stops expanding that edge and preserves:

```json
{
  "$ref": "#/components/schemas/Node",
  "x-suspect-cyclic": true
}
```

Exit status is `0` when the closure is clean, `1` on any unresolved `$ref` or
load error, and `2` on usage/IO errors. For a full machine-readable contract
package with SHA-256 digests and lockfiles, use
[`suspect gen contract`](projects-and-ci.md#contract-packages-suspect-gen-contract).

## Upgrading Swagger 2.0 to OpenAPI 3.1: `suspect upgrade`

`suspect upgrade` converts a Swagger 2.0 document (`swagger: "2.0"`) to OpenAPI
3.1 and, when writing to a file (`-o`), runs the OpenAPI 3.1 validation battery
on the upgraded document automatically:

```console
$ suspect upgrade legacy-swagger.json -o api.openapi.yaml
upgraded → api.openapi.yaml
validation: 2 findings (0 errors) — run `suspect validate api.openapi.yaml` for details
```

What `suspect upgrade` converts:

- `host`, `basePath`, and `schemes` → `servers`
- `consumes` / `produces`, `body` / `formData` parameters → `requestBody` and
  media-typed `responses.*.content`
- `definitions`, `parameters`, `responses`, and `securityDefinitions` →
  `components` (with `$ref` paths rewritten from `#/definitions/...` to
  `#/components/schemas/...`)
- `x-nullable` / Swagger 2.0 type conventions → OpenAPI 3.1 JSON Schema 2020-12

Exit status:

- Without `-o` (stdout mode): prints the upgraded OpenAPI 3.1 document and
  exits `0` without running post-upgrade validation.
- With `-o <FILE>`: writes the upgraded file, runs `suspect validate` on it,
  and exits `0` when zero error-severity findings remain or `1` when errors
  remain to fix by hand (the upgraded file is still written).
- Exits `2` when the input is not a Swagger 2.0 document or cannot be read.

## Structural statistics and `$ref` census: `suspect stats`

`suspect stats` prints family-aware counts, parse timings, and a `$ref` cycle
census without running full lint rules:

```console
$ suspect stats api.yaml
$ suspect stats api.yaml --format json
```

Recognized document families (`family` field): `Oas2`, `Oas30`, `Oas31`,
`Oas32`, `Arazzo10`, `Overlay10`, `Load10`, and `Unknown`.

Fields reported (in text and `--format json`):

- **Document**: `path`, `family`, `size_bytes`, `parse_ms`, `syntax_errors`
- **OpenAPI counts**: `paths`, `operations`, `schemas`, `parameters`,
  `responses`, `security_schemes`, `tags`, `webhooks`
- **Arazzo / Overlay counts**: `workflows`, `actions`
- **`$ref` census**: `ref_edges`, `legal_cycles` (schema recursion, which is
  valid), `illegal_cycles` (unresolvable expansion loops), `workspace_docs`,
  `workspace_edges`

## Hash-pinned remote acquisition: `suspect acquire`

Ordinary workspace loading and SDK compilation are strictly offline: remote
`http://` or `https://` `$ref`s fail closed rather than reaching onto the
network at compile time
([ADR 0013](../adr/0013-remote-references-are-pinned.md)).

When a contract genuinely depends on remote documents, declare every retrieval
URI and expected SHA-256 digest in an immutable version-1 pin manifest and
populate a content-addressed cache explicitly with `suspect acquire`:

```console
# Populate .suspect-cache from declared pins
$ suspect acquire api.pins.json --cache-dir .suspect-cache --format json

# Verify cache integrity offline (no network, no source-file reads)
$ suspect acquire api.pins.json --cache-dir .suspect-cache --offline

# Generate an SDK strictly from the verified offline cache
$ suspect gen sdk --pins api.pins.json --cache-dir .suspect-cache \
    --profile typescript-http --package-name @example/sdk \
    --package-version 0.1.0 -o generated
```

Key flags:

- `--refresh`: refetch every declared pin and fail if bytes or redirect
  provenance drifted.
- `--stale-before YYYY-MM-DDTHH:MM:SSZ`: refetch only pins older than the UTC
  timestamp.
- `--max-bytes` (default 64 MiB) and `--max-total-bytes` (default 256 MiB):
  enforced byte ceilings.
- `--timeout-seconds` (default `30`): end-to-end acquisition deadline.
- `--allow-redirect-origin <ORIGIN>`: explicitly permit a cross-origin redirect
  declared in the manifest.
- `--insecure-test-origin <ORIGIN>`: opt-in HTTP origin restricted to numeric
  loopback fixtures during local tests.

For the full pin manifest schema, redirect ledger rules, and cache invariants,
see [pinned remote acquisition](../design/pinned-closure.md) and
[ADR 0014](../adr/0014-acquisition-uses-a-sandboxed-curl.md).

## Watching files: `suspect watch`

`suspect watch` monitors one or more files or directories recursively for
`.yaml`, `.yml`, and `.json` edits, runs the given command immediately, and
restarts it after a 300 ms debounce window whenever files change:

```console
$ suspect watch specs/ -- suspect check specs/openapi.yaml
$ suspect watch specs/ tests/ -- suspect test run tests/flows.arazzo.yaml --base-url http://127.0.0.1:8080
```

Previous child processes are killed and reaped before respawning, and Ctrl-C
exits cleanly with status `0`. For incremental multi-target SDK watch loops
with content-fingerprinting and read-only previews, see
[`suspect gen session --watch`](sdk-incremental-generation.md).

## Vendor extensions (`x-*`)

Configure custom `x-*` vendor extensions in `.suspect.yaml` under `extensions`
to control both formatter key ordering (`before` / `after`) and schema
validation during `suspect check` and in the LSP:

```yaml
# .suspect.yaml
extensions:
  x-internal:
    after: deprecated
    contexts: [operation, path_item]
    schema:
      type: boolean
  x-rate-limit:
    before: responses
    contexts: [operation]
    schema: schemas/x-rate-limit.json
```

- `before` / `after`: anchor key used by `suspect fmt` and LSP formatting when
  `format.sort_keys` is enabled.
- `contexts`: optional list of OpenAPI contexts (`root`, `operation`,
  `path_item`, `schema`, etc.) restricting where the extension applies. Empty
  applies everywhere.
- `schema`: inline JSON Schema or relative path to a JSON Schema file validated
  by the `extension` check (`suspect check --only extension`).

Custom entries override built-in extension metadata for the same key.
