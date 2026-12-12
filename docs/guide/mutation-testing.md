# Mutation testing with recorded replies

`suspect test mutate` asks which response changes your Arazzo suite would
notice. It runs an unchanged [offline replay](contract-testing.md#recording-and-offline-runs)
first. If that passes, it changes **one recorded response at a time** and
runs the entire suite again from the beginning. It never contacts the service
or writes to the cassette.

```console
$ suspect test mutate flows.arazzo.yaml --cassette rec.scj
$ suspect test mutate flows.arazzo.yaml --cassette rec.scj --format json
$ suspect test mutate flows.arazzo.yaml --cassette rec.scj --max-mutants 500 --check
```

Use the same inputs as the original run: `--inputs-file inputs.yaml` and
repeatable `--input name=value`. The command uses the same test settings and
credential discovery as `suspect test run`, but the query match is strict.
An exact match wins, followed by a match ignoring redacted credentials.
A recording of `GET /pets?page=1` never answers `GET /pets?page=2`.
A missing match invalidates the baseline or makes a trial inconclusive. Each replay
starts with a fresh credential cache; token exchanges must also be available
offline. `--base-url` sets the request base, including any path prefix, not a
network destination. Run one HTTP workflow document per invocation; there
is no message broker.

## Read the results

Suppose exchange 1 returns `{"ready":true}`. The schema requires `ready` to be
a boolean, and the workflow checks only that the status is 200. Under
strict conformance, removing the field fails but changing its value does not:

```text
baseline passed: 1 recorded exchange(s) exercised, 0 unused
  detected     #1: set status to 500
  detected     #1: set Content-Type to text/plain
  detected     #1: remove field #/ready
  survived     #1: set #/ready to false
3 detected, 1 survived, 0 inconclusive
```

A survivor isn't necessarily a bug. If the workflow requires the resource
to be ready, strengthen the step and rerun:

```yaml
successCriteria:
  - condition: $statusCode == 200 && $response.body#/ready == true
```

- **Detected**: a test check fails with the changed response. This includes
  contract checks; use `--conformance off` to isolate workflow assertions.
  `--strict-format` and `--check-requests` work as in `test run`.
- **Survived**: the suite still passes, including any retries that recover.
- **Inconclusive**: the trial did not reach its target or encountered a
  transport failure. For example, changing an ID can make a later step
  request a resource that has no recording. That is not evidence that an
  assertion caught the change.

## Scope and CI

Only exchanges exercised in the baseline are considered, in cassette order.
Trials change the status, replace the recorded Content-Type
when present, and probe parseable JSON bodies by removing object
fields, emptying arrays and replacing scalar values. Body edits follow document
order and preserve unrelated bytes. The number after `#` identifies the
cassette exchange; `#/...` is a JSON Pointer into its response. The report
shows the edits, not the original payload values. Treat pointers as potentially
sensitive if object keys contain customer data.

The first 100 mutations run by default; `--max-mutants` accepts 1 through
10000. JSON reports include `baseline_passed`, `exercised`, `unused`, `limited`,
the three verdict counts and `cases`. A failed baseline stops the run before
any mutation. Investigate it with `suspect test run` and the same arguments.

Exit status is 1 for a failed baseline or any inconclusive trial. With
`--check`, any survivor or truncated run also exits 1. Invalid inputs or
a suite with no testable HTTP exchanges exit 2. A clean gate means the
suite caught the generated changes, not that all possible errors are covered.
