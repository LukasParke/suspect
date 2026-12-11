# suspect-config

Single configuration schema, discovery, JSON Schema emitter, and precedence
resolver for the entire suspect toolchain (`default < .suspect.yaml < env <
editor = flag`).

Defines every key in `.suspect.yaml` and `suspect.project.json` in one table
(`schema::SETTINGS`), tracks exact per-key origin for `suspect config --explain`
and the editor's **Explain Configuration** command, and generates the checked-in
JSON Schemas under `editors/vscode/schemas/`. See the
[configuration reference](../../docs/reference/config.md) and
[ADR 0003](../../docs/adr/0003-one-configuration-schema.md).

Part of [suspect](https://github.com/LukasParke/suspect), an OpenAPI,
Arazzo, and Overlay toolchain. Most users want the `suspect` binary rather
than this crate; see the repository README for install instructions.

Licensed under either of MIT or Apache-2.0 at your option
([LICENSE-MIT](https://github.com/LukasParke/suspect/blob/main/LICENSE-MIT),
[LICENSE-APACHE](https://github.com/LukasParke/suspect/blob/main/LICENSE-APACHE)).
