# suspect-rules

Host runtime for TypeScript/JavaScript custom lint rules executed in a
long-lived Bun sidecar worker (`rules-runtime/`).

Discovers rule modules under configured `rules.roots`, evaluates each rule's
`given` selector natively on `suspect-low::LowDoc`, transmits only matched
nodes over NDJSON, enforces per-document deadlines with kill-and-restart
recovery, jails `readWorkspaceFile` calls inside the workspace root, and maps
reported findings back to lossless CST byte spans. See the
[custom rules guide](../../docs/guide/custom-rules.md),
[TS rule runtime design](../../docs/design/ts-rule-runtime.md), and
[ADR 0005](../../docs/adr/0005-custom-rules-in-a-bun-sidecar.md).

Part of [suspect](https://github.com/LukasParke/suspect), an OpenAPI,
Arazzo, and Overlay toolchain. Most users want the `suspect` binary rather
than this crate; see the repository README for install instructions.

Licensed under either of MIT or Apache-2.0 at your option
([LICENSE-MIT](https://github.com/LukasParke/suspect/blob/main/LICENSE-MIT),
[LICENSE-APACHE](https://github.com/LukasParke/suspect/blob/main/LICENSE-APACHE)).
