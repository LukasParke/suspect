# Documentation

Start with the [project README](../README.md) for install, a tour, and the
command map, then the [command reference](reference/cli.md). Every command
shares one settings file, `.suspect.yaml` (run `suspect config --explain` to
see what is in effect and where each value came from).

Each directory holds one kind of page:

| Directory | Holds |
|---|---|
| [`guide/`](#guide) | Task-oriented guides |
| [`reference/`](#reference) | Lookup pages (generated where noted) |
| [`sdk/<lang>/`](#sdk-backends) | Per-language SDK notes |
| [`design/`](#design) | Architecture and normative contract specifications |
| [`adr/`](#architecture-decision-records) | Architecture decision records (ADRs) |

## Guide

- [Checking and linting](guide/linting.md): `check`, rule settings, suppression comments, baselines, and custom rules
- [Editors](guide/editors.md): VS Code, Zed, and other LSP clients
- [Contract testing and Arazzo workflows](guide/contract-testing.md): `test run`, conformance levels, criteria and actions, recordings, reports, and CI
- [Gateway, recording, and replay](guide/gateway.md)
- [Documentation generation](guide/docs-generation.md): `gen docs` and custom templates
- [SDK generation](guide/sdk-generation.md): `gen sdk`, defaults, attribution, pagination, OAuth, and environment credentials
- [Incremental SDK generation](guide/sdk-incremental-generation.md)
- [SDK editor preview and watch](guide/sdk-editor-preview.md)
- [SDK compatibility reports](guide/sdk-compatibility-reports.md)
- [SDK interpretation profiles](guide/sdk-interpretation-profiles.md)
- [Large contract generation](guide/sdk-large-contracts.md)
- [SDK release checklist](guide/sdk-release-checklist.md)
- [Application targets](guide/application-targets.md): Go API CLI and TypeScript stdio MCP server
- [Load testing](guide/load-testing.md): `suspect test load` profiles, schedules, and SLO gates
- [Test credentials](guide/test-credentials.md)

## Reference

- [Command reference](reference/cli.md) *(generated)*
- [Diagnostic codes](reference/diagnostics.md) *(generated)*: every code, its check, default severity, and aliases
- [Configuration reference](reference/config.md) *(generated)*: every `.suspect.yaml` and `suspect.project.json` key, with its JSON Schema
- [Environment variables](reference/environment.md) *(generated)*
- [LSP feature matrix](reference/lsp-features.md)
- [SDK generation capabilities](reference/sdk-capabilities.md)
- [Generated-SDK feature matrix](reference/sdk-features.md) *(generated)*
- [OpenAPI support matrix for SDK generation](reference/openapi-matrix.md)
- [Runtime environment credentials](reference/credential-env.md)
- [Generated artifact ownership](reference/artifact-ownership.md)

## SDK backends

Per-language notes: models, codecs, HTTP protocol, validation, and credentials.
Each directory's `README.md` is its overview.

- [TypeScript / JavaScript](sdk/typescript/README.md)
- [Python](sdk/python/README.md)
- [Go](sdk/go/README.md)
- [Rust](sdk/rust/README.md)
- [Swift](sdk/swift/README.md)
- [Java](sdk/java/README.md)
- [Kotlin](sdk/kotlin/README.md)
- [C#](sdk/csharp/README.md)
- [Ruby](sdk/ruby/README.md)
- [PHP](sdk/php/README.md)
- [Dart](sdk/dart/README.md)
- [C++](sdk/cpp/README.md)
- [Terraform provider](sdk/terraform/README.md)

## Design

Architecture and normative contract specifications for the shared pipeline.

- [SDK elimination audit](design/elimination-audit.md)
- [Shared HTTP protocol plan](design/http-protocol.md)
- [OpenAPI 3.2 HTTP Contract indexing](design/oas32-contract.md)
- [Owned validation boundary](design/owned-validation.md)
- [Pinned remote acquisition and offline closure compilation](design/pinned-closure.md)
- [Owned applicators: additive v2 executable contract](design/schema-applicators.md)
- [Owned SDK schema dialect admission](design/schema-dialects.md)
- [Native scoped-validation adoption](design/schema-native-adoption.md)
- [Owned resources and dynamic references: v3 contract](design/schema-resources.md)
- [Standalone schema URI references](design/schema-uris.md)
- [Validated SDK example planning](design/sdk-examples.md)
- [SDK session performance](design/sdk-session-performance.md)
- [TypeScript custom rules on Bun](design/ts-rule-runtime.md)

## Architecture decision records

- [ADR index](adr/README.md): short records of key design trade-offs (`docs/adr/0001`–`0041`).
