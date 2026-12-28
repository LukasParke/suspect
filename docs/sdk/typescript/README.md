# TypeScript / JavaScript SDK backend

Generates a zero-runtime-dependency ESM package (`typescript-http`) with strict
`.d.ts` declarations, checked codecs, exact JSON numeric fidelity, directional
request/response views, TSDoc, and TypeDoc configuration targeting Node 22+ and
browsers.

## Generate

```sh
suspect gen sdk examples/contract-testing/petstore.openapi.yaml \
  --profile typescript-http \
  --package-name @example/petstore \
  --package-version 0.1.0 \
  -o generated
```

Output is rooted under `generated/typescript/` (`package.json`,
`tsconfig.json`, `typedoc.json`, ESM `exports` subpaths `/operations`,
`/models`, `/codecs`, `/json`, and `README.md`). TypeScript derives its import
identity from `--package-name` and rejects `--import-name`.

## Key capabilities

- **Client & free functions**: `createClient(options)` and tree-shakeable
  per-operation free functions ([ADR 0029](../../adr/0029-unused-operations-cost-zero-bytes.md)).
- **Directional views**: emits `Request` and `Response` codec views under
  `oas31-required-applicability-v1` when `readOnly`/`writeOnly` annotations are
  present.
- **Owned validation**: adopts v1, v2 scoped applicators, and v3 resources and
  dynamic references with exact decimal arithmetic.
- **Opt-in features**: `sdk_defaults` pagination and OAuth 2.0 lifecycles,
  `credential_env` creation-time snapshots (`createClient()` in Node and
  browser-safe fallback), typed SSE/JSON-lines streams, and incoming webhooks.

See the [SDK generation guide](../../guide/sdk-generation.md) for shared
defaults and [SDK capabilities](../../reference/sdk-capabilities.md) to compare
backends.

## Start-up

Importing the package builds no operation, codec or validator. Schema nodes and model
conversions are constants of JSON text, and `readNodes` and `readSymbols` parse one when a
call first needs it. Each operation's descriptor and protocol data are built on its first
call. A bundler still drops what the imported operations don't use.

## Deep-dive notes

- [http](http.md): TypeScript HTTP planning and runtime
- [protocol](protocol.md): TypeScript / JavaScript HTTP protocol adapter
- [model-plan](model-plan.md): TypeScript model planning
- [codecs](codecs.md): Generated TypeScript model codecs
- [json](json.md): Generated TypeScript exact JSON runtime
- [directional](directional.md): Canonical TypeScript directional codec views
- [validation-v2](validation-v2.md): TypeScript scoped validation: v2 native adoption
- [validation-v3](validation-v3.md): TypeScript resources and dynamic references: v3 native adoption
- [credential-env](credential-env.md): TypeScript runtime environment credentials — v1
