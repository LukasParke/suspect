# suspect-lsp

LSP 3.17 language server (`suspect lsp`) built on `tower-lsp` over stdio for
OpenAPI (3.0, 3.1, 3.2, and Swagger 2.0), Arazzo 1.0/1.1, Overlay 1.0/1.1,
load profiles (`*.load.yaml`), and `.suspect.yaml` / `suspect.project.json`
configuration files.

Provides incremental tree-sitter reparsing, shared `suspect-check` pull and
push diagnostics, cross-file `$ref` navigation and workspace rename, hover,
completion, quick fixes and `source.fixAll.suspect`, canonical formatting,
semantic Markdown tokens, inlay hints, code lenses, call and type hierarchies,
and custom `suspect/*` requests for VS Code, Zed, Neovim, Helix, and Emacs.
See the [editors guide](../../docs/guide/editors.md) and
[LSP feature matrix](../../docs/reference/lsp-features.md).

Part of [suspect](https://github.com/LukasParke/suspect), an OpenAPI,
Arazzo, and Overlay toolchain. Most users want the `suspect` binary rather
than this crate; see the repository README for install instructions.

Licensed under either of MIT or Apache-2.0 at your option
([LICENSE-MIT](https://github.com/LukasParke/suspect/blob/main/LICENSE-MIT),
[LICENSE-APACHE](https://github.com/LukasParke/suspect/blob/main/LICENSE-APACHE)).
