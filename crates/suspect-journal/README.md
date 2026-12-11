# suspect-journal

Structured JSONL journals, credential redaction, the Suspect Cassette (`.scj`)
traffic recording format, and causal failure tracing (`causal::trace_failure`,
backing `suspect why`).

Every exchange observed by the gateway, test executor, or CLI passes through
`Redactor` before reaching disk so authorization headers and sensitive JSON
fields are stripped automatically. Cassettes are append-only, SHA-256 hashed,
and git-diffable. See the
[exit codes and formats reference](../../docs/reference/formats.md#suspect-cassette-scj).

Part of [suspect](https://github.com/LukasParke/suspect), an OpenAPI,
Arazzo, and Overlay toolchain. Most users want the `suspect` binary rather
than this crate; see the repository README for install instructions.

Licensed under either of MIT or Apache-2.0 at your option
([LICENSE-MIT](https://github.com/LukasParke/suspect/blob/main/LICENSE-MIT),
[LICENSE-APACHE](https://github.com/LukasParke/suspect/blob/main/LICENSE-APACHE)).
