# Contract testing and Arazzo workflows

`suspect test run` runs Arazzo workflows against a server and holds every
reply to the OpenAPI description the workflow names. A step passes when
its reply is one the description declares *and* the step's own success
criteria hold. The same description drives a mock for consumers, generated
stateful sequences, a fuzzer and offline replay, so each of them judges a
reply the same way. Every flag is in the
[command reference](../reference/cli.md#suspect-test-run).

## Quick start

The bundled example ([`examples/contract-testing/`](../../examples/contract-testing/))
has a description and a suite. From the repository root:

```console
$ suspect traffic gateway examples/contract-testing/petstore.openapi.yaml -p 8080 --mode mock --enforce &
$ suspect test run examples/contract-testing/flows.arazzo.yaml --base-url http://127.0.0.1:8080
...
suspect test report
===================
lifecycle ... PASS (1 ms)
  POST http://127.0.0.1:8080/pets -> 201
  GET http://127.0.0.1:8080/pets/1 -> 200
  PUT http://127.0.0.1:8080/pets/1 -> 200
  DELETE http://127.0.0.1:8080/pets/1 -> 204
browse ...... PASS (1 ms)
  GET http://127.0.0.1:8080/pets?limit=20 -> 200
  GET http://127.0.0.1:8080/pets/pet_42 -> 200
6 passed, 0 failed, 0 skipped in 3 ms
```

Against your own service, point `--base-url` at it. The exit code is `0`
when every step passed, `1` when any failed and `2` when nothing could run.

A failure names the check, what was wanted and what arrived:

```text
list ... FAIL (1 ms)
  GET http://127.0.0.1:8080/pets -> 200
  FAIL response-schema: expected a body matching the declared schema, got /items/0/id: value has type integer, expected `string`; /items/0: required property `name` is missing
```

## What a run checks

For every reply, in this order:

| Check | Fails when |
|---|---|
| `response-status` | the status is not one the operation declares: no exact code, no range (`4XX`) and no `default` |
| `response-header` | a response header declared `required` is missing, or a declared header does not satisfy its schema |
| `response-content-type` | the `Content-Type` is not one the response declares (`application/*` and `*/*` cover what they say; parameters such as `charset` are ignored) |
| `response-schema` | a JSON body (`application/json` or any `+json` type) does not satisfy the schema of its media type, or there is no body where the response declares one with a schema |
| the step's `successCriteria` | any criterion does not hold; a step without criteria requires a `2xx` |

The contract checks run whether or not the step has criteria, and a
criterion that expects an error does not excuse the error's body: a `404`
the suite asks for still has to be the `404` the description declares.

`✓ response 200 matches contract` is printed only when a body was compared
with a schema. A response with no content, no schema or a non-JSON media
type is declared but not schema-checked, and nothing is claimed for it.

### Conformance levels

`--conformance` (or `test.conformance` in `.suspect.yaml`) selects how much
of that applies:

| Level | Applies |
|---|---|
| `strict` (default) | everything above |
| `schema` | the body schema of declared responses only; a status or content type the description omits is not a finding (a body in a JSON type the response does not list is still held to its JSON schema). For descriptions that document the success path only |
| `off` | success criteria only |

```yaml
# .suspect.yaml
test:
  base_url: http://localhost:8080
  conformance: schema
```

### What the description may contain

- **OpenAPI 3.0, 3.1 and 3.2.** A 3.0 document is read in its own dialect:
  `nullable: true` admits `null` (also in the `nullable` + `allOf: [$ref]`
  idiom), and a boolean `exclusiveMinimum`/`exclusiveMaximum` beside
  `minimum`/`maximum` is an exclusive bound.
- **`readOnly` and `writeOnly`.** A response may omit a required
  `writeOnly` property and a request may omit a required `readOnly` one.
  Nothing else about the property changes.
- **Inline and shared declarations.** A schema written inline is checked
  like a component. A response, parameter, request body, header or path
  item behind a `$ref` is followed, and so is a schema reference that
  points anywhere in the document (`#/components/schemas/Pet/properties/id`).
- **Composition.** A property declared in one `allOf` member and required
  in another is still excused by its `readOnly` or `writeOnly`. A long
  `uniqueItems` list is checked to the end.
- **Several files.** A reference into another file (`$ref:
  './schemas/pet.yaml'`) is loaded and checked like a local one, recursion
  included. A reference that cannot be loaded fails the step that needs it;
  it is never skipped.

## Writing a suite

A suite is an [Arazzo](https://spec.openapis.org/arazzo/latest.html)
document. `sourceDescriptions` name the OpenAPI descriptions; each step
calls one operation of one of them.

```yaml
arazzo: 1.0.1
info: { title: Pet journeys, version: "1.0" }
sourceDescriptions:
  - { name: petstore, url: petstore.openapi.yaml, type: openapi }
workflows:
  - workflowId: lifecycle
    inputs:
      type: object
      properties:
        petName: { type: string, default: Rex }
    steps:
      - stepId: create
        operationId: createPet
        requestBody:
          contentType: application/json
          payload: { name: $inputs.petName }
        successCriteria:
          - condition: $statusCode == 201
        outputs:
          petId: $response.body#/id
      - stepId: read-back
        operationId: showPet
        parameters:
          - { name: petId, in: path, value: $steps.create.outputs.petId }
```

- **The operation** is `operationId` (qualify it as
  `$sourceDescriptions.<name>.<operationId>` when two descriptions share an
  id) or `operationPath`
  (`'{$sourceDescriptions.<name>.url}#/paths/~1pets/get'`, also without
  the braces or `.url`). An operation that names its description is
  looked for there and nowhere else. Under `strict`, an `operationPath`
  no description declares fails with the check `operation`.
- **Inputs** come from `--input name=value` (repeatable; the value is JSON
  when it parses), `--inputs-file`, then the workflow's `parameters`, then
  the `default` of its `inputs` schema.
- **Outputs** are runtime expressions captured after a passing step and
  read by later steps (`$steps.<id>.outputs.<name>`) and by other workflows
  (`$workflows.<id>.outputs.<name>`, with `dependsOn`).
- **Order.** Workflows run concurrently; `dependsOn` makes one wait for
  another. Steps of a workflow run one at a time, in document order, after
  the steps they depend on or read outputs from.
- **Requests** ask for the media types the operation declares (`Accept`),
  JSON first, and send `application/json` bodies unless `contentType` says
  otherwise. Credentials for the operation's security schemes are injected:
  see [test credentials](test-credentials.md).

### Success criteria

A criterion is a `simple` condition unless it declares a `type`.

| Form | Example |
|---|---|
| comparison | `$statusCode == 201`, `$response.body#/total >= 1`, `$response.header.X-Total > 5` |
| logic and grouping | `$statusCode == 200 \|\| $statusCode == 201`, `!($response.body#/state == 'failed')`, `a && (b \|\| c)` |
| against run state | `$response.body#/id == $steps.create.outputs.petId`, `$response.body#/name == $inputs.petName` |
| existence | `$response.body#/id != null`, or the bare expression `$response.body#/id` |
| pattern (an extension to Arazzo) | `$response.body#/id =~ /^pet_[0-9]+$/`, `$statusCode =~ /^2../`; also spelled `/=`. The pattern is the rest of the condition |
| regex on a context | `context: $response.body#/id`, `condition: '^pet_[0-9]+$'`, `type: regex` |
| JSONPath on a context | `context: $response.body`, `condition: $.items[?@.status == 'available']`, `type: jsonpath` |

The operators are `==`, `!=`, `<`, `<=`, `>`, `>=`, `!`, `&&`, `||` and
parentheses. Literals are `true`, `false`, `null`, numbers and
single-quoted strings (`''` is a quote). String comparison is
case-insensitive, as Arazzo requires. A header value that spells a number
compares as that number. An expression may be written `{$statusCode}`.

- A value that is not there equals `null` and nothing else.
- A body that is not JSON is its text: `$response.body == 'OK'`.
- A literal, `$statusCode` or `$method` standing alone compares nothing.
  `$statusCode == 200 || 201` would hold for every reply, so a suite with
  such a condition does not compile.
- A regex criterion whose context is missing (a header the reply does not
  carry) fails.

A JSONPath criterion (RFC 9535) holds when the query selects at least one
node. A query that is one filter on the root, such as Arazzo's own example
`$[?count(@.pets) > 0]`, is also tried with the context itself as the
filter's current node, so it works when the context is an object.

When a condition does not hold, the failure shows what its expressions
were:

```text
FAIL $statusCode == 200 && $response.header.X-State == 'done': expected $statusCode == 200 && $response.header.X-State == 'done', got $statusCode = 503, $response.header.X-State = <missing>
```

### Actions

`onFailure` and `onSuccess` list actions. The first action whose `criteria`
hold applies (an action without criteria always does).

```yaml
- stepId: wait-for-job
  operationId: showJob
  successCriteria:
    - condition: $response.body#/state == 'done'
  onFailure:
    - name: still-running
      type: retry
      retryAfter: 0.5      # seconds
      retryLimit: 20
      criteria:
        - condition: $statusCode == 200
    - { name: give-up, type: end }
```

| Action | Effect |
|---|---|
| `retry` (`onFailure`) | the step runs again after `retryAfter` seconds, up to `retryLimit` times (once when omitted). A `Retry-After` response header in seconds overrides `retryAfter`; no pause is longer than five minutes. Optional `stepId` or `workflowId` runs first (for example, refreshing an expired token on `401`) before the retry. The step is judged by its last attempt. An exhausted retry is passed over for the next action |
| `goto` with `stepId` or `workflowId` | transfers execution to another step of the same workflow or another workflow (with optional starting `stepId`) in the same document; steps the jump passes over are not run. A workflow follows at most 16 gotos and 8 nested workflow calls |
| `end` | the workflow ends: failed after `onFailure`, passed after `onSuccess` |

A step may also invoke another workflow directly (`workflowId: <id>`), passing
its `parameters` as inputs and exposing the child workflow's `outputs` through
`$steps.<stepId>.outputs.<name>`.

A workflow's `failureActions` and `successActions` apply to every step,
after the step's own; a step's action of the same name replaces the
workflow's. Reusable actions (`reference:
$components.failureActions.<name>`) and reusable parameters (`reference:
$components.parameters.<name>`, with optional local `value` override) are
resolved.

A request body may carry `replacements`: each sets the value at a JSON
Pointer `target` of a JSON `payload`, and its `value` may be a runtime
expression. Full exchange expressions (`$url`, `$method`, `$statusCode`,
`$request.header.*`, `$request.query.*`, `$request.path.*`,
`$request.body#/...`, `$response.*`, and `$sourceDescriptions.<name>#/...`)
evaluate in criteria, actions, and outputs. See the
[Arazzo and runtime expressions reference](../reference/arazzo-and-expressions.md)
for the complete grammar.

### AsyncAPI message steps (Arazzo 1.1)

Arazzo 1.1 workflows that combine HTTP calls with AsyncAPI `send`/`receive`
steps pass `--message-broker <DIR>` (or `tests.message_broker` in
`suspect.project.json`). `<DIR>/inbox.jsonl` supplies pre-recorded messages to
`receive` steps and `<DIR>/outbox.jsonl` records messages published by `send`
steps; received payloads are validated against the channel's AsyncAPI JSON
Schema and expose `$message.payload`, `$message.headers.<name>`, and
`$message.correlationId` (see the
[Arazzo reference](../reference/arazzo-and-expressions.md#arazzo-11-asyncapi-message-steps)).

## Running suites

```console
$ suspect test run flows.arazzo.yaml                      # test.base_url, else http://localhost:8080
$ suspect test run tests/ other.arazzo.yaml               # every *.arazzo.{yaml,yml,json} under tests/, as one gate
$ suspect test run flows.arazzo.yaml --filter checkout    # workflows whose id contains "checkout"
$ suspect test run flows.arazzo.yaml --input petName=Tom --inputs-file inputs.yaml
$ suspect test run flows.arazzo.yaml --conformance schema
$ suspect test run flows.arazzo.yaml --check-requests --strict-format
$ suspect test run flows.arazzo.yaml --coverage --min-coverage 80 --coverage-file out/coverage.json
```

Settings come from `.suspect.yaml` next to the suite (`suspect config
--explain` shows each value and where it came from); flags win.

- `--check-requests` validates every outbound HTTP request built by a step
  against its declared OpenAPI parameters and request body schema.
- `--strict-format` asserts JSON Schema `format` keywords (`uuid`, `email`,
  `date-time`, `date`, `uri`, `ipv4`, `ipv6`, etc.) during contract checks.
- `--coverage`, `--coverage-file`, and `--min-coverage <PCT>` track OpenAPI
  operation and declared-response coverage across the run and fail the gate
  when coverage drops below the configured threshold.

### Reports

| Output | How |
|---|---|
| text (default) | progress lines, then the report above |
| NDJSON | `--format ndjson`: one event per line, ending with `run_done` and the run summary |
| JUnit XML | `--junit out/junit.xml`: one `<testsuite>` per workflow, one `<testcase>` per step, failures with every failed check and the requests sent; steps not reached are `<skipped>` |
| JSON | `--report-file out/report.json`: counts and one entry per step (`suite`, `name`, `status`, `failures`, `requests`) |

A step is one case however often a `goto` ran it, and it is failed if any
run of it failed; a retry replaces only the attempt it retries. The totals
count each step once, so `passed + failed + skipped` is the number of
steps.

`suspect test stateful`, `fuzz` and `replay` take `--junit` and
`--report-file` too, with one case per sequence, operation and exchange.

## Recording and offline runs

Record a run through the gateway, then repeat it without the service:

```console
$ suspect traffic gateway api.yaml -p 9000 --mode record --upstream http://staging:80 --cassette rec.scj &
$ suspect test run flows.arazzo.yaml --base-url http://127.0.0.1:9000
$ suspect test run flows.arazzo.yaml --cassette rec.scj          # offline
```

Offline, each request is answered by the recording of that request: the
method, path and query are matched, the scheme and host are not, so a
cassette recorded against one host replays against any base URL. A request
sent twice walks its recordings in order (read, delete, read again), and a
recording with the same request body is preferred. If there is no exact
query match, replay compares the non-credential fields before falling
back to the same path with a different query. A request the cassette does
not hold at all fails its step with a `transport` failure that names it.

The recorder redacts common credentials. Review each cassette for sensitive
data before sharing or committing it. The replies in it are still held to
the contract: after the description changes, an offline run shows which
recorded replies no longer conform. Without running the suite,
`suspect diff impact old.yaml new.yaml rec.scj` checks recorded requests
and replies independently against both revisions.

More on recording, redaction and the cassette format is in the
[gateway guide](gateway.md).

### Turn a recording into a workflow

Import a reviewed cassette to get an editable test without copying its
request or response values into the suite:

```console
$ suspect gen arazzo api.yaml --cassette rec.scj -o tests/recorded.arazzo.yaml
$ suspect test run tests/recorded.arazzo.yaml --cassette rec.scj --check-requests
$ suspect gen arazzo api.yaml --cassette rec.scj -o tests/recorded.arazzo.yaml --check
```

The `recorded` workflow keeps exchange order, including repeated operations
and expected errors. Each step targets an OpenAPI operation and asserts its
recorded status. Normal response contract checks still apply. A successful
`POST` that returned an `id` can supply the last path parameter of a later
request for that item via `$steps.<stepId>.outputs.id`.

Path values, declared query and header parameters, and JSON object or array
bodies become named `$inputs`, not embedded defaults. The step extension
`x-suspect-cassette-v1` points to the exchange number that supplies those
inputs during offline runs. Use the same cassette: a missing exchange or
changed operation is an error. Replay still selects the response by request.
For documents with recorded steps it requires the same query (excluding
redacted credentials); it never substitutes a different page or search.
The generator does not import cookies, authentication headers, secret query
parameters or undeclared headers. Use [test credentials](test-credentials.md)
for authentication. An empty recording, an unrecognized route, an undeclared
non-credential query parameter or an unsupported request body stops generation
instead of silently changing a request or dropping a step.

Review the operations before running live: the sequence may create, modify
or delete resources. Supply test data for the required inputs with
`--inputs-file` or `--input`, or edit the input defaults in the suite.
Without a cassette, `test run` checks for missing bindings before it sends
requests. These are ordinary Arazzo inputs for other runners too.

## Tests generated from the description

Neither needs a handwritten suite; both hold replies to the contract at the
same `--conformance` level, and `gen arazzo` synthesizes an editable,
executable Arazzo 1.0.1 suite directly from the OpenAPI description:

```console
$ suspect gen arazzo api.yaml -o flows.arazzo.yaml
$ suspect test stateful api.yaml --base-url http://localhost:8080
$ suspect test fuzz api.yaml --base-url http://localhost:8080 --runs 50 --negative-auth --coverage
```

- `gen arazzo` uses both OpenAPI `responses.*.links` and resource CRUD
  lifecycles (plus standalone `GET`/`HEAD` operations) to emit an Arazzo
  1.0.1 workflow suite with realistic `readOnly`-aware request bodies and
  response-ID chaining. Pass `--check` in CI to catch suite drift.
- `test stateful` derives create → use → delete sequences from the paths
  (`POST /pets` creates what `GET /pets/{petId}` reads) and fails a
  sequence on a non-`2xx` status or a reply that breaks its contract.
  Pass `--emit-arazzo` to output Arazzo YAML instead of JSON sequences.
- `test fuzz` cycles twelve deterministic schema-aware mutation kinds
  (including boundary values, invalid enums/formats, missing required fields,
  and injection probes) across path, query, header, cookie, and body inputs,
  with optional `--credentials`, `--negative-auth` (unauthenticated requests to
  secured operations), `--protocol-probes` (malformed JSON, wrong
  `Content-Type`, unexpected extra properties), and `--evolved`
  (`--rounds`, `--per-round`) coverage-guided seed evolution. A `5xx` or a
  transport failure is a **crash**; any other reply the operation does not
  declare is a contract **violation**. `--conformance schema` leaves
  undeclared statuses out.

## The consumer's side

The provider proves it answers as described; a consumer has to send what
the description allows.

```console
$ suspect traffic gateway api.yaml -p 8080 --mode mock --enforce --journal traffic.jsonl
# run the consumer's own tests against http://127.0.0.1:8080
$ suspect traffic drift api.yaml traffic.jsonl --check
```

- The mock answers from the description's examples and schemas, in the
  media type and status the description declares. With `--enforce` it
  rejects a request that breaks the contract (a missing or ill-typed
  parameter, a body that fails its schema) the way the operation declares
  its rejections: its `400`, `422`, another `4xx` or `default` response, or
  a `400` problem document when it declares none.
- `traffic drift --check` exits `1` when the consumer called endpoints or
  sent query parameters the description does not declare.
- `suspect diff breaking old.yaml new.yaml` and `suspect diff impact`
  tell a provider what a change would break before it ships.

## In CI

```yaml
# .github/workflows/contract.yml
jobs:
  contract:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: docker compose up -d --wait api        # the service under test
      - uses: LukasParke/suspect/.github/actions/suspect@v0.1.0
        with:
          command: test
          arazzo: tests/contract
          base-url: http://127.0.0.1:8080
          junit: out/contract.xml
      - uses: actions/upload-artifact@v4
        if: always()
        with: { name: contract-report, path: out/contract.xml }
```

The action downloads the release binary. Before a release exists, or to
test an unreleased revision, reference the action by branch or commit and
set `version: source`: it builds the CLI with cargo from that revision
(a few minutes; the runner needs a Rust toolchain).

A repository with several projects declares its suites in
`suspect.project.json` and runs them with the rest of its checks:

```json
{ "tests": { "arazzo": ["tests/flows.arazzo.yaml"], "base_url": "http://127.0.0.1:8080" } }
```

```console
$ suspect ci --stage test
```

## In the editor

The VS Code Testing view lists the workflows and steps of every Arazzo
document and runs them with the same binary and settings; a failed check
is shown on the criterion or step that failed. See the
[editors guide](editors.md).

## Limits

- Bodies are schema-checked for JSON (`application/json` and `+json`) and
  `application/x-www-form-urlencoded` media types. XML and binary bodies are
  checked for status and content type only.
- `type: xpath` criteria and `replacements` on a non-JSON payload are not
  evaluated: the suite fails to compile and reports which step uses them.
- Cross-document `workflowId` references (`$sourceDescriptions.<name>.<workflowId>`)
  validate statically but are not executed across separate Arazzo files.
