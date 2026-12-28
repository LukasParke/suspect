# Architecture decision records

Architectural decisions are recorded in the minimal Matt Pocock ADR style.

## When to write an ADR

Write an ADR only when **all three** hold:

1. The decision is hard to reverse.
2. It would surprise a future reader without context.
3. It came from a real trade-off between alternatives.

Qualifying decisions: architectural shape, integration boundaries, technology
choices with lock-in, scope/boundary decisions, deliberate deviations from the
obvious path, constraints not visible in code, and non-obvious rejected
alternatives. Routine implementation details, plans, and status logs do not
belong here.

## Format

- **File**: `docs/adr/NNNN-slug.md` (highest existing number + 1; run
  `cargo xtask adr <slug>` to scaffold the next file).
- **Body**: a short `# Title` plus one to three sentences covering the context,
  the decision, and why. A single paragraph is enough.
- **Optional sections**: add `## Considered Options` or `## Consequences` only
  when rejected alternatives or non-obvious downstream effects are worth
  recording.

```markdown
# Short statement of the decision

One to three sentences: the context, what we decided, and why.

## Considered Options

- Alternative considered and why it was rejected.

## Consequences

Non-obvious downstream effects worth knowing.
```

## When a decision changes

Write a new ADR (`NNNN+1`) for the new decision, note the previous approach
under its `## Considered Options`, **delete the old ADR**, and update this
index. Git preserves the history; gaps in numbers are expected.

## Index

### Parse, configuration, and runtime

- [0001](0001-own-the-yaml-stack.md) — Own the YAML stack: vendored, patched tree-sitter grammars and no `serde_yaml`
- [0002](0002-fail-closed-fast-yaml-reader.md) — A fail-closed fast YAML reader sits in front of the lossless CST
- [0003](0003-one-configuration-schema.md) — One configuration schema with a fixed precedence; the project manifest is not configuration
- [0004](0004-one-contract-runtime.md) — One contract runtime decides conformance for every surface
- [0005](0005-custom-rules-in-a-bun-sidecar.md) — Custom TS/JS rules run in a long-lived Bun sidecar
- [0006](0006-load-testing-runs-the-arazzo-executor.md) — Load testing is an execution mode of the Arazzo executor, not an Artillery export
- [0007](0007-no-agpl-lineage.md) — Keep the codebase free of AGPL lineage

### SDK contract, acquisition, and validation

- [0008](0008-sdks-generate-from-the-source-addressed-contract.md) — SDKs are generated from a source-addressed Contract, not the platform IR
- [0009](0009-generation-is-pure.md) — Generation is a pure step; building and publishing are out of scope
- [0010](0010-refuse-what-cannot-be-represented.md) — Unsupported features are refused with a located diagnostic, never approximated
- [0011](0011-behavior-comes-only-from-the-spec.md) — API behavior comes only from OpenAPI; conveniences need an explicit `sdk_defaults` policy
- [0012](0012-dialect-quirks-need-a-compatibility-profile.md) — Non-standard idioms are accepted only through named, versioned compatibility profiles
- [0013](0013-remote-references-are-pinned.md) — Remote references are acquired explicitly and pinned; compilation never fetches
- [0014](0014-acquisition-uses-a-sandboxed-curl.md) — Pinned acquisition shells out to a sandboxed curl instead of an in-process HTTP client
- [0015](0015-strict-rfc3986-uris.md) — Schema URIs use strict RFC 3986 with our own resolver
- [0016](0016-closed-dialect-set.md) — Owned validation admits a closed set of dialects and lowers OAS 3.0 onto the same instructions
- [0017](0017-exact-json-in-generated-sdks.md) — Generated SDKs keep exact JSON values through a generator-owned JSON runtime
- [0018](0018-no-serde-derives-in-generated-rust.md) — Generated Rust models have no Serde derives; Serde integrates only through the codec
- [0019](0019-owned-validation-program.md) — Generated SDKs validate by running an owned, portable validation program
- [0020](0020-validation-programs-are-versioned-and-frozen.md) — Validation programs are versioned, additive and frozen
- [0021](0021-three-validation-outcomes.md) — Validation has three outcomes, and evaluation failure is never inverted
- [0022](0022-exact-decimal-numbers-in-validation.md) — Schema numbers are exact decimals, never machine floats or integers
- [0023](0023-portable-regex-subset.md) — Regex patterns use a portable regular subset compiled to a Thompson NFA
- [0024](0024-directional-annotations-relax-requiredness-only.md) — `readOnly`/`writeOnly` relax only requiredness and never strip fields

### Generated clients, packaging, and testing

- [0026](0026-environment-credentials-are-opt-in.md) — Environment credentials are opt-in, names-only and bound at client creation
- [0027](0027-deprecated-oauth-flows-are-not-executed.md) — OAuth implicit and password flows are described, never executed
- [0028](0028-ua-v1-attribution.md) — Every request carries a versioned `ua/v1` attribution User-Agent
- [0029](0029-unused-operations-cost-zero-bytes.md) — Generated SDKs are structured so an unused operation costs a consumer zero bytes
- [0030](0030-no-drop-in-parity-with-published-sdks.md) — Generated SDKs do not aim for drop-in parity with existing published SDKs
- [0031](0031-go-docs-use-sphinx-over-go-doc.md) — Go SDK reference docs are built with Sphinx over `go doc` output
- [0032](0032-terraform-provider-over-the-go-sdk.md) — The Terraform provider is a separate artifact target built on the generated Go SDK
- [0033](0033-performance-numbers-are-observations.md) — SDK performance numbers are observations, not gates, unless qualified on a dedicated runner
- [0034](0034-native-suites-are-opt-in-and-pinned.md) — Native SDK suites are opt-in, run nightly with real toolchains, and fail when inputs are missing
- [0035](0035-one-server-url-policy.md) — Every SDK validates server URLs with one policy; encoded octets are opaque

### Contract testing and conformance

- [0036](0036-undeclared-replies-fail-contract-tests.md) — A reply the description does not declare fails the contract test
- [0037](0037-openapi-30-schemas-are-normalized-for-conformance.md) — Conformance reads OpenAPI 3.0 schemas in their own dialect, including the nullable-reference idiom
- [0038](0038-a-cassette-replays-by-request.md) — An offline run answers each request with the recording of that request
- [0039](0039-external-references-become-snapshot-components.md) — References into other files become components of the IR snapshot
- [0040](0040-unique-items-groups-by-fingerprint.md) — `uniqueItems` compares only items that share a fingerprint
- [0041](0041-a-step-is-counted-once.md) — A workflow step is counted once, and failed if any run of it failed
- [0042](0042-packages-state-shared-data-once.md) — A generated package states shared data once and nothing about its origin machine
- [0043](0043-objects-in-all-of-become-one-object.md) — An `allOf` that describes one object becomes that object before generation
- [0044](0044-plain-http-overrides-follow-the-source.md) — A client accepts a plain-HTTP address when the source declares one
- [0045](0045-limits-follow-the-body.md) — Work limits follow from the size of a body
- [0046](0046-clients-repeat-only-what-is-safe.md) — Generated clients repeat only what is safe to send twice
- [0047](0047-headers-about-the-caller-belong-to-the-client.md) — Headers about the caller belong to the client
- [0048](0048-php-packages-load-what-a-call-needs.md) — PHP packages load only the files that a call needs
