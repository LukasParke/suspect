# Reduce and rerun failing fuzz cases

Save the first crash and first contract violation per operation during a
[fuzz run](contract-testing.md#tests-generated-from-the-description):

```console
$ suspect test fuzz api.yaml --base-url http://127.0.0.1:8080 \
    --regressions-out failures.json
```

Saving alone sends no extra requests. The run still exits `1` for a failure.
If nothing failed, no file is written. Suspect refuses to overwrite an existing
file. Capture works for ordinary mutants, protocol and negative-auth probes,
and evolved campaigns.

## Minimize against a disposable server

```console
$ suspect test fuzz api.yaml --base-url http://127.0.0.1:8080 \
    --filter createPet --regressions-out small.json --shrink --shrink-limit 16
```

**Shrinking retries requests against the live target**, including mutations
such as `POST` and `DELETE`. Use an isolated test service and disposable data.
The default budget is 32 extra test requests for the whole campaign;
`--shrink-limit` accepts 1 through 128. The original fuzz run's totals and
coverage exclude these attempts. Credential acquisition may also need HTTP.

After the campaign, Suspect tries deleting query parameters and headers,
shortening simple query values, removing the body, and simplifying JSON
properties, arrays, strings and numbers. It keeps an edit only if the same
failure recurs: another error status or another contract violation is not
enough. The search is deterministic for a given starting input and sequence
of replies. A budgeted result need not be globally minimal.

## Check a repair

```console
$ suspect test fuzz api.yaml --base-url http://127.0.0.1:8080 \
    --check-regressions small.json --junit out/regressions.xml
```

This is a **live** test, not cassette playback. It sends just the saved cases
and exits `1` for any current failure, even a different one. Use the original
`--conformance` and `--strict-format` settings. Supply current credentials
normally. Suspect records which schemes actually supplied credentials and
where they were injected, not the values. Rotated credentials are fine;
missing, failed or changed injection stops replay before any test request.
A `401` or `403` on an authenticated rerun is not proof of a fix. Negative-auth
cases still skip credential injection and expect rejection.

The `suspect.fuzz-regressions.v1` JSON file stores operation labels, mutation
recipes, the reduction steps and request fingerprints. It contains neither
the server URL nor captured request/response bytes or injected credentials.
Review operation names and path templates before sharing. Keep the source
description and generator version available: Suspect rebuilds every input
from the spec and verifies all fingerprints **before** sending any test.
An unknown operation, changed generated input, incompatible policy, or
malformed file is a usage error (exit `2`), not a passing check.
