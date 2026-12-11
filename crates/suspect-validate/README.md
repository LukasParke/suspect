# suspect-validate

Deterministic semantic validation battery for OpenAPI 3.0, 3.1, and 3.2
documents over `suspect-oas::OpenApi` views.

Checks operations, path templates and parameters, responses, security
requirements and schemes, servers, tags, schemas, examples, webhooks, and
document info, returning source-located `Diagnostic`s with stable codes and
remediation guidance sorted deterministically by `(doc, range, code)`. See the
[diagnostic codes reference](../../docs/reference/diagnostics.md).

Part of [suspect](https://github.com/LukasParke/suspect), an OpenAPI,
Arazzo, and Overlay toolchain. Most users want the `suspect` binary rather
than this crate; see the repository README for install instructions.

Licensed under either of MIT or Apache-2.0 at your option
([LICENSE-MIT](https://github.com/LukasParke/suspect/blob/main/LICENSE-MIT),
[LICENSE-APACHE](https://github.com/LukasParke/suspect/blob/main/LICENSE-APACHE)).
