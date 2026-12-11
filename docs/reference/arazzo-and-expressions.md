# Arazzo 1.0/1.1 and runtime expressions reference

Complete lookup reference for Arazzo 1.0.1 and Arazzo 1.1 workflows, runtime
expressions, success criteria, failure/success actions, AsyncAPI message steps,
and load profile keys (`suspectLoad: "1.0"`). For task-oriented examples, see
the [contract testing guide](../guide/contract-testing.md) and
[load testing guide](../guide/load-testing.md).

## Supported Arazzo versions and document structure

| Version | Root key | Source descriptions |
|---|---|---|
| Arazzo 1.0.x (`1.0.0`, `1.0.1`) | `arazzo: 1.0.1` | `openapi` (OpenAPI 3.0, 3.1, 3.2), `arazzo` |
| Arazzo 1.1.x (`1.1.0`) | `arazzo: 1.1.0` | `openapi`, `arazzo`, and `asyncapi` (AsyncAPI 2.x/3.x channels for send/receive message steps) |

Top-level sections:

- `arazzo` — specification version string
- `info` — `{ title, version, summary?, description? }`
- `sourceDescriptions[]` — `{ name, url, type? }` (`openapi` default, `arazzo`, `asyncapi`)
- `workflows[]` — `{ workflowId, summary?, description?, inputs?, dependsOn?, steps[], successActions?, failureActions?, outputs?, parameters? }`
- `components` — reusable `inputs`, `parameters`, `successActions`, `failureActions`

## Runtime expressions

Runtime expressions evaluate in step `parameters`, `requestBody.payload`,
`requestBody.replacements`, `successCriteria`, action `criteria`, and `outputs`.

### Exchange and message expressions

| Expression | Meaning |
|---|---|
| `$url` | Fully resolved request URL of the current step |
| `$method` | HTTP method of the current request |
| `$statusCode` | HTTP status code of the current response |
| `$request.header.<name>` | Request header value (case-insensitive) |
| `$request.query.<name>` | Request query parameter value |
| `$request.path.<name>` | Request path parameter value |
| `$request.body` | Whole request payload |
| `$request.body#/<pointer>` | JSON Pointer (RFC 6901) into JSON request body |
| `$response.header.<name>` | Response header value (case-insensitive) |
| `$response.query.<name>` | Response query parameter value |
| `$response.path.<name>` | Response path parameter value |
| `$response.body` | Whole response payload (JSON value or raw text) |
| `$response.body#/<pointer>` | JSON Pointer (RFC 6901) into JSON response body |
| `$message.payload` | Current AsyncAPI message payload (Arazzo 1.1) |
| `$message.payload#/<pointer>` | JSON Pointer into AsyncAPI message payload (Arazzo 1.1) |
| `$message.headers.<name>` | Current AsyncAPI message header (Arazzo 1.1) |
| `$message.correlationId` | Message correlation ID (`x-correlation-id` or `correlationId`, Arazzo 1.1) |

### State, workflow, and component expressions

| Expression | Meaning |
|---|---|
| `$inputs.<name>` | Workflow input value (CLI `--input` > `--inputs-file` > workflow `parameters` > `inputs` schema `default`) |
| `$outputs.<name>` | Named output of the current workflow |
| `$steps.<stepId>.outputs.<name>` | Output captured from an earlier step in the same workflow |
| `$workflows.<workflowId>.outputs.<name>` | Output from another workflow (requires `dependsOn`) |
| `$workflows.<workflowId>.steps.<stepId>.outputs.<name>` | Step output from a prerequisite workflow |
| `$sourceDescriptions.<name>#/<pointer>` | Node inside a named source description |
| `$sourceDescriptions.<name>.<operationId>` | Qualified operation target when multiple OpenAPI descriptions share an `operationId` |
| `$components.parameters.<name>` | Reusable parameter object (`reference:` field; optional local `value` override) |
| `$components.successActions.<name>` / `$components.failureActions.<name>` | Reusable action (`reference:` field) |

### Embedded expressions and payload replacements

- **Whole-value expression**: a JSON leaf such as `qty: $inputs.qty` preserves
  its native JSON type (number, boolean, array, object).
- **Embedded string interpolation**: `"Bearer {$steps.login.outputs.token}"`
  substitutes each `{...}` expression as text.
- **JSON Pointer replacements**: `requestBody.replacements[]` with
  `{ target: "/items/0/name", value: "$inputs.petName" }` patches a JSON
  `payload` before transmission.

## Success criteria

