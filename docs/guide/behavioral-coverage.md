# Find and test coverage gaps

`suspect test gaps` checks recorded exchanges against an OpenAPI 3.x document
offline. With no recordings, it lists the scenarios a new suite could cover.
It does not contact the API or treat tests it generated as evidence.

```console
$ suspect test gaps api.yaml
$ suspect test gaps api.yaml --cassette smoke.scj --cassette integration.scj
$ suspect test gaps api.yaml --cassette smoke.scj -o tests/gaps.arazzo.yaml
$ suspect test gaps api.yaml --cassette smoke.scj --baseline origin/main --check-changed --format json
```

Use recordings from one service and version. Like [cassette replay](gateway.md),
route matching uses method and path, not host. To capture new evidence, run
the generated workflows through a recording gateway and include the new
cassette on the next run. Review workflows first: even a single step can
create, change or delete data. Prefer a disposable test environment.

## Reading the report

Each metric shows covered scenarios over declared scenarios. An empty
denominator is `n/a` (`null` percent in the `suspect.test.gaps.v1` JSON report).
The same scenario counts once across repeated recordings.

- **Operations and response variants** require a matching operation and a
  conforming response, including declared headers and JSON schemas. Exact
  statuses take precedence over ranges and then `default`. A rejected
  invalid request can cover a declared 4xx response, not a successful input.
  Unmatched routes, indeterminate evidence (including redacted schema values)
  and nonconforming replies do not earn credit.
- **Request constraints** count successful 2xx exchanges with a valid request
  exercising each declared parameter, JSON body and top-level writable JSON
  field. Each explicit enum member and inclusive numeric minimum or maximum
  adds a separate case. JSON bodies must carry the declared content type.
  These are observed examples, not exhaustive schema or branch coverage.
- **Authentication** checks for successful requests carrying the credential
  locations of one unambiguous security alternative, plus anonymous success when
  allowed or anonymous rejection when 401/403 is declared. Header presence
  can be observed after redaction; credential validity, OAuth scopes and
  transport-level identity cannot be inferred from a recording.
- **Changed behavior** covers all the preceding scenarios on operations
  changed relative to `--old previous.yaml` or `--baseline <git-ref>`.
  Comparison uses the same wire evidence as [breaking-change review](diff-and-evolution.md),
  including referenced schemas. An operation ID rename alone is not a wire
  change. Unattributable changes conservatively prioritize the whole API.
  Removed routes need compatibility review, not new coverage on the candidate.

Changed operations appear first. Missing operation and authentication
coverage also count as high risk. `--check` exits 1 for any gap;
`--check-changed` exits 1 only for gaps on changed operations and requires a
baseline. Input and output errors exit 2. Without a gate the command exits
0 after reporting gaps. Use [traffic drift](gateway.md) and
[contract tests](contract-testing.md) separately to gate conformance;
coverage alone cannot establish that every exchange was correct.

## Generate a focused suite

`-o FILE` saves new Arazzo workflows using spec-derived inputs, not recorded
bodies or credential values. A `.json` extension selects JSON; otherwise the
output is YAML. Matching steps share a workflow ID. In addition to successful
requests, a required body can be omitted to exercise an explicitly declared
400 or 422 response. Such negative tests intentionally send invalid inputs;
do not enable request prevalidation for them.

For PUT, PATCH and DELETE, the generator requires a collection POST that
returns an identifier. It first creates a resource, then binds the path
parameter to that step's output rather than guessing an existing ID.

Where a trigger cannot be inferred, the gap remains manual. Examples include
credential provisioning, a resource that must already exist, and
server-specific error conditions. The generator never overwrites a file
and writes nothing if no steps can be generated. Both check modes are
read-only; generate the suite in a separate invocation.
