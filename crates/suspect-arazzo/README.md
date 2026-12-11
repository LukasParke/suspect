# suspect-arazzo

Arazzo 1.0 and 1.1 document models, full runtime-expression grammar
(`$url`, `$method`, `$statusCode`, `$request.*`, `$response.*`, `$message.*`,
`$inputs.*`, `$outputs.*`, `$steps.*`, `$workflows.*`, `$components.*`,
`$sourceDescriptions.*`, and embedded `{...}` interpolation), AsyncAPI
channel/message parsing for Arazzo 1.1 message steps, and structural /
cross-reference validation.

Workflow execution lives in [`suspect-test`](../suspect-test/README.md); this
crate stays pure over `suspect-low` nodes and caller-supplied
`RuntimeContext` implementations. See the
[Arazzo and runtime expressions reference](../../docs/reference/arazzo-and-expressions.md).

Part of [suspect](https://github.com/LukasParke/suspect), an OpenAPI,
Arazzo, and Overlay toolchain. Most users want the `suspect` binary rather
than this crate; see the repository README for install instructions.

Licensed under either of MIT or Apache-2.0 at your option
([LICENSE-MIT](https://github.com/LukasParke/suspect/blob/main/LICENSE-MIT),
[LICENSE-APACHE](https://github.com/LukasParke/suspect/blob/main/LICENSE-APACHE)).