| `type` | Fields | Evaluation |
|---|---|---|
| `simple` (default) | `condition` | Boolean expression using `==`, `!=`, `<`, `<=`, `>`, `>=`, `!`, `&&`, `\|\|`, and `(...)`. Literals: `true`, `false`, `null`, numbers, single-quoted strings (`''` escapes a quote). String comparison is case-insensitive. Extension operator: `=~` (or `/=`) matches a trailing regex pattern. |
| `regex` | `context`, `condition` | Evaluates `context` expression as text and tests regex `condition`. Fails when `context` is missing. |
| `jsonpath` | `context`, `condition` | Evaluates RFC 9535 JSONPath `condition` over `context`; passes when at least one node matches. A root filter (`$[?count(@.pets) > 0]`) also tests against the context object itself. |
| `xpath` | — | Not executed; suites containing `type: xpath` fail plan compilation with the offending step named. |

Steps with no `successCriteria` require a `2xx` HTTP status. Every step is also
checked against its declared OpenAPI response contract at the active
`--conformance` level (`strict`, `schema`, or `off`).

## Failure and success actions

Actions in `onFailure`, `onSuccess`, workflow `failureActions`, and workflow
`successActions` evaluate top-to-bottom; the first action whose `criteria` hold
(or that omits `criteria`) runs. A step-level action with the same `name`
overrides a workflow-level action.

| Action `type` | Key fields | Behavior |
|---|---|---|
| `retry` (`onFailure`) | `retryAfter` (seconds), `retryLimit` (default `1`), optional `stepId` or `workflowId` | Runs optional recovery step/workflow (e.g. token refresh on `401`), waits `retryAfter` (or HTTP `Retry-After`, capped at 5 minutes), and retries up to `retryLimit` times. Falls through to the next action if retries exhaust. |
| `goto` | `stepId` and/or `workflowId` | Jumps to another step in the same workflow or another workflow in the same document. Guarded at 16 gotos and 8 nested workflow calls per workflow. |
| `end` | — | Terminates the workflow (failed after `onFailure`, passed after `onSuccess`). |

## Arazzo 1.1 AsyncAPI message steps

Workflows that mix HTTP calls with AsyncAPI message publish/subscribe declare
an `asyncapi` entry in `sourceDescriptions` and pass `--message-broker <DIR>`
to `suspect test run` (or `tests.message_broker` in `suspect.project.json`):

- **`<DIR>/inbox.jsonl`**: pre-recorded messages consumed by `receive` steps
  (one JSON object per line; consumed messages are not returned again).
- **`<DIR>/outbox.jsonl`**: messages published by `send` steps, appended as
  JSONL for review or downstream verification.

Each line in `inbox.jsonl` / `outbox.jsonl` follows the `Message` schema:

```json
{
  "channel": "orders.created",
  "message_type": "OrderCreated",
  "correlation_id": "ord-42",
  "payload": { "orderId": "ord-42", "total": 19.99 }
}
```

Received payloads are validated against the channel message's declared JSON
Schema from the AsyncAPI description.

## Load profile quick reference (`suspectLoad: "1.0"`)

A `*.load.yaml` profile drives `suspect test load` over an Arazzo document
(full walkthrough in the [load testing guide](../guide/load-testing.md)):

| Top-level key | Purpose |
|---|---|
| `suspectLoad` | Root discriminator, must be `"1.0"` |
| `arazzo` | Path to Arazzo document (relative to profile) |
| `target` | Default base URL (`--base-url` overrides) |
| `environments` | Named overrides of `target` and/or `phases` (`-e NAME`) |
| `phases[]` | Ordered schedule entries: `arrivalRate` (+ optional `rampTo`, `maxVusers`), `arrivalCount`, `vus` (+ optional `iterations`), or `pause` |
| `before` / `after` | Workflow IDs run once before arrivals / after drain |
| `scenarios[]` | `{ name, workflow, weight, inputs?, data?, think?, iterations?, continue_on_failure? }` |
| `http` | `{ timeout, http2, per_vu_connections, cookies, insecure }` |
| `ensure` | `{ maxErrorRate?, thresholds[]?, conditions[]? }` SLO gates deciding exit code |
| `report` | `{ interval, json?, junit? }` |
| `seed` / `grace` | Deterministic RNG seed and post-phase drain window |

Reserved per-user inputs injected automatically under load: `$inputs.__vu`,
`$inputs.__run`, `$inputs.__env`, `$inputs.__scenario`, and
`$inputs.__iteration`. Steps may set `x-suspect-think: 100ms..500ms` to pause
between steps during load tests (`suspect test run` ignores think time).
