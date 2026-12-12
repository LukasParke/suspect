# Executable compatibility proofs

Use `suspect review` to find a concrete example of a contract change an
existing client cannot tolerate. Neither searching for examples nor checking
saved examples starts a server or sends HTTP requests.

```console
$ suspect review old/openapi.yaml new/openapi.yaml --regressions-out orders.cases.json
$ suspect review old/openapi.yaml new/openapi.yaml --check-regressions orders.cases.json
```

For example, if a `POST /orders` request now requires `currency`, a request
such as `{"amount":1}` may pass the original contract but fail the new one.
If the server can now reply with `{"state":"refunded"}`, the same client's
original response enum might reject it. The directions are opposite:

| Example | Must pass | Must fail |
|---|---|---|
| Request an existing client could send | Old contract | New contract |
| Response the updated server could send | New contract | Old contract |

Both checks use the shared contract runtime. A historical response that
no longer matches the new spec is useful [traffic evidence](diff-and-evolution.md),
but does **not** prove that a new response would break an old client.

## Evidence and limits

Pass `--cassette recordings.scj` to prioritize recorded requests. An
`observed` proof includes the recording number. Suspect regenerates parameter
values and JSON scalars from the spec, retaining declared fields present in
the recording and matching declared enum values. It verifies the sanitized
example again and requires the same rejection. It does not copy recorded
URLs, original headers, or arbitrary recorded values into the case file.
Redacted data that prevents the request check is not treated as proof.
Inspect fixtures before sharing: contract names and literal values from
the specification can themselves be sensitive.

The deterministic search also tries `synthesized` examples, including
missing required properties, changed enum members, numeric and length
bounds, and status codes. Each JSON simplification must preserve the
rejection while the opposite side still accepts it. The search is bounded,
not exhaustive: it targets matching operations and JSON bodies, and returns
at most one witness per direction per operation. It can miss complex
compositions, serialization rules and large or recursive values. **No
counterexample found does not mean compatible.** Use the review's static
findings and SDK compatibility analysis as well.

## Keeping a regression fixture

`--regressions-out` creates a new JSON file with format
`suspect.regressions.v1`. It never replaces an existing file. Each case
contains a method, path and any query, headers or JSON body. A status marks
a response. An absent body is distinct from a JSON `null` body.

Keep the original baseline when checking a saved file. A request case
clears once the candidate accepts the request; a response case clears once
the candidate no longer admits that response. Checks return the cases still
failing, marked `regression`. A malformed or empty suite, an unavailable
operation, unresolved validation, or a baseline that no longer satisfies
the original premise is an error, not a passing regression test.
