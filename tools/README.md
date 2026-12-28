# Verification and performance tools (`tools/`)

Scripts supporting native SDK acceptance suites, cost measurement, incremental
session benchmarking, and Terraform provider verification. See also
[CONTRIBUTING.md](../CONTRIBUTING.md) and the
[developer tools reference](../docs/reference/developer-tools.md).

## `native-setup.sh`

Provisions the pinned per-backend tool directories under `target/` (TypeScript
compilers/bundlers/doc tools, Python virtualenvs, etc.) expected by opt-in
`#[ignore]` native SDK tests (`cargo test -p suspect-codegen -- --ignored`).
Idempotent; invoked by `.github/workflows/native-evidence.yml`.

```sh
tools/native-setup.sh all
tools/native-setup.sh typescript python go
```

Supported arguments: `typescript`, `python`, `go`, `ruby`, `php`, `cpp`,
`rust`, or `all`. Host language toolchains themselves are located by
`crates/suspect-codegen/src/toolchain.rs` (overridable via `SUSPECT_*_BIN`).

## `native-verdict.sh`

Decides whether a native run is good, from the output of `cargo test`. Tests
that need the private OpenRouter checkout and didn't get it are listed as not
run. Any other failure fails the run.

## `sdk-native-costs/`

Collects and verifies native SDK compile, bundle, and runtime cost metrics
across all twelve generated language drivers (`drivers/*.in`) for
`cargo xtask verify-sdk`.

- `run.py` — main runner collecting or verifying cost evidence
- `bindings.py`, `inputs.py`, `native.py`, `evidence.py` — driver execution,
  input hashing, and schema validation
- `test_evidence.py` — unit tests for evidence validation

## `sdk-session-perf/`

Builds, freezes, calibrates, compares, and diagnoses incremental SDK session
latency benchmarks (see
[docs/design/sdk-session-performance.md](../docs/design/sdk-session-performance.md)):

- `run.py` — collect attributable raw benchmark samples
- `calibrate.py` — calibrate host runner profiles (`runner.example.json`,
  `runners/`)
- `compare.py` — compare candidate vs baseline session samples
- `accept.py` — evaluate samples against `policy-v1.json` / `policy-v2.json`
- `diagnose.py` — drill into latency regressions
- `test_*.py` — Python unit tests for each stage

## `sdk-terraform-*.py`

Strict local Terraform provider verification scripts invoked by the maintained
Rust native test selector over freshly emitted provider + Go SDK bytes (no
network calls, registry publishing, or global Terraform mutations):

- `sdk-terraform-acceptance.py` — full local Terraform lifecycle acceptance
- `sdk-terraform-errors.py` — SDK API-error ownership proof against exact SDK
  ZIP bytes
- `sdk-terraform-modules.py` — checksummed Go SDK module lookup and ambiguity
  oracle (`separate`, `sibling`, `nested`, `collision`)
- `sdk-terraform-variants.py` — supplemental native variant controls
