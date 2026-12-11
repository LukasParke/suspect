# suspect-gen

Template-driven code and documentation generator powered by `minijinja`.

Provides `MinijinjaEngine`, `FilterRegistry` (case conversion, TypeScript/Rust
type and identifier mapping, schema example synthesis, Mermaid `$ref` graphs),
manifest orchestration (`gen.yaml`, `gen.json`, `gen.toml`), preservation of
hand-written `suspect:begin:user-code` / `suspect:end:user-code` regions,
ownership-aware output through `suspect-artifact`, and the built-in `docs-md`
starter preset. See the
[documentation generation guide](../../docs/guide/docs-generation.md).

Part of [suspect](https://github.com/LukasParke/suspect), an OpenAPI,
Arazzo, and Overlay toolchain. Most users want the `suspect` binary rather
than this crate; see the repository README for install instructions.

Licensed under either of MIT or Apache-2.0 at your option
([LICENSE-MIT](https://github.com/LukasParke/suspect/blob/main/LICENSE-MIT),
[LICENSE-APACHE](https://github.com/LukasParke/suspect/blob/main/LICENSE-APACHE)).
