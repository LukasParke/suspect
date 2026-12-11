# suspect-test

Arazzo 1.0/1.1 contract test planner, observable executor, coverage tracker,
stateful CRUD sequence generator, Arazzo suite synthesizer (`arazzo_gen`),
AsyncAPI file message broker, and phased open-loop load generator (`load`).

Compiles Arazzo workflows against `suspect-ir::IrSpec` snapshots, executes
steps with retries, `goto`s, sub-workflows, runtime expressions, and
`suspect-runtime` contract validation, replays recorded cassettes offline, and
emits text, NDJSON, JSON, JUnit XML, and OpenAPI coverage reports. See the
[contract testing guide](../../docs/guide/contract-testing.md) and
[load testing guide](../../docs/guide/load-testing.md).

Part of [suspect](https://github.com/LukasParke/suspect), an OpenAPI,
Arazzo, and Overlay toolchain. Most users want the `suspect` binary rather
than this crate; see the repository README for install instructions.

Licensed under either of MIT or Apache-2.0 at your option
([LICENSE-MIT](https://github.com/LukasParke/suspect/blob/main/LICENSE-MIT),
[LICENSE-APACHE](https://github.com/LukasParke/suspect/blob/main/LICENSE-APACHE)).
