# suspect-check

The shared check pass and rule registry for the suspect toolchain. It runs
every built-in check (syntax, validation, Swagger 2.0, linting, Arazzo,
Overlay, load profiles, Markdown, vendor extensions, configuration, TypeScript
rules, and SDK readiness) under one policy and feeds both the CLI and the
language server.

Part of [suspect](https://github.com/LukasParke/suspect), an OpenAPI,
Arazzo, and Overlay toolchain. Most users want the `suspect` binary rather
than this crate; see the repository README for install instructions.

Licensed under either of MIT or Apache-2.0 at your option
([LICENSE-MIT](https://github.com/LukasParke/suspect/blob/main/LICENSE-MIT),
[LICENSE-APACHE](https://github.com/LukasParke/suspect/blob/main/LICENSE-APACHE)).
