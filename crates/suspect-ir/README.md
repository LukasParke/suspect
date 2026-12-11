# suspect-ir

Normalized, indexed intermediate representations shared across generation,
testing, the gateway, and the language server:

- **`IrSpec`**: owned snapshot of an OpenAPI 3.x document and its resolved
  `$ref` closure (operations indexed by `operationId` and `(method, path)`,
  component schemas as plain JSON, schema dependency graph, deterministic
  schema-aware `faker`).
- **`contract::Contract`**: lossless, source-addressed view retaining exact
  URIs, pointers, dialects, and OpenAPI 3.1/3.2 HTTP semantics for SDK codegen
  ([ADR 0008](../../docs/adr/0008-sdks-generate-from-the-source-addressed-contract.md),
  [OpenAPI 3.2 HTTP Contract](../../docs/design/oas32-contract.md)).

Part of [suspect](https://github.com/LukasParke/suspect), an OpenAPI,
Arazzo, and Overlay toolchain. Most users want the `suspect` binary rather
than this crate; see the repository README for install instructions.

Licensed under either of MIT or Apache-2.0 at your option
([LICENSE-MIT](https://github.com/LukasParke/suspect/blob/main/LICENSE-MIT),
[LICENSE-APACHE](https://github.com/LukasParke/suspect/blob/main/LICENSE-APACHE)).
