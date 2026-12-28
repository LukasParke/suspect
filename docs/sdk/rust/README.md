# Rust SDK backend

Generates a Cargo crate (`rust-http`, MSRV `1.88`) with dependency-free exact
models and codecs, feature-gated async HTTP transport (`http` for custom
transports, `reqwest-rustls` for the bundled client), optional `serde_json`
interoperability, Rustdoc, and executable doctests.

## Generate

```sh
suspect gen sdk examples/contract-testing/petstore.openapi.yaml \
  --profile rust-http \
  --package-name example-petstore-sdk \
  --package-version 0.1.0 \
  -o generated
```

Output is rooted under `generated/rust/` (`Cargo.toml`, `src/`, `README.md`, and
`http-manifest.json`). The crate can't be published until the configuration has
a [`publication`](../../guide/sdk-release-checklist.md#publication-what-registries-show). Rust derives the
crate import identifier from `--package-name` and rejects `--import-name`.

## Key capabilities

- **No Serde derives on models**: models validate and serialize exclusively
  through exact checked codecs ([ADR 0018](../../adr/0018-no-serde-derives-in-generated-rust.md)),
  with an opt-in `serde` codec bridge ([serde](serde.md)).
- **Feature-gated footprint**: default models/codecs compile without HTTP
  dependencies; enable `http` for custom transports or `reqwest-rustls` for
  ready-to-use TLS HTTP.
- **Owned validation**: adopts v1, v2 scoped applicators, and v3 resources and
  dynamic references with exact `JsonInteger` / `JsonNumber` and `Nullable` /
  `Presence` types.
- **Opt-in features**: `sdk_defaults` pagination and OAuth 2.0 lifecycles,
  `Client::from_env()` / `Client::with_transport_from_env(T)` /
  `Credentials::from_env()`, typed SSE/JSON-lines streams, and incoming
  webhooks.

See the [SDK generation guide](../../guide/sdk-generation.md) for shared
defaults and [SDK capabilities](../../reference/sdk-capabilities.md) to compare
backends.

## Deep-dive notes

- [http](http.md): Canonical Rust HTTP packages
- [protocol](protocol.md): Expanded Rust HTTP protocol SDK
- [model-plan](model-plan.md): Canonical Rust model planning
- [json](json.md): Exact JSON for generated Rust SDKs
- [serde](serde.md): Rust SDK: optional serde-json interoperability profile
- [validation-v2](validation-v2.md): Rust scoped-applicator validation v2
- [resources](resources.md): Rust physical resources and checked dynamic validation v3
- [credential-env](credential-env.md): Rust runtime environment credentials — v1
