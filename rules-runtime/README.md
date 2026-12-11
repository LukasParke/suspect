# `@suspect/rules-sdk` (`rules-runtime`)

TypeScript SDK, testing harness, and Bun sidecar worker for custom `suspect`
lint rules.

Full authoring guide: [docs/guide/custom-rules.md](../docs/guide/custom-rules.md)
· Architecture: [docs/design/ts-rule-runtime.md](../docs/design/ts-rule-runtime.md)
· Decision record: [ADR 0005](../docs/adr/0005-custom-rules-in-a-bun-sidecar.md).

## Package layout

| File | Purpose |
|---|---|
| `src/sdk.ts` | Public rule-author surface (`@suspect/rules-sdk`): `defineRule`, selector DSL (`r`), `RuleContext`, `WalkVisitors`, and mirrored leaf functions |
| `src/nodes.ts` | Typed wrappers (`OperationNode`, `PathItemNode`, `ParameterNode`, `ResponseNode`, `SchemaNode`, `FactRouteNode`, `FactResponseNode`) carrying RFC 6901 pointers and CST spans |
| `src/functions.ts` | Pure leaf helpers (`casing`, `defined`, `truthy`, `lengthBetween`, `matches`, `isDateTime`, `enumValues`) mirrored in `suspect-rules::mirrors` |
| `src/testing.ts` | In-process `testRule` harness (`@suspect/rules-sdk/testing`) for `bun test` |
| `src/protocol.ts` | NDJSON host/worker wire protocol types (`FixIntent`, `TargetKind`, frames) |
| `src/worker.ts` | Long-lived Bun sidecar spawned by `suspect-rules` |
| `conformance/cases.json` | Shared conformance suite verifying identical leaf-function behavior between Rust and TypeScript |

## Running tests

Requires [Bun](https://bun.sh):

```sh
cd rules-runtime
bun test
```

CI runs this suite via `cargo xtask ci rules-runtime` and validates the Rust
mirror side in `cargo test -p suspect-rules`.

## Scaffolding and running rules in a workspace

```console
$ suspect rules new my-rule         # creates .suspect/rules/my-rule.ts
$ suspect rules check openapi.yaml  # evaluates rules on Bun
$ suspect rules bench openapi.yaml  # measures cold start and warm latency
```

Enable `rules.enabled: true` in `.suspect.yaml` so `suspect check`,
`suspect lint`, `suspect ci`, and `suspect lsp` run workspace TypeScript rules
automatically.

## License

Licensed under either of [Apache License, Version 2.0](../LICENSE-APACHE) or
[MIT](../LICENSE-MIT), at your option.
