# SDK interpretation profiles

Ordinary OpenAPI semantics are the default. The CLI, generation sessions,
editor previews, and compatibility reports share `GenerationOptions`
([ADR 0012](../adr/0012-dialect-quirks-need-a-compatibility-profile.md)).
Package identity remains in `TargetConfig`; it never selects API semantics.

See [SDK capabilities](../reference/sdk-capabilities.md#interpretation-profiles)
for the complete list of supported profiles (`legacy-binary-string-v1`,
`oas30-nullable-in-3.1-v1`, `colon-path-parameters-v1`,
`schemaless-stream-events-v1`, and `all-of-scoped-mode-v1`).

## Example: `legacy-binary-string-v1`

`legacy-binary-string-v1` interprets an OpenAPI 3.1/3.2
`{ "type": "string", "format": "binary" }` declaration as raw bytes **only in
binary media or binary part contexts**. Standard 3.1/3.2 generation refuses that
interpretation unless requested explicitly.

JSON media keep their string models and codecs. The profile adds no JSON null
placeholder, base64 conversion, streaming convention, request flag, retry,
pagination, or authentication behavior, and never rewrites the input document.
OpenAPI 3.0's own binary rules remain standard dialect semantics.

```sh
suspect gen sdk openapi.yaml \
  --profile go-http \
  --operation-id downloadFile \
  --package-name example.com/acme-sdk --package-version 0.1.0 \
  --compatibility-profile legacy-binary-string-v1 \
  --output generated
```

The repeatable CLI flag uses a closed, versioned enum. Unsupported names fail
configuration before emission. `suspect gen profiles --format json` lists
available `compatibilityProfiles` separately from native backend profiles.
Discovery does not activate them.

## Sessions and libraries

Add a top-level `compatibility_profiles` field to a session configuration:

```json
{
  "spec": "openapi.yaml",
  "operation_ids": ["downloadFile"],
  "compatibility_profiles": ["legacy-binary-string-v1"],
  "targets": [{
    "backend": "go-http",
    "package_name": "example.com/acme-sdk",
    "package_version": "0.1.0"
  }]
}
```

Omitting `compatibility_profiles` means an empty set. The same configuration is
used for finite generation, watch, check, preview and pinned offline inputs.
Interpretation participates in both revision and per-target cache keys. Changing
it reuses the immutable Contract but replans the affected targets. Removing an
opt-in cannot reuse an incompatible admitted package. Cached reverts retain the
original revision and artifacts.

Library entry points:

- `backend::generate_with_options(contract, selected, target, options)`;
- `SessionConfig::generation`;
- `compatibility::snapshot_with_options(...)` and `compare_with_options(...)`.

Existing generation/snapshot/compare wrappers use empty options. Canonical
TypeScript generation selects the verified `HttpConfig::expanded()` capability
profile; this is independent of optional interpretation. The language-library
`HttpConfig::default()` retains its explicit strict admission profile.

## Compatibility and verification

Reports retain each side's options. A profile transition produces explicit
`wire-interpretation-profile-changed` and
`native-interpretation-profile-changed` unknowns, even when a JSON operation
has identical native types. Source equality alone does not prove equivalent
interpretation. Comparing the same admitted profile preserves normal wire and
native comparison behavior.

Tests in `suspect-codegen` (`shared`) and `suspect-cli` verify admission,
JSON-versus-byte bindings, cache invalidation, unchanged reuse, opt-in removal,
profile transitions, closed configuration names, read-only session previews,
and unnamed operations across all twelve backends.
