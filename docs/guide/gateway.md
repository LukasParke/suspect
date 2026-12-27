# Gateway, recording and replay

`suspect traffic gateway` serves an OpenAPI document as a mock, or sits in
front of a real server to validate, record or replay its traffic. Recorded
traffic feeds offline contract tests, drift reports and HAR export. Every
flag is in the [command reference](../reference/cli.md#suspect-traffic-gateway).

## Modes

```console
$ suspect traffic gateway api.yaml -p 8080 --mode mock
$ suspect traffic gateway api.yaml -p 9000 --mode proxy    --upstream http://staging:80
$ suspect traffic gateway api.yaml -p 9000 --mode validate --upstream http://staging:80 --enforce
$ suspect traffic gateway api.yaml -p 9000 --mode record   --upstream http://staging:80 --cassette rec.scj
$ suspect traffic gateway api.yaml -p 9001 --mode replay   --cassette rec.scj
$ suspect traffic gateway api.yaml -p 9002 --mode scenario --scenario steps.json
```

| Mode | What it does |
|---|---|
| `mock` | answers from the spec's examples and schemas, with the status and media type each operation declares; `--enforce` rejects a request that breaks the contract the way the operation declares its rejections (`400` when it declares none) |
| `proxy` | forwards to `--upstream` and journals each exchange |
| `validate` | forwards and checks requests and responses against the spec, with the checks `suspect test run` applies; `--enforce` rejects an invalid request with 400 instead of forwarding it |
| `record` | forwards and writes each exchange to `--cassette` |
| `replay` | answers from a recorded cassette; the spec argument is ignored |
| `scenario` | answers a scripted sequence of steps (`{"steps": [{"method", "path_suffix", "status", "body"}]}`) |

A mock reply satisfies the schema it is built from: an `example`,
`default` or `const` is used as written, and otherwise numbers respect
their bounds, strings their `format`, length and (for simple patterns)
`pattern`, arrays their `minItems`, and a recursive schema ends in an empty
list rather than a `null`. An `allOf` is the merge of its members, and a
`oneOf` or `anyOf` beside `properties` adds its first branch to the
object. A reply past a few thousand values is finished with only what its
schema requires. Declared response headers are sent with example values,
except those that describe the message itself (`Content-Length`,
`Content-Encoding`, `Transfer-Encoding`, `Connection`), which the server
sets to match what it sends. So a suite run against the mock under
`strict` conformance fails only where the description contradicts itself,
such as an `example` that does not match its schema.

The gateway binds `127.0.0.1`. `-p 0` picks a free port and prints
`gateway listening on 127.0.0.1:<PORT> (<mode>)` on stderr once ready to serve.
Ctrl-C stops it with exit status `0`.

Defaults come from `.suspect.yaml`, and the flags win over them:

```yaml
gateway:
  port: 8080        # editor setting: suspect.gateway.port
  mode: mock
  upstream: http://staging:80
```

### Fault injection

`--delay-ms` with `--delay-pct` delays a share of requests, and
`--error-status` with `--error-pct` fails a share of them, in every mode but
`replay`. Which requests are hit depends only on the request, so the pattern
is the same on every run. Use it to test client retries and timeouts.

### Journals and redaction

Each exchange is journaled as one JSON line on stdout, or appended to
`--journal FILE`. Both journals and cassettes redact sensitive headers and
URL query values, including percent-encoded parameter names. The recorder
also scrubs JSON fields and URL-encoded forms before hashing the stored body.
Malformed declared JSON and multipart forms are replaced by `[redacted]`.
Use `--redact-header NAME` for another header or `--redact-json-key KEY` for
another sensitive name suffix (headers, query, form and JSON fields). Both
options are repeatable.

The `record` and `validate` modes ask the upstream for an uncompressed reply,
because a compressed body can be neither checked nor redacted by field.

**Review recordings before sharing them.** The denylist cannot identify
every secret or personal detail. Paths, arbitrary values and opaque payloads
can still contain sensitive data. `traffic har` reapplies the default
redaction policy even when exporting an older recording. Redaction changes
the recorded bytes, not the exchange forwarded to the upstream.

## Using recorded traffic

```console
$ suspect test run flows.arazzo.yaml --cassette rec.scj    # contract tests, offline
$ suspect traffic drift api.yaml rec.scj --check            # traffic the spec does not describe
$ suspect traffic audit api.yaml rec.scj --suggest fix.yaml # which fields the traffic proves wrong
$ suspect traffic har rec.scj -o rec.har                    # HTTP Archive 1.2
$ suspect diff impact old.yaml new.yaml rec.scj             # request rejections and historical reply mismatches
$ suspect test replay rec.scj --upstream http://staging:80  # re-issue traffic and report drift
```

Offline, `test run --cassette` answers each request with the recording of
that request (method, path and query; not scheme or host), so the order
workflows happen to run in does not matter; see
[contract testing](contract-testing.md#recording-and-offline-runs). The
gateway's own `replay` mode is stateless: the latest recording of a request
always answers it.

`traffic drift` reads a cassette or a journal and reports endpoints and query
parameters the traffic used that the spec does not declare, recorded cassette
responses that break the declared contract (at `--conformance strict|schema|off`,
with optional `--strict-format`), and declared operations the traffic never
touched. `--check` exits `1` on undeclared endpoints, undeclared parameters, or
response contract violations. `--ignore-param` skips a parameter, such as the
auth token CI passes. `--format` takes `text`, `json`, `sarif` or `junit`.

`traffic drift` judges each exchange. To correct the spec itself, use
[`traffic audit`](spec-audit.md), which totals the evidence for each field.

## Cassette format

A Suspect Cassette (`.scj`) is JSON Lines. The first line is a header
(`format`, `version`, `recorded_at_ms`, `source`). Each later line is one
exchange, with sha256-hashed bodies stored as UTF-8 or base64. Cassettes are
append-only and diff well in git. Replay, offline tests and drift checks
read them. See the [exit codes and formats reference](../reference/formats.md#suspect-cassette-scj)
for the exact record schema.

## From the editor

In VS Code, `Suspect: Start Mock Gateway` and `Suspect: Stop Mock Gateway`
run the gateway on the open spec at `suspect.gateway.port` (see the
[editors guide](editors.md)).
