# Shared test fixtures (`tests-fixtures/`)

Repository-level fixture suites shared across Rust integration tests and the
Bun TypeScript rules runtime (`rules-runtime/`).

## `rules-ts/`

Fixtures exercised by `suspect-rules` and `suspect-cli` integration tests for
TypeScript custom rules:

- `openapi-basic.yaml`, `openapi-dup-ids.yaml` — minimal OpenAPI 3.x targets
  for point and walk rules.
- `.rules-it/` — isolated rule-root directories testing rule discovery
  (`discover/`), point rules (`point/`), walk rules (`walk/`), target filtering
  (`targets/`), worker hot reload (`reload/`), exception handling (`throw/`),
  and deadline kill-and-restart recovery (`hang/`).

See [docs/guide/custom-rules.md](../docs/guide/custom-rules.md) and
[docs/design/ts-rule-runtime.md](../docs/design/ts-rule-runtime.md).
