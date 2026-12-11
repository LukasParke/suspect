# suspect-codegen

Canonical OpenAPI SDK compiler and application generator built over the
source-addressed `suspect-ir::contract::Contract`.

Compiles shared HTTP protocol plans, native models, checked codecs, owned
validation programs (v1/v2/v3), pagination, OAuth 2.0 lifecycles, typed SSE
and JSON-lines streams, incoming webhooks, opt-in environment credentials,
schema-validated examples, and native documentation across twelve SDK backends
(**TypeScript/JavaScript, Python, Go, Rust, Swift, Java, Kotlin, C#, Ruby,
PHP, Dart, and C++**) plus Terraform providers, Go/Cobra CLIs, TypeScript
stdio MCP servers, incremental sessions, admission pre-flight, and
compatibility reports (`diff sdk`).

See the [SDK generation guide](../../docs/guide/sdk-generation.md),
[SDK capabilities](../../docs/reference/sdk-capabilities.md),
[generated-SDK feature matrix](../../docs/reference/sdk-features.md), and
[application targets guide](../../docs/guide/application-targets.md).

Part of [suspect](https://github.com/LukasParke/suspect), an OpenAPI,
Arazzo, and Overlay toolchain. Most users want the `suspect` binary rather
than this crate; see the repository README for install instructions.

Licensed under either of MIT or Apache-2.0 at your option
([LICENSE-MIT](https://github.com/LukasParke/suspect/blob/main/LICENSE-MIT),
[LICENSE-APACHE](https://github.com/LukasParke/suspect/blob/main/LICENSE-APACHE)).
