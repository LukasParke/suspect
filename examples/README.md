# Examples

Runnable OpenAPI, Arazzo, load-testing, and multi-language SDK generation
fixtures verified by `cargo xtask ci platform-smoke` and workspace tests.

| Example | Contents | Guide |
|---|---|---|
| [`contract-testing/`](contract-testing/README.md) | OpenAPI 3.1 Petstore spec + two-workflow Arazzo suite (`browse`, `lifecycle`) for mock gateway, live & offline cassette testing, `test stateful`, and `test fuzz` | [Contract testing guide](../docs/guide/contract-testing.md) |
| [`load/`](load/README.md) | OpenAPI 3.1 Petstore spec, three-workflow Arazzo suite (`sign-in`, `browse`, `create-and-cleanup`), CSV data file (`pets.csv`), and a six-phase load profile (`petstore.load.yaml`) with `smoke` environment and SLO gates | [Load testing guide](../docs/guide/load-testing.md) |
| [`sdk-demo.json`](sdk-demo.json) | Five-backend `suspect gen session` configuration (`typescript-http`, `python-http`, `go-http`, `rust-http`, `swift-http`) targeting `contract-testing/petstore.openapi.yaml` | [Incremental SDK generation](../docs/guide/sdk-incremental-generation.md) |

## Quick try (from repository root)

```console
# Check the Petstore contract
$ suspect check examples/contract-testing/petstore.openapi.yaml

# Preview multi-language SDK generation without writing files
# (emits the complete NDJSON `artifacts[]` preview; exits 1 with `status: "drift"` when `sdk-out` is absent on disk)
$ suspect gen session --config examples/sdk-demo.json --preview --format ndjson

# Write all five generated SDK packages under sdk-out/
$ suspect gen session --config examples/sdk-demo.json -o sdk-out

# Dry-run the load-testing schedule
$ suspect test load examples/load/petstore.load.yaml --dry-run
```
