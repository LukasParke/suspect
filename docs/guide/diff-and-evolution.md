# Diff, breaking changes, and API evolution

`suspect diff` compares API descriptions from five complementary angles —
structural tree diffs, wire-level breaking changes, recorded-traffic impact,
native SDK interface compatibility, and server-code route drift — and
`suspect why` traces any validation failure back to its source line, git blame,
and recorded traffic history.

Every flag is in the [command reference](../reference/cli.md#suspect-diff).

## Review an API change

Start with two OpenAPI 3.x documents. The review compares their resolved
contracts and searches for a small [executable example](compatibility-proofs.md)
that demonstrates a break. It runs locally and never calls the API.

```console
$ suspect review v1/orders.yaml v2/orders.yaml
$ suspect review --base origin/main --current orders.yaml --format json
$ suspect review --base origin/main                   # inside a Suspect project
```

In Git mode, `--base` overrides `diff.baseline` and `SUSPECT_GIT_BASE`.
Omit `--current` to discover the project's entry and compare the SDK targets
in both project manifests by name, including added and removed packages.
This compares **source** revisions. A changed project entry or an overlay
pipeline requires separate review: compare the published artifacts explicitly.
Missing Git inputs are errors; ensure the base ref is available locally.

Add evidence independently. Without it, the report marks those checks as
not performed, rather than claiming no consumers were affected:

```console
$ suspect review old/api.yaml api.yaml --cassette sample.scj --regressions-out cases.json
$ suspect review old/api.yaml api.yaml --check-regressions cases.json
$ suspect review old/api.yaml api.yaml --old-sdk old/sdk.json --new-sdk sdk.json
$ suspect review old/api.yaml api.yaml --consumers . --patch-out migration.patch
```

- A recorded request rejected by the candidate demonstrates a break. An old
  response that no longer matches the candidate is drift, not proof of an
  incompatible new response. The review reports both separately.
- `--check-regressions` replays the saved cases instead of searching for new
  ones. The other checks still run. No regression file is created when the
  search finds no verified examples.
- Paired [SDK sessions](sdk-incremental-generation.md) override project targets.
  Each must describe the corresponding input, including referenced documents.
  The SDK recommendation concerns the native package, not the API version.
- The [consumer scan](consumer-impact.md) is opt-in. A bound stale usage
  requires review even if there is no safe automatic patch. Neither output
  flag replaces an existing file or edits application code.

`--format json` returns `suspect.review.v1`. Exit 0 (`passed`) means no
blocking evidence within the checked scope; it does not guarantee every caller
works. Both a demonstrated break (`breaking`) and unresolved risk
(`review-required`) exit 1. Input, baseline and output errors exit 2.

## Overview

| Command | Question it answers | Fails (exit `1`) when |
|---|---|---|
| `suspect diff structural` | What paths were added, removed, or changed? | Any difference exists (with `--check`) |
| `suspect diff breaking` | Does this OpenAPI or Arazzo revision break consumers? | Any breaking error or warning exists |
| `suspect diff impact` | Which recorded requests or replies no longer conform? | A new rejection, indeterminate evidence, or no recordings |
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

Each OpenAPI 3.x revision is loaded independently, including the documents its
references reach. A Git baseline stages only reachable regular files from one
Git tree in a temporary directory removed after comparison. Missing files and
references outside the repository fail rather than reading the working tree.
The CLI, editor, CI gate and release planner all use the
[SDK wire comparison](sdk-compatibility-reports.md#wire-variance-and-proof-boundaries):

- **Requests:** every old request must still fit the new contract. Requiring
  a previously optional field can break callers.
- **Responses:** every new reply must fit the old contract. Adding an enum
  value can break an existing decoder; removing a possible value narrows
  the output and is safe on the wire.

Public declaration checks also flag removals of response statuses, media types,
component schemas and webhooks. Swagger 2.0 has declaration checks only.
Use `diff sdk` for changes to generated package symbols.

JSON findings separate the gate's `severity` from the evidence (`impact`:
`breaking`, `potentially-breaking`, or `unknown`). `file`, `line` and `col`
locate the candidate change, including an external schema when available.
Both errors and warnings exit `1`: an inconclusive comparison is not a pass.

### What Arazzo breaking detection checks

When the new document is an Arazzo suite, `diff breaking` checks for removed
workflows, removed steps inside shared workflows, and steps whose target
operation changed (which breaks downstream references and replay cassettes).

### Defaults and editor integration

Configure a default git ref in `.suspect.yaml` (`diff.baseline`) or via
`SUSPECT_GIT_BASE`. `suspect diff breaking --current api.yaml`,
`suspect ci --stage breaking` and VS Code's
**Suspect: Breaking Changes (vs base)** command read the same setting
(VS Code falls back to `HEAD~1` when unset).

## Traffic-backed impact analysis: `suspect diff impact`

Static checks tell you what *could* break. `suspect diff impact` evaluates a
[Suspect Cassette](gateway.md#cassette-format) (`.scj`) offline against both
`OLD` and `NEW`. The shared contract runtime checks request parameters,
headers and bodies separately from the recorded replies (at `strict`
conformance). A request rejected by `NEW` may affect a caller. A historical
reply outside the new response contract is drift, not proof that a new
server will send a reply an existing client cannot read.

```console
$ suspect diff impact old.yaml new.yaml prod-sample.scj
$ suspect diff impact old.yaml new.yaml prod-sample.scj --format json
```

Exchanges are counted once in four buckets:

- `unaffected` — passed `OLD` and pass `NEW`
- `broken` — at least one side passed `OLD` but fails `NEW`, even if the
  other side was already failing
- `unknown` — no proven regression, but an ambiguous route, redaction,
  missing reference or incomplete validation prevents a verdict
- `already_failing` — failed `OLD` already and no new failure was found

JSON reports include `request_breaks` and `response_mismatches` (one exchange
can contribute to both), plus each entry's cassette `id`, `request` and
`response` results. Their `old` and `new` checks include `outcome`
(`passed`, `failed`, `unknown`, or `skipped` when the operation is absent)
and `reasons`. The command exits `1` for a broken or unknown exchange or a
cassette with no exchanges. No recorded failures does not prove compatibility
for unobserved traffic.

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
