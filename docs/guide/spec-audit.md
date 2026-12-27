# Auditing a spec against real traffic

Generated types are only as good as the spec. `suspect traffic audit` checks
every response field a spec declares against recorded responses, and suggests
corrections for the ones the API contradicts.

```console
$ suspect traffic gateway api.yaml -p 9000 --mode record --upstream http://staging:80 --cassette rec.scj
# use the API through http://127.0.0.1:9000, then stop the gateway
$ suspect traffic audit api.yaml rec.scj --suggest fix.yaml
```

Pass several cassettes to combine their evidence. Record varied data: a field
that nothing exercised is reported as unseen, not as correct.

## What it reports

```text
Audited 5 responses from 1 of 2 operations against api.yaml
Fields: 20 declared, 19 seen (95%), 2 described (10%)

Contradictions (2)

  api.yaml:47:24
  Metadata.hidden declared boolean, but was integer in 50 of 50 values
    first seen: GET /items at MediaContainer.Metadata[0].hidden
    Declare it as integer.

  api.yaml:67:22
  Stream.key required, but missing in 100 of 150 objects; always there when `streamType` is `3`, never when it is `1` or `2`
    first seen: GET /items at MediaContainer.Metadata[0].Stream[0]
    Split the schema by `streamType` and keep the field required where it always appears.
```

| Finding | Meaning | Fails `--check` |
|---|---|---|
| `required-missing` | A required field was absent | yes |
| `wrong-type` | A value had a type the schema does not admit | yes |
| `unlisted-value` | A value is not in the `enum` | yes |
| `broken-rule` | A value breaks a `pattern`, length or range | yes |
| `forbidden-field` | A field was sent despite `additionalProperties: false` | yes |
| `undocumented-field` | A field was sent that the spec does not describe | no |

The report also lists optional fields that were present every time. They may
deserve to be required, but traffic alone cannot prove a guarantee.

`--check` also fails when no response could be audited, so an empty recording
is not a pass.

## Keep required meaningful

When a required field is missing, the audit looks for a reason before it
suggests making the field optional: the value of another field, where the
object is used, which operation returned it, or whether another field is
present. If one of those explains the gap, the finding says so and leaves the
change to you. Two precise schemas tell a caller more than one loose schema.

Types are treated the same way. When a single operation always sends another
type, the finding names that operation, and a rare odd value never widens the
schema.

## Applying corrections

`--suggest` writes an [OpenAPI Overlay](authoring-and-transforms.md). Every
action states its evidence:

```yaml
- target: "$.components.schemas.Metadata.required[?@ == 'rating']"
  description: Metadata.rating required, but missing in 12 of 50 objects.
  remove: true
```

Review it, delete what the server should fix instead, then apply it and audit
again:

```console
$ suspect overlay apply fix.yaml api.yaml -o api.yaml
$ suspect traffic audit api.yaml rec.scj --check
```

`--min-samples` (default 20) sets how many objects a pattern must be seen in
before a loosening is suggested. The overlay covers the entry document;
findings in other files are reported with their location.

## Privacy

Reports hold field names, types and counts. The one exception is
`unlisted-value`, which has to name the values. Review those before sharing a
report. Values the gateway redacted are ignored. The cassette itself holds
whole responses; see [redaction](gateway.md#journals-and-redaction).
