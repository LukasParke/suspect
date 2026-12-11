# suspect-runtime

The shared contract compliance runtime used by every suspect surface that
judges HTTP requests and responses against an OpenAPI description: the Arazzo
test executor, stateful runner, fuzzer, enforcing mock/validating gateway,
traffic drift checker, and `diff impact` analyzer.

Evaluates declared status codes (exact, `4XX` ranges, `default`), required and
typed headers, media types, JSON and form-urlencoded body schemas in the
document's OpenAPI dialect (`Dialect`) and request/response direction
(`Direction`), under configurable `Conformance` (`Strict`, `Schema`, `Off`).
See [ADR 0004](../../docs/adr/0004-one-contract-runtime.md),
[ADR 0036](../../docs/adr/0036-undeclared-replies-fail-contract-tests.md), and
[ADR 0037](../../docs/adr/0037-openapi-30-schemas-are-normalized-for-conformance.md).

Part of [suspect](https://github.com/LukasParke/suspect), an OpenAPI,
Arazzo, and Overlay toolchain. Most users want the `suspect` binary rather
than this crate; see the repository README for install instructions.

Licensed under either of MIT or Apache-2.0 at your option
([LICENSE-MIT](https://github.com/LukasParke/suspect/blob/main/LICENSE-MIT),
[LICENSE-APACHE](https://github.com/LukasParke/suspect/blob/main/LICENSE-APACHE)).
