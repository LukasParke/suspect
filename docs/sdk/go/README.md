# Go SDK backend

Generates a zero-external-dependency Go 1.23+ module (`go-http`) over standard
`net/http`, with typed per-status responses, exact JSON codecs, Go doc comments,
and Sphinx reference documentation ([ADR 0031](../../adr/0031-go-docs-use-sphinx-over-go-doc.md)).
The Go SDK also serves as the foundation for generated Terraform providers
([ADR 0032](../../adr/0032-terraform-provider-over-the-go-sdk.md)) and Go/Cobra
APIs (`suspect gen cli`).

## Generate

```sh
suspect gen sdk examples/contract-testing/petstore.openapi.yaml \
  --profile go-http \
  --package-name example.com/petstore-sdk \
  --package-version 0.1.0 \
  -o generated
```

Output is rooted under `generated/go/` (`go.mod`, package `sdk`, typed models,
codecs, `Client` / `Doer`, Sphinx `docs/`, and `examples/validated/main.go`).
`--package-name` sets the Go module path; `--import-name` is rejected because
the generated Go package name is always `sdk`.

## Key capabilities

- **Context-first stdlib transport**: every operation takes `context.Context`
  first and calls through a `Doer` interface (`*http.Client` satisfies it) with
  bounded response reads and no hidden proxy or redirect magic.
- **Explicit presence & exact numbers**: `Optional`, `Nullable`, and `Presence`
  model distinctions plus exact JSON numeric tokens.
- **Owned validation**: adopts v1, v2 scoped applicators, and v3 resources and
  dynamic references; verified on Go 1.23 and 1.27.
- **Opt-in features**: `sdk_defaults` pagination and OAuth 2.0 lifecycles,
  `NewClientFromEnv(options...)` creation-time snapshots, typed SSE/JSON-lines
  streams, and incoming webhooks.

See the [SDK generation guide](../../guide/sdk-generation.md) for shared
defaults and [SDK capabilities](../../reference/sdk-capabilities.md) to compare
backends.

## Deep-dive notes

- [http](http.md): Go HTTP SDK
- [protocol](protocol.md): Go shared HTTP protocol adoption
- [model-plan](model-plan.md): Go model foundation
- [codecs](codecs.md): Source-bound Go codecs
- [json](json.md): Go exact JSON runtime
- [validation](validation.md): Go portable validation
- [schema-v2](schema-v2.md): Go scoped schema-v2 adoption
- [schema-v3](schema-v3.md): Go resource/dynamic schema-v3 adoption
- [credential-env](credential-env.md): Go runtime environment credentials — v1
