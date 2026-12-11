# suspect-lint

Spectral-compatible linting engine and built-in rule packs for OpenAPI,
Swagger 2.0, Arazzo 1.0/1.1, Overlay 1.0/1.1, security, and embedded Markdown.

Compiles ruleset documents directly from `suspect-low` (no serde layer),
evaluates RFC 9535 JSONPath selectors via `suspect-jsonpath`, and ships fast
native rule packs alongside custom Spectral `then` functions. See the
[linting guide](../../docs/guide/linting.md) and
[custom rules guide](../../docs/guide/custom-rules.md).

Part of [suspect](https://github.com/LukasParke/suspect), an OpenAPI,
Arazzo, and Overlay toolchain. Most users want the `suspect` binary rather
than this crate; see the repository README for install instructions.

Licensed under either of MIT or Apache-2.0 at your option
([LICENSE-MIT](https://github.com/LukasParke/suspect/blob/main/LICENSE-MIT),
[LICENSE-APACHE](https://github.com/LukasParke/suspect/blob/main/LICENSE-APACHE)).
