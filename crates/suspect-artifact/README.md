# suspect-artifact

Confined, deterministic generated-artifact writer for the suspect toolchain.

Plans every generated file before touching disk, performs atomic replacements
through `cap-std` confined directory handles (rejecting path traversal and
symlink escapes), skips unchanged files, and tracks logical file ownership
through `.suspect-artifacts.json` so obsolete generated files can be pruned
safely and independent generators cannot overwrite each other's outputs. See
[generated artifact ownership](../../docs/reference/artifact-ownership.md).

Part of [suspect](https://github.com/LukasParke/suspect), an OpenAPI,
Arazzo, and Overlay toolchain. Most users want the `suspect` binary rather
than this crate; see the repository README for install instructions.

Licensed under either of MIT or Apache-2.0 at your option
([LICENSE-MIT](https://github.com/LukasParke/suspect/blob/main/LICENSE-MIT),
[LICENSE-APACHE](https://github.com/LukasParke/suspect/blob/main/LICENSE-APACHE)).
