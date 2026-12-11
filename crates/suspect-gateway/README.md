# suspect-gateway

HTTP contract gateway built on `axum` serving one spec-driven router in six
modes (`mock`, `scenario`, `proxy`, `validate`, `record`, and `replay`), plus
deterministic hash-based fault injection, structured traffic journaling,
credential redaction, and the live `ContractBridge` spec/traffic watcher.

Uses `suspect-runtime` for request and response conformance checks so
`validate` and `--enforce` mock rejections match `suspect test run` identically.
See the [gateway guide](../../docs/guide/gateway.md).

Part of [suspect](https://github.com/LukasParke/suspect), an OpenAPI,
Arazzo, and Overlay toolchain. Most users want the `suspect` binary rather
than this crate; see the repository README for install instructions.

Licensed under either of MIT or Apache-2.0 at your option
([LICENSE-MIT](https://github.com/LukasParke/suspect/blob/main/LICENSE-MIT),
[LICENSE-APACHE](https://github.com/LukasParke/suspect/blob/main/LICENSE-APACHE)).
