# Exit codes and output formats reference

Uniform exit-code contract and every machine-readable report, recording, and
interchange format emitted or consumed by `suspect`.

## Exit codes

Every CLI command returns one of four status codes (per-command details are in
the [command reference](cli.md#exit-status)):

| Code | Meaning |
|---|---|
| `0` | Clean run (or clean Ctrl-C shutdown on long-running servers: `traffic gateway`, `lsp`, `watch`, `gen bridge`, `gen session --watch`) |
| `1` | Findings reported, contract/SLO check failed, breaking change detected, drift found (`--check`), or generation refused |
| `2` | Usage error, invalid configuration/manifest, missing required tool (e.g. Bun), or nothing matched `--filter` |
| `130` | Interrupted by Ctrl-C on a non-server command |

## Finding formats (`check`, `validate`, `lint`, `rules check`, `diff breaking`, `gen admission`, `traffic drift`)

Selected via `--format <FORMAT>`:

| Format | Description |
|---|---|
| `text` (default) | Human-readable `file:line:col [SEVERITY] code: message` lines with `how to fix:` hints and suppressed/baselined counts on stderr |
| `json` | Structured JSON containing active findings (file, severity, code, message, line, col, range), `suppressed` list, and `baselined` count where applicable |
| `sarif` | [SARIF 2.1.0](https://docs.oasis-open.org/sarif/sarif/v2.1.0/) log compatible with GitHub Code Scanning; baselined findings carry `baselineState: "unchanged"` |
| `junit` | JUnit XML with one `<testcase>` per check/rule failure for CI test dashboards |

## Test and load reports (`test run`, `test stateful`, `test fuzz`, `test load`, `test replay`)

| Flag | Format | Contents |
|---|---|---|
| `--format text` | Human console | Per-workflow / per-step pass/fail output, failed check expectations vs observed values, and totals |
| `--format ndjson` | Newline-delimited JSON | Streaming `TestEvent` records (`test run`) or periodic `load_snapshot` + `meta` + `run_summary` records (`test load`), ending with a summary event |
| `--report-file FILE` | JSON | Structured run report: counts and per-case entries (`suite`, `name`, `status`, `failures`, `requests`) for tests; versioned (`version: 1`) `run`, `scenarios`, `phases`, `hooks`, `intervals`, `aggregate`, and `ensure` for `test load` |
| `--junit FILE` | JUnit XML | One `<testsuite>` per workflow and `<testcase>` per step (with `<skipped>` for unreached steps); for `test load`, one `<testcase>` per `ensure` gate |
| `--coverage-file FILE` | JSON | `CoverageReport` from `test run` and `test fuzz`: `operations_total`, `operations_covered`, `operation_coverage_pct`, `statuses_total`, `statuses_covered`, `status_coverage_pct`, `total_exchanges`, `schema_validated_exchanges`, per-operation `operations[]`, and `uncovered_operations[]` |

## Suspect Cassette (`.scj`)

Append-only, git-diffable JSON Lines format written by
`suspect traffic gateway --mode record` and consumed by `test run --cassette`,
`test replay`, `traffic gateway --mode replay`, `traffic drift`, `traffic har`,
`diff impact`, `review`, `test gaps`, `test mutate`, and `gen arazzo --cassette`.

Line 1 is a `CassetteHeader`:

```json
{"format":"suspect-cassette","version":1,"recorded_at_ms":1760000000000,"source":"petstore.openapi.yaml"}
```

Every subsequent line is a `CassetteEntry`. Recording applies name-based
redaction to headers, URLs and supported bodies. Inspect recordings before
sharing; arbitrary data may still identify users.

```json
{
  "id": 1,
  "method": "GET",
  "url": "http://127.0.0.1:8080/pets?limit=20",
  "status": 200,
  "request_headers": [["accept", "application/json"]],
  "request_body": {"encoding": "utf8", "content": "", "sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"},
  "response_headers": [["content-type", "application/json"]],
  "response_body": {"encoding": "utf8", "content": "{\"items\":[]}", "sha256": "..."},
  "duration_ms": 1.24
}
```

- `encoding`: `"utf8"` for valid UTF-8 bodies, `"base64"` for binary payloads.
- `sha256`: lowercase hex SHA-256 of the raw bytes, verified when reading.
- Offline matching strips scheme, host, and fragment and normalizes `%XX`
  percent escapes so recordings replay across environments
  ([ADR 0038](../adr/0038-a-cassette-replays-by-request.md)).

## Suspect Journal (`.jsonl`) and HAR 1.2 export

- **Suspect Journal**: newline-delimited JSON emitted by `traffic gateway`
  (stdout or `--journal FILE`) and test `--journal FILE`. Traffic records carry
  correlation ID `gw/<seq>`, redacted headers/bodies, and contract validation
  verdicts. Both `traffic drift` and `traffic har` accept either a `.scj`
  cassette or a `.jsonl` journal.
- **HAR 1.2**: `suspect traffic har <TRAFFIC> -o out.har` exports any cassette
  or journal as standard HTTP Archive 1.2 JSON for browser devtools and HTTP
  profilers.

## Versioned JSON report schemas

Several subcommands emit self-describing JSON documents carrying an explicit
`format` identifier:

| Command | `format` identifier | Contents |
|---|---|---|
| `suspect review --format json` | `suspect.review.v1` | Verdict, scope limitations, findings, wire changes, verified proofs, and optional traffic, SDK and consumer evidence |
| `suspect review --regressions-out` | `suspect.regressions.v1` | Offline request and response cases; [replay against both contracts](../guide/compatibility-proofs.md) |
| `suspect test gaps --format json` | `suspect.test.gaps.v1` | Coverage numerators, denominators, percentages, gaps and generated workflow IDs |
| `suspect test fuzz --regressions-out` | `suspect.fuzz-regressions.v1` | Reconstruction recipes for [live fuzz reruns](../guide/fuzz-regressions.md), not offline review cases |
| `suspect gen contract` (`manifest.json`) | `suspect.contract.v1` | `title`, `api_version`, SHA-256 `revision`, `documents[]`, `operations`, `schemas`, `ref_edges`, `cyclic_refs`, `overlays[]`, `unresolved_refs[]` |
| `suspect ci --format json` | `suspect.ci.v1` | `root`, `passed`, `failed`, and per-project `projects[]` with stage-by-stage `stages[]` verdicts |
| `suspect dev evidence --format json` | `suspect.sdk-evidence.v1` | `backends[]`, `claimed[]`, `unclaimed[]`, and `missing_evidence[]` across the twelve-language feature registry |
| `suspect diff sdk --format json` | SDK compatibility report | Wire + native interface classifications and migration notes ([SDK compatibility reports](../guide/sdk-compatibility-reports.md)) |
| `.suspect-artifacts.json` | Artifact ownership manifest | Content hashes and logical owners for generated files ([artifact ownership](artifact-ownership.md)) |
