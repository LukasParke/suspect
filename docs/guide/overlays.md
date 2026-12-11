# OpenAPI Overlays 1.0 and 1.1

An [Overlay](https://spec.openapis.org/overlay/latest.html) is a deterministic,
ordered list of edits applied to an OpenAPI document using RFC 9535 JSONPath
targets. Overlays let you keep one canonical source spec and produce tailored
views (stripping internal endpoints, rewriting server URLs, adding SDK
annotations, or patching third-party specs) without forking the source file.

Every flag is in the [command reference](../reference/cli.md#suspect-overlay).

## Quick start

```console
# Inspect what every action matches and changes without writing output
$ suspect overlay explain public.overlay.yaml api.yaml

# Fail in CI if any action's JSONPath matches nothing (stale overlay)
$ suspect overlay explain public.overlay.yaml api.yaml --check

# Apply an overlay and emit canonical YAML or JSON
$ suspect overlay apply public.overlay.yaml api.yaml -o public.openapi.yaml

# Synthesize an Overlay 1.1 document from two revisions
$ suspect overlay diff old.openapi.yaml new.openapi.yaml -o changes.overlay.yaml
```

## Overlay document structure

`suspect` parses and validates both **Overlay 1.0.0** and **Overlay 1.1.0**
documents (`suspect check --only overlay` validates overlays in CLI and LSP):

```yaml
overlay: 1.1.0
info:
  title: Public API view
  version: "1.0.0"
extends: ./openapi.yaml
actions:
  - target: "$.servers"
    description: Point public docs at production
    update:
      - url: https://api.example.com/v1

  - target: "$.paths[?@['x-internal'] == true]"
    description: Remove internal endpoints
    remove: true

  - target: "$.components.schemas.PublicPet"
    description: Copy shared metadata from Pet (Overlay 1.1)
    copy: "$.components.schemas.Pet"
```

### Action modifiers

Actions execute sequentially against an owned value tree materialized from the
target document. Every action must declare `target` and at least one modifier:

| Modifier | Spec version | Behavior |
|---|---|---|
| `update` | 1.0 & 1.1 | Recursively merges objects by key (overlay wins, new keys append), concatenates arrays, or replaces scalars. |
| `copy` | 1.1 | Evaluates a JSONPath query against the current document state and merges the single matched node into each `target` match. |
| `remove: true` | 1.0 & 1.1 | Deletes every matched entry from its parent object or array. |

Per Overlay 1.1 §4.4.3, when `remove: true` or `copy` is present, `update` has
no effect.

## Commands

### `suspect overlay apply`

```console
$ suspect overlay apply <OVERLAY> <TARGET> [-o FILE] [--to json|yaml]
```

Applies every action in order and writes the resulting document to `--output`
(or stdout). Stderr summarizes how many actions applied and lists any
`unmatched` target expressions. Output serialization defaults to the `--output`
extension, else the target document's format.

### `suspect overlay explain`

```console
$ suspect overlay explain <OVERLAY> <TARGET> [--format text|json] [--check]
```

Dry-runs every action in sequence and reports, for each step:

- `index` (0-based in JSON, 1-based in text)
- `kind` (`update`, `copy`, or `remove`)
- `target` (raw JSONPath expression)
- `matches` (number of nodes selected)
- `before` and `after` previews

With `--check`, exits `1` when any action matches zero nodes — useful in CI to
catch overlays whose selectors silently went stale after a spec refactor.

### `suspect overlay diff`

```console
$ suspect overlay diff <OLD> <NEW> [-o FILE] [--to json|yaml]
```

Compares two document revisions and synthesizes a minimal **Overlay 1.1**
document whose actions transform `<OLD>` into `<NEW>`. Use this when you have
hand-edited a vendor spec and want to extract your local customizations into a
repeatable overlay file.

## Overlays in pipelines and contract packages

You can chain overlays automatically without calling `suspect overlay apply` by
hand:

- **Contract packages**: pass repeatable `--overlay` flags to
  `suspect gen contract`:

  ```console
  $ suspect gen contract api.yaml --overlay clean.overlay.yaml --overlay prod.overlay.yaml -o build/contract
  ```

- **Project manifests** (`suspect.project.json`): list base `overlays` applied
  before publication and named `publish.profiles` for additional per-audience
  views:

  ```json
  {
    "version": 1,
    "entry": "openapi.yaml",
    "overlays": ["overlays/normalize.yaml"],
    "publish": {
      "output": "build/spec.yaml",
      "profiles": {
        "public": ["overlays/strip-internal.yaml"],
        "partner": ["overlays/partner-servers.yaml"]
      }
    }
  }
  ```

  `suspect project build` runs the base overlays into `publish.output`, then
  applies each profile's overlay list on top. See the
  [projects and CI guide](projects-and-ci.md).

## RFC 9535 JSONPath support

Overlay targets, `copy` expressions, Spectral ruleset `given` paths, and Arazzo
`type: jsonpath` criteria all evaluate through the shared `suspect-jsonpath`
engine, which implements [RFC 9535](https://www.rfc-editor.org/rfc/rfc9535)
iteratively (safe on deeply nested documents) and returns deduplicated nodes in
document order:

- **Selectors**: root `$`, current `@`, dot/bracket member access
  (`$.paths['/pets']`), wildcard `*`, array index (including negative indices),
  slice `[start:end:step]`, union `[a, b]`, and recursive descent `..`.
- **Filter expressions**: comparisons (`==`, `!=`, `<`, `<=`, `>`, `>=`),
  logical operators (`&&`, `||`, `!`), existence tests, and parenthesized
  grouping.
- **RFC 9535 §2.4 function extensions**:
  - `length(arg)` — codepoint length of a string, item count of an array, or
    node count of a nodelist
  - `count(nodelist)` — number of nodes matched by a query
  - `match(str, pattern)` — full-string I-Regexp match
  - `search(str, pattern)` — substring I-Regexp match
  - `value(nodelist)` — unwraps a single-node nodelist to its scalar value
