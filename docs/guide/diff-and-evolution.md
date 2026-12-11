# Diff, breaking changes, and API evolution

`suspect diff` compares API descriptions from five complementary angles —
structural tree diffs, wire-level breaking changes, recorded-traffic impact,
native SDK interface compatibility, and server-code route drift — and
`suspect why` traces any validation failure back to its source line, git blame,
and recorded traffic history.

Every flag is in the [command reference](../reference/cli.md#suspect-diff).

## Overview

| Command | Question it answers | Fails (exit `1`) when |
|---|---|---|
| `suspect diff structural` | What paths were added, removed, or changed? | Any difference exists (with `--check`) |
| `suspect diff breaking` | Does this OpenAPI or Arazzo revision break consumers? | Any breaking error or warning exists |
| `suspect diff impact` | Which recorded production exchanges break under the candidate spec? | Any previously-passing exchange fails the new contract |
| `suspect diff sdk` | Are generated native SDK interfaces compatible across two sessions? | Compatibility cannot be proven |
| `suspect diff routes` | Do server framework routes match the OpenAPI description? | Undocumented or spec-only routes exist (with `--check`) |
| `suspect why` | Where did a failing constraint come from, and did traffic ever pass it? | Never (investigative report; exit `2` on IO/git error) |

## Structural diff: `suspect diff structural`

Compares two JSON or YAML documents semantically (ignoring formatting,
comments, and YAML vs JSON syntax; objects compare by key, arrays by index, and
numbers compare numerically so `1 == 1.0`):

```console
$ suspect diff structural old.yaml new.yaml
$ suspect diff structural old.yaml new.yaml --format json --check
```

Paths are emitted in RFC 6901 JSON Pointer form (`~` → `~0`, `/` → `~1`) under
`added`, `removed`, and `changed` (`{ path, from, to }`). With `--check`, exits
`1` whenever any difference exists.

## Breaking changes: `suspect diff breaking`

Detects consumer-breaking changes between two **OpenAPI** or **Arazzo**
revisions. The family of the new document automatically selects the OpenAPI or
Arazzo differ.

### File mode vs git baseline mode

```console
# Compare two files directly
$ suspect diff breaking v1/openapi.yaml v2/openapi.yaml

# Compare working tree against a git tag, branch, or commit
$ suspect diff breaking --current openapi.yaml --baseline origin/main
$ suspect diff breaking --current openapi.yaml --baseline v1.4.0 --format sarif
```

Supported output formats: `text` (default), `json`, `sarif`, and `junit`.

### What OpenAPI breaking detection checks

- **Errors** (hard breaks): removed paths, operations, responses, components,
  media types, or webhooks; newly required request properties or parameters;
  narrowed/changed types; `additionalProperties: false` tightening.
- **Warnings** (review-required breaks): tightened schema constraints and new
  security requirements.

Both errors and warnings exit `1` so CI gates surface every potential consumer
break.

### What Arazzo breaking detection checks

When the new document is an Arazzo suite, `diff breaking` checks for removed
workflows, removed steps inside shared workflows, and steps whose target
operation changed (which breaks downstream references and replay cassettes).

### Defaults and editor integration

Configure a default git ref in `.suspect.yaml` (`diff.baseline`) or via
`SUSPECT_GIT_BASE`. `suspect ci --stage breaking` and VS Code's
**Suspect: Breaking Changes (vs base)** command both read the same setting
(VS Code falls back to `HEAD~1` when unset).

## Traffic-backed impact analysis: `suspect diff impact`

Static breaking-change checks tell you what *could* break. `suspect diff impact`
replays a recorded [Suspect Cassette](gateway.md#cassette-format) (`.scj`)
against both `OLD` and `NEW` through the shared contract runtime (at `strict`
conformance) and tells you which **actual recorded exchanges** pass `OLD` but
fail `NEW`:

```console
$ suspect diff impact old.yaml new.yaml prod-sample.scj
$ suspect diff impact old.yaml new.yaml prod-sample.scj --format json
```

Exchanges are classified into three buckets:

- `unaffected` — passed `OLD` and pass `NEW`
- `broken` — passed `OLD` and fail `NEW` (causes exit `1`)
- `already_failing` — failed `OLD` already (pre-existing drift, not new impact)

Broken exchanges are grouped by consumer fingerprint extracted from request
headers (`User-Agent` → `user-agent:<value>`, else `X-Consumer-Id` →
`consumer:<value>`, else `unknown`), so you know immediately which clients a
change affects before shipping.

## Native SDK compatibility: `suspect diff sdk`

Compares two SDK generation sessions across both wire contracts and emitted
native language interfaces, producing a versioned JSON compatibility report or
Markdown migration notes:

```console
$ suspect diff sdk published.session.json candidate.session.json
$ suspect diff sdk published.session.json candidate.session.json --format json
```

See the [SDK compatibility reports guide](sdk-compatibility-reports.md) for the
full classification model (`compatible`, `breaking`, `potentially_breaking`,
`unknown`) and CI gating patterns.

## Server route drift: `suspect diff routes`

Walks a server source directory (`.rs`, `.ts`, `.tsx`, `.js`, and `.go` files,
skipping `target`, `node_modules`, `.git`, `vendor`, `dist`, and symlinks),
extracts literal route registrations by framework pattern, and cross-references
them with the OpenAPI description:

```console
$ suspect diff routes openapi.yaml src/
$ suspect diff routes openapi.yaml src/ --check --format json
```

Supported server frameworks and matched literal route patterns:

- **Rust `axum`**: `.route("/path", get(handler))` (for `get`, `post`, `put`,
  `delete`, `patch`, `head`, `options`)
- **Rust `actix-web`**: `#[get("/path")]` (and corresponding method attribute
  macros)
- **TypeScript / JavaScript `Express`**: `app.get('/path', ...)`,
  `router.post(...)`, `api.delete(...)`
- **Go `net/http`**: `.HandleFunc("/path", ...)` (recorded as method `ANY`)
- **Go `Gin`**: `.GET("/path", ...)`, `.POST(...)`, `.Any(...)`

Path parameters (`:id`, `*rest`) normalize to `{id}` / `{rest}`, and parameter
names are erased when matching against the spec so `/pets/{id}` in code matches
`/pets/{petId}` in OpenAPI. `ANY` routes (Go `net/http` `HandleFunc` and Gin
`.Any`) satisfy any documented method on that path and do not emit
`undocumented` or `method_mismatch` findings by themselves. Pass a directory
path for `<SOURCE>` (single-file paths extract no routes).

Reports three categories:

1. **Undocumented routes**: implemented in server code but absent from the spec
   (includes a suggested OpenAPI fragment to paste in).
2. **Spec-only routes**: declared in the spec but never registered in code.
3. **Method mismatches**: same path registered with different HTTP methods.

With `--check`, exits `1` when undocumented or spec-only routes exist. Exits
`2` if no routes could be extracted from the source path.

## Causal debugging: `suspect why`

When a contract test, validator, or gateway check fails on a schema constraint,
`suspect why` traces that constraint back through the spec file, `git blame`,
and historical traffic cassettes to answer whether it was always broken or
recently regressed:

```console
$ suspect why openapi.yaml "required property \`name\` is missing" \
    --why-line 48 --why-col 9 \
    --cassette-dir recordings/

$ suspect why openapi.yaml "type" --offset 1420 --format json
```

| Flag | Purpose |
|---|---|
| `--why-line` / `--why-col` | 1-based line and column of the failing constraint in `<SPEC>` |
| `--offset` | Byte offset alternative to line/column |
| `--cassette-dir` | Directory of recorded `.jsonl`/`.ndjson`/`.json` cassettes searched to determine whether historical traffic ever passed the constraint |
| `--format` | `text` (timeline + history summary) or `json` |

If recorded traffic previously passed the constraint, `suspect why` flags the
failure as a **regression** alongside the commit author and date that last
touched the constraint line.
