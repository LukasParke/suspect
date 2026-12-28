# `suspect` command reference

<!-- Generated from the clap command tree by crates/suspect-cli/tests/reference_docs.rs; do not edit by hand. Regenerate with `SUSPECT_BLESS=1 cargo test -p suspect-cli --test reference_docs`. -->

Exit codes: `0` clean, `1` findings or failed checks, `2` usage or environment error, `130` interrupted (long-running servers exit `0` on Ctrl-C); per command: [Exit status](#exit-status).

## `suspect`

```text
OpenAPI, Arazzo, and Overlay toolkit: validate, lint, test, mock, and generate SDKs

Usage: suspect <COMMAND>

Commands:
  demo      Try a complete contract test offline, without a project or running API
  init      Preview a project for an existing OpenAPI document; --yes to create it
  check     Run every check the editor runs; exit 1 when an error-severity finding remains
  fix       Preview source-preserving fixes; --write to apply verified edits
  review    Review API changes with verified examples, traffic and SDK migration guidance
  validate  Validate document structure and semantics: `check` with the validation checks
  lint      Run Spectral-compatible, Markdown, and TypeScript rules: `check` with the lint checks
  fmt       Re-emit a document in canonical JSON/YAML form
  bundle    Bundle a document and its `$ref` closure into one file
  upgrade   Upgrade Swagger 2.0 documents to OpenAPI 3.1
  stats     Structural counts and the `$ref` census for a document
  overlay   Apply, explain, or synthesize (`diff`) Overlay 1.0/1.1 documents
  diff      Compare two documents or revisions: structure, breaking changes, impact, SDKs, routes
  gen       Generate docs, SDKs, stubs, contracts, and applications from a spec
  test      Run workflows, stateful sequences, fuzzing, load, or replay against a server
  traffic   Serve, record, and analyze HTTP traffic
  release   Plan, publish, and automate SDK releases
  project   Build and check a suspect project from one manifest
  ci        Run check, contract, breaking, codegen, and test stages across every project in a workspace as one gate
  why       Trace a validation failure to its origin: source location, git blame, and whether recorded traffic ever passed it
  rules     Run TypeScript/JavaScript custom rules on Bun over documents
  config    Show the configuration in effect, or with `--explain` every setting and where its value came from
  auth      Manage and verify credentials for the testing flows
  acquire   Acquire a hash-pinned document closure or verify its offline cache
  watch     Re-run a command whenever documents change under the given roots
  lsp       Run the language server over stdio
  dev       Developer tools: pipeline benchmarks and the SDK evidence matrix
  help      Print this message or the help of the given subcommand(s)

Options:
  -h, --help     Print help
  -V, --version  Print version
```

## `suspect demo`

```text
Try a complete contract test offline, without a project or running API

Usage: suspect demo [OPTIONS]

Options:
  -o, --output <DIR>  Preview saving the Petstore spec and Arazzo suite here
      --yes           Save the example files. Never replaces different existing content
  -h, --help          Print help
```

## `suspect init`

```text
Preview a project for an existing OpenAPI document; --yes to create it

Usage: suspect init [OPTIONS] --from <SPEC>

Options:
      --from <SPEC>     OpenAPI 3.x entry document. Project files go beside it
      --github-actions  Include a read-only GitHub Actions check at the Git root
      --mock            Start a contract-enforcing local mock after writing. Ctrl-C stops it
  -p, --port <PORT>     Local mock port for the generated tests (defaults to the configured gateway port)
      --yes             Write the previewed files. Never replaces different existing content
  -h, --help            Print help
```

## `suspect check`

```text
Run every check the editor runs; exit 1 when an error-severity finding remains

Usage: suspect check [OPTIONS] <PATHS>...

Arguments:
  <PATHS>...  Documents to check

Options:
      --only <CHECK>
          Run only these checks (comma-separated or repeated) [possible values: syntax, ref, validate, swagger, arazzo, overlay, load-profile, config, extension, lint, markdown, rules, admission]
      --parse-only
          Only parse and resolve `$ref`s: `--only syntax,ref`
      --sdk
          Report SDK-readiness findings and run SDK admission (default: when `.suspect.yaml` or the project manifest configures codegen)
      --no-sdk
          Do not report SDK-readiness findings, even with codegen configured
      --ruleset <RULESET>
          Ruleset document (default: `lint.ruleset`, else the built-in rules)
      --min-severity <MIN_SEVERITY>
          Report only findings at or above this severity (default: hint, or `lint.min_severity`) [possible values: hint, info, warning, error]
      --strict-format
          Assert JSON Schema `format` keywords (`validate.strict_format`)
      --reference-allowlist <REFERENCE_ALLOWLIST>
          JSON array of absolute document paths; deny every unlisted reference load
      --baseline <FILE>
          Findings baseline: findings recorded there are hidden and do not fail the run (default: `check.baseline`)
      --write-baseline <FILE>
          Write every current finding to this baseline file and exit 0
      --format <FORMAT>
          Output format for the finding list [default: text] [possible values: text, json, sarif, junit]
  -h, --help
          Print help (see more with '--help')
```

## `suspect fix`

```text
Preview source-preserving fixes; --write to apply verified edits

Usage: suspect fix [OPTIONS] <PATH>

Arguments:
  <PATH>  OpenAPI document to check for missing operation IDs and response descriptions

Options:
      --write  Apply the verified insertions. Without this flag, only preview them
  -h, --help   Print help
```

## `suspect review`

```text
Review API changes with verified examples, traffic and SDK migration guidance

Usage: suspect review [OPTIONS] [OLD] [NEW]

Arguments:
  [OLD]  Previous OpenAPI document (file mode)
  [NEW]  Candidate OpenAPI document (file mode)

Options:
      --base <REF>                Git baseline; defaults to diff.baseline
      --current <SPEC>            Working copy to compare with Git (default: project entry)
      --cassette <FILE>           Check recorded requests and replies against both revisions
      --old-sdk <SESSION>         Previous SDK session configuration
      --new-sdk <SESSION>         Candidate SDK session configuration
      --consumers <DIR>           Find affected TypeScript calls, workflow steps and SDK versions
      --patch-out <FILE>          Create a review-only migration patch for bound renames
      --regressions-out <FILE>    Save verified counterexamples as a new offline regression suite
      --check-regressions <FILE>  Replay saved examples instead of searching for new ones
      --format <FORMAT>           Output format for the report [default: text] [possible values: text, json]
  -h, --help                      Print help (see more with '--help')
```

## `suspect validate`

```text
Validate document structure and semantics: `check` with the validation checks

Usage: suspect validate [OPTIONS] <PATHS>...

Arguments:
  <PATHS>...  OpenAPI documents to validate

Options:
      --reference-allowlist <REFERENCE_ALLOWLIST>
          JSON array of absolute document paths; deny every unlisted reference load
      --strict-format
          Assert JSON Schema `format` keywords (JSON Schema 2020-12 makes them annotations by default; this validates declared formats)
      --format <FORMAT>
          Output format for the finding list [default: text] [possible values: text, json, sarif, junit]
  -h, --help
          Print help (see more with '--help')
```

## `suspect lint`

```text
Run Spectral-compatible, Markdown, and TypeScript rules: `check` with the lint checks

Usage: suspect lint [OPTIONS] <PATHS>...

Arguments:
  <PATHS>...  Documents to lint

Options:
      --ruleset <RULESET>            Ruleset document (default: built-in Spectral ruleset)
      --min-severity <MIN_SEVERITY>  Report only findings at or above this severity (default: hint, or `lint.min_severity` from `.suspect.yaml`) [possible values: hint, info, warning, error]
      --format <FORMAT>              Output format for the finding list [default: text] [possible values: text, json, sarif, junit]
  -h, --help                         Print help (see more with '--help')
```

## `suspect fmt`

```text
Re-emit a document in canonical JSON/YAML form

Usage: suspect fmt [OPTIONS] <INPUT>

Arguments:
  <INPUT>  Input document

Options:
  -o, --output <FILE>  Write the document here instead of stdout
      --to <TO>        Serialization (default: the `--output` extension, else the input's) [possible values: json, yaml]
  -h, --help           Print help (see more with '--help')
```

## `suspect bundle`

```text
Bundle a document and its `$ref` closure into one file

Usage: suspect bundle [OPTIONS] <INPUT>

Arguments:
  <INPUT>  Entry document

Options:
      --strategy <STRATEGY>  Bundling strategy [default: keep] [possible values: keep, inline]
  -o, --output <FILE>        Write the document here instead of stdout
      --to <TO>              Serialization (default: the `--output` extension, else the input's) [possible values: json, yaml]
  -h, --help                 Print help (see more with '--help')
```

## `suspect upgrade`

```text
Upgrade Swagger 2.0 documents to OpenAPI 3.1

Usage: suspect upgrade [OPTIONS] <INPUT>

Arguments:
  <INPUT>  The Swagger 2.0 document to upgrade

Options:
  -o, --output <FILE>  Write the document here instead of stdout
      --to <TO>        Serialization (default: the `--output` extension, else the input's) [possible values: json, yaml]
  -h, --help           Print help (see more with '--help')
```

## `suspect stats`

```text
Structural counts and the `$ref` census for a document

Usage: suspect stats [OPTIONS] <PATH>

Arguments:
  <PATH>  Input document

Options:
      --format <FORMAT>  Output format for the report [default: text] [possible values: text, json]
  -h, --help             Print help (see more with '--help')
```

## `suspect overlay`

```text
Apply, explain, or synthesize (`diff`) Overlay 1.0/1.1 documents

Usage: suspect overlay <COMMAND>

Commands:
  apply    Apply an overlay document to a target document
  explain  Explain what each action selects and changes, in sequence
  diff     Synthesize an Overlay 1.1 document from two document revisions
  help     Print this message or the help of the given subcommand(s)

Options:
  -h, --help  Print help
```

## `suspect overlay apply`

```text
Apply an overlay document to a target document

Usage: suspect overlay apply [OPTIONS] <OVERLAY> <TARGET>

Arguments:
  <OVERLAY>  Overlay 1.0/1.1 document
  <TARGET>   Document the overlay acts on

Options:
  -o, --output <FILE>  Write the document here instead of stdout
      --to <TO>        Serialization (default: the `--output` extension, else the input's) [possible values: json, yaml]
  -h, --help           Print help (see more with '--help')
```

## `suspect overlay explain`

```text
Explain what each action selects and changes, in sequence

Usage: suspect overlay explain [OPTIONS] <OVERLAY> <TARGET>

Arguments:
  <OVERLAY>  Overlay 1.0/1.1 document
  <TARGET>   Document the overlay acts on

Options:
      --format <FORMAT>  Output format for the report [default: text] [possible values: text, json]
      --check            Exit 1 when the result is not clean
  -h, --help             Print help (see more with '--help')
```

## `suspect overlay diff`

```text
Synthesize an Overlay 1.1 document from two document revisions

Usage: suspect overlay diff [OPTIONS] <OLD> <NEW>

Arguments:
  <OLD>  The current document
  <NEW>  The revised document

Options:
  -o, --output <FILE>  Write the document here instead of stdout
      --to <TO>        Serialization (default: the `--output` extension, else the input's) [possible values: json, yaml]
  -h, --help           Print help (see more with '--help')
```

## `suspect diff`

```text
Compare two documents or revisions: structure, breaking changes, impact, SDKs, routes

Usage: suspect diff <COMMAND>

Commands:
  structural  Semantic structural diff between two documents
  breaking    Detect consumer-breaking changes between two OpenAPI or Arazzo revisions (the family of NEW picks the differ)
  impact      Evaluate recorded traffic against a candidate contract revision
  sdk         Compare wire contracts and native SDK interfaces with migration notes
  routes      Extract server framework routes and cross-reference them with the spec: undocumented endpoints, spec-only endpoints, method drift
  help        Print this message or the help of the given subcommand(s)

Options:
  -h, --help  Print help
```

## `suspect diff structural`

```text
Semantic structural diff between two documents

Usage: suspect diff structural [OPTIONS] <A> <B>

Arguments:
  <A>  Left-hand document
  <B>  Right-hand document

Options:
      --format <FORMAT>  Output format for the report [default: text] [possible values: text, json]
      --check            Exit 1 when the result is not clean
  -h, --help             Print help (see more with '--help')
```

## `suspect diff breaking`

```text
Detect consumer-breaking changes between two OpenAPI or Arazzo revisions (the family of NEW picks the differ)

Usage: suspect diff breaking [OPTIONS] [OLD] [NEW]

Arguments:
  [OLD]  The previous spec revision (file mode only)
  [NEW]  The current spec revision (file mode only)

Options:
      --current <NEW>    The current spec revision in baseline mode; the previous revision comes from git, so only one file is named
      --baseline <REF>   Compare against this git ref (tag, branch, or commit) instead of the `old` file: the "what did we last publish" baseline
      --format <FORMAT>  Output format for the finding list [default: text] [possible values: text, json, sarif, junit]
  -h, --help             Print help (see more with '--help')
```

## `suspect diff impact`

```text
Evaluate recorded traffic against a candidate contract revision

Usage: suspect diff impact [OPTIONS] <OLD> <NEW> <CASSETTE>

Arguments:
  <OLD>       The previous spec revision
  <NEW>       The candidate spec revision
  <CASSETTE>  Recorded Suspect Cassette of production-like traffic

Options:
      --format <FORMAT>  Output format for the report [default: text] [possible values: text, json]
  -h, --help             Print help (see more with '--help')
```

## `suspect diff sdk`

```text
Compare wire contracts and native SDK interfaces with migration notes

Usage: suspect diff sdk [OPTIONS] <OLD> <NEW>

Arguments:
  <OLD>  Baseline SDK session configuration; its source is relative to this file
  <NEW>  Candidate SDK session configuration; its source is relative to this file

Options:
      --format <FORMAT>  Versioned report JSON or human-readable Markdown migration notes [default: text] [possible values: text, json]
  -h, --help             Print help (see more with '--help')
```

## `suspect diff routes`

```text
Extract server framework routes and cross-reference them with the spec: undocumented endpoints, spec-only endpoints, method drift

Usage: suspect diff routes [OPTIONS] <SPEC> <SOURCE>

Arguments:
  <SPEC>    Entry OpenAPI document
  <SOURCE>  Server source tree or single file with route registrations

Options:
      --format <FORMAT>  Output format for the report [default: text] [possible values: text, json]
      --check            Exit 1 when the result is not clean
  -h, --help             Print help (see more with '--help')
```

## `suspect gen`

```text
Generate docs, SDKs, stubs, contracts, and applications from a spec

Usage: suspect gen <COMMAND>

Commands:
  docs       Generate API reference docs (HTML, Markdown, or a SvelteKit site)
  arazzo     Generate an Arazzo suite from OpenAPI Links and CRUD lifecycles or a recorded cassette
  sdk        Generate a native SDK package from an OpenAPI document
  stubs      Generate typed server stubs from an OpenAPI document
  contract   Emit or verify a machine-readable contract package
  terraform  Generate a Terraform provider through explicit lifecycle mappings and the generated Go SDK
  cli        Generate a Go/Cobra API CLI application over its own embedded generated Go SDK
  mcp        Generate a TypeScript stdio MCP server over its own embedded generated TypeScript SDK
  template   Render custom template manifests (or the `docs-md` starter preset) from an OpenAPI document
  session    Incremental multi-target SDK generation with read-only preview and watch mode
  bridge     Run the live contract bridge: watch the spec and emit regeneration plans, evolution proposals, and reconciliation conflicts
  profiles   List the native SDK or application profiles available in this CLI build
  admission  Run the generation admission layer over documents without generating
  help       Print this message or the help of the given subcommand(s)

Options:
  -h, --help  Print help
```

## `suspect gen docs`

```text
Generate API reference docs (HTML, Markdown, or a SvelteKit site)

Usage: suspect gen docs [OPTIONS] <INPUT>

Arguments:
  <INPUT>  The OpenAPI document to document

Options:
      --style <STYLE>  Output style (default: a single HTML file, or `docs.style` from `.suspect.yaml`) [possible values: html, markdown, sveltekit]
  -o, --output <PATH>  Output path: a file for `html`, a directory for `markdown` and `sveltekit`
      --title <TITLE>  Override the document title (defaults to `info.title`)
  -h, --help           Print help (see more with '--help')
```

## `suspect gen arazzo`

```text
Generate an Arazzo suite from OpenAPI Links and CRUD lifecycles or a recorded cassette

Usage: suspect gen arazzo [OPTIONS] <SPEC>

Arguments:
  <SPEC>  Entry OpenAPI 3.x document

Options:
      --cassette <FILE>     Turn recorded exchanges into ordered steps with parameterized inputs
  -o, --output <FILE>       Write the Arazzo document here instead of stdout
      --to <TO>             Output serialization [default: inferred from `--output`, else yaml] [possible values: json, yaml]
      --source-name <NAME>  `sourceDescriptions[0].name` (default: spec file stem)
      --source-url <URL>    `sourceDescriptions[0].url` (default: path relative to `--output`, else spec filename)
      --title <TITLE>       Override `info.title` on the generated Arazzo document
      --check               Verify that `--output` matches the generated document without writing; exit 1 when it drifts or does not exist
  -h, --help                Print help (see more with '--help')
```

## `suspect gen sdk`

```text
Generate a native SDK package from an OpenAPI document

Usage: suspect gen sdk [OPTIONS] [SPEC]

Arguments:
  [SPEC]  Entry OpenAPI document

Options:
      --pins <PINS>
          Immutable pin manifest for cache-only generation
      --cache-dir <CACHE_DIR>
          Cache populated by `suspect acquire`; used with --pins
      --insecure-test-origin <INSECURE_TEST_ORIGIN>
          Numeric-loopback origin recorded by an explicitly acquired test manifest
      --profile <PROFILE>
          Native capability profile; unsupported contracts fail before output. Defaults to `.suspect.yaml`'s `codegen.profile` when omitted [possible values: typescript-http, rust-http, python-http, go-http, swift-http, ruby-http, csharp-http, dart-http, cpp-http, kotlin-http, php-http, java-http]
      --operation-id <OPERATION_ID>
          Exact operationId selector (repeatable); omit to attempt all operations. Defaults to `.suspect.yaml`'s `codegen.operation_ids` when omitted
      --package-name <PACKAGE_NAME>
          Native package identity, independent of the API title. Defaults to `.suspect.yaml`'s `codegen.package_name` when omitted
      --package-version <PACKAGE_VERSION>
          Exact native-compatible package SemVer, independent of API info.version. Defaults to `.suspect.yaml`'s `codegen.package_version` when omitted
      --import-name <IMPORT_NAME>
          Native import/module identity, independent of the source API semantics. Defaults to `.suspect.yaml`'s `codegen.import_names.<profile>`
      --compatibility-profile <COMPATIBILITY_PROFILE>
          Explicit versioned source interpretation (repeatable); ordinary OpenAPI semantics remain the default, independently of native feature support. Defaults to `.suspect.yaml`'s `codegen.compatibility_profiles` when omitted [possible values: legacy-binary-string-v1, oas30-nullable-in-3.1-v1, colon-path-parameters-v1, schemaless-stream-events-v1, all-of-scoped-mode-v1]
      --defaults <FILE>
          Generation options file: a JSON or YAML (`.yaml`/`.yml`) document holding `compatibility_profiles`, `credential_env`, `sdk_defaults` and `publication` (the same schema `gen session` accepts). Flag-declared compatibility profiles are added on top
  -o, --output <DIR>
          Output root for generated artifacts. Defaults to `.suspect.yaml`'s `codegen.out`, then `codegen-out`
      --check
          Check ownership and drift without writing
      --format <FORMAT>
          Human-readable output or a structured report [default: text] [possible values: text, json]
  -h, --help
          Print help (see more with '--help')
```

## `suspect gen stubs`

```text
Generate typed server stubs from an OpenAPI document

Usage: suspect gen stubs --backend <BACKEND> --output <DIR> <INPUT>

Arguments:
  <INPUT>  The OpenAPI document

Options:
      --backend <BACKEND>  Target framework: `rust-axum` or `ts-express` [possible values: rust-axum, ts-express]
  -o, --output <DIR>       Output directory
  -h, --help               Print help (see more with '--help')
```

## `suspect gen contract`

```text
Emit or verify a machine-readable contract package

Usage: suspect gen contract [OPTIONS] <INPUT>

Arguments:
  <INPUT>  Entry OpenAPI document

Options:
  -o, --output <DIR>    Output directory for the contract package [default: contract]
      --to <TO>         Description serialization [default: yaml] [possible values: json, yaml]
      --overlay <FILE>  Overlay documents applied in order before emission (repeatable)
      --check           Verify the existing package matches the current source instead of writing; exit 1 when it is stale or missing
  -h, --help            Print help (see more with '--help')
```

## `suspect gen terraform`

```text
Generate a Terraform provider through explicit lifecycle mappings and the generated Go SDK

Usage: suspect gen terraform [OPTIONS] --mapping <MAPPING> --target-config <TARGET_CONFIG> [SPEC]

Arguments:
  [SPEC]  Entry OpenAPI document providing every API operation and schema

Options:
      --pins <PINS>
          Immutable pin manifest; generation reads its verified cache only
      --cache-dir <CACHE_DIR>
          Cache populated by `suspect acquire` for --pins input
      --insecure-test-origin <INSECURE_TEST_ORIGIN>
          Numeric-loopback origin from an explicitly acquired test manifest
      --mapping <MAPPING>
          Closed, versioned Terraform lifecycle/state mapping (JSON, or YAML by `.yaml`/`.yml` extension)
      --target-config <TARGET_CONFIG>
          Provider/toolchain identity and pinned generated-Go-SDK dependency (JSON, or YAML by extension)
  -o, --output <DIR>
          Output root containing go/ and the dependent terraform/ artifacts [default: terraform-out]
      --check
          Read-only ownership/drift check
      --format <FORMAT>
          Text output or one structured generation report [default: text] [possible values: text, json]
  -h, --help
          Print help (see more with '--help')
```

## `suspect gen cli`

```text
Generate a Go/Cobra API CLI application over its own embedded generated Go SDK

Usage: suspect gen cli [OPTIONS] --mapping <MAPPING> --target-config <TARGET_CONFIG> [SPEC]

Arguments:
  [SPEC]  Entry OpenAPI document providing every API operation and schema

Options:
      --pins <PINS>
          Immutable pin manifest; generation reads its verified cache only
      --cache-dir <CACHE_DIR>
          Cache populated by `suspect acquire` for --pins input
      --insecure-test-origin <INSECURE_TEST_ORIGIN>
          Numeric-loopback origin from an explicitly acquired test manifest
      --mapping <MAPPING>
          Closed, versioned application surface mapping (JSON, or YAML by `.yaml`/`.yml` extension)
      --target-config <TARGET_CONFIG>
          Package/toolchain identity, credential policy and runtime bounds (JSON, or YAML by extension)
  -o, --output <DIR>
          Output root owning the application and its embedded generated SDK [default: cli-out for gen cli, mcp-out for gen mcp]
      --check
          Read-only ownership/drift check
      --format <FORMAT>
          Text output or one structured generation report [default: text] [possible values: text, json]
  -h, --help
          Print help (see more with '--help')
```

## `suspect gen mcp`

```text
Generate a TypeScript stdio MCP server over its own embedded generated TypeScript SDK

Usage: suspect gen mcp [OPTIONS] --mapping <MAPPING> --target-config <TARGET_CONFIG> [SPEC]

Arguments:
  [SPEC]  Entry OpenAPI document providing every API operation and schema

Options:
      --pins <PINS>
          Immutable pin manifest; generation reads its verified cache only
      --cache-dir <CACHE_DIR>
          Cache populated by `suspect acquire` for --pins input
      --insecure-test-origin <INSECURE_TEST_ORIGIN>
          Numeric-loopback origin from an explicitly acquired test manifest
      --mapping <MAPPING>
          Closed, versioned application surface mapping (JSON, or YAML by `.yaml`/`.yml` extension)
      --target-config <TARGET_CONFIG>
          Package/toolchain identity, credential policy and runtime bounds (JSON, or YAML by extension)
  -o, --output <DIR>
          Output root owning the application and its embedded generated SDK [default: cli-out for gen cli, mcp-out for gen mcp]
      --check
          Read-only ownership/drift check
      --format <FORMAT>
          Text output or one structured generation report [default: text] [possible values: text, json]
  -h, --help
          Print help (see more with '--help')
```

## `suspect gen template`

```text
Render custom template manifests (or the `docs-md` starter preset) from an OpenAPI document

Usage: suspect gen template [OPTIONS] <SPEC>

Arguments:
  <SPEC>  Entry OpenAPI document

Options:
      --preset <PRESET>      Shipped preset: `docs-md`, a starting point for custom templates (reference docs: `suspect gen docs`) [possible values: docs-md]
      --manifest <MANIFEST>  Custom generation manifest: `gen.toml`, `gen.yaml` or `gen.json` (templates resolved relative to it)
  -o, --output <DIR>         Output root directory [default: gen-out]
      --check                Exit 1 when the result is not clean
      --diff                 With `--check`: also print unified diffs of drifted files
      --owner <OWNER>        Stable logical owner when sharing an output root across generation streams
      --adopt-identical      Explicitly adopt only byte-identical unowned output
  -h, --help                 Print help
```

## `suspect gen session`

```text
Incremental multi-target SDK generation with read-only preview and watch mode

Usage: suspect gen session [OPTIONS] --config <CONFIG>

Options:
      --config <CONFIG>            JSON or YAML (`.yaml`/`.yml`) configuration file; relative source paths resolve from its directory
  -o, --output <DIR>               Owned output root [default: sdk-out]
      --watch                      Preserve a process/session across input and configuration changes
      --check                      Check disk drift and conflicts without writing
      --preview                    Return complete generated contents as read-only preview artifacts
      --format <FORMAT>            Human-readable status (`text`) or versioned newline-delimited JSON records (`ndjson`) [default: text] [possible values: text, ndjson]
      --interval-ms <INTERVAL_MS>  Content-fingerprint polling interval, in milliseconds. 50ms keeps perceived refresh latency low; a poll hashes only the closure's bytes, so the cost is negligible next to any real change [default: 50]
  -h, --help                       Print help (see more with '--help')
```

## `suspect gen bridge`

```text
Run the live contract bridge: watch the spec and emit regeneration plans, evolution proposals, and reconciliation conflicts

Usage: suspect gen bridge [OPTIONS] <SPEC>

Arguments:
  <SPEC>  Entry OpenAPI document to watch

Options:
      --interval-ms <INTERVAL_MS>  Polling interval in milliseconds [default: 250]
      --format <FORMAT>            Event stream format: human lines or one JSON object per line [default: text] [possible values: text, ndjson]
  -h, --help                       Print help (see more with '--help')
```

## `suspect gen profiles`

```text
List the native SDK or application profiles available in this CLI build

Usage: suspect gen profiles [OPTIONS]

Options:
      --kind <KIND>      Profile family: native SDK backends, or application targets [default: sdk] [possible values: sdk, applications]
      --format <FORMAT>  Output format for the report [default: text] [possible values: text, json]
  -h, --help             Print help (see more with '--help')
```

## `suspect gen admission`

```text
Run the generation admission layer over documents without generating

Usage: suspect gen admission [OPTIONS] <PATHS>...

Arguments:
  <PATHS>...  OpenAPI documents to review

Options:
      --format <FORMAT>  Output format for the finding list [default: text] [possible values: text, json, sarif, junit]
  -h, --help             Print help (see more with '--help')
```

## `suspect test`

```text
Run workflows, stateful sequences, fuzzing, load, or replay against a server

Usage: suspect test <COMMAND>

Commands:
  gaps      Find untested contract behavior and generate targeted Arazzo checks
  mutate    Measure how well an offline suite detects changed responses
  run       Compile Arazzo documents into executable suites and run them, holding every reply to the contract its operation declares
  stateful  Generate and run stateful dependency-graph test sequences against a live server
  fuzz      Fuzz operations with schema-mutating requests against a live server
  load      Run Arazzo workflows as weighted virtual-user scenarios under a phased load profile, with latency/throughput metrics and SLO gates
  replay    Re-issue a recorded cassette against an upstream and report drift
  help      Print this message or the help of the given subcommand(s)

Options:
  -h, --help  Print help
```

## `suspect test gaps`

```text
Find untested contract behavior and generate targeted Arazzo checks

Usage: suspect test gaps [OPTIONS] <SPEC>

Arguments:
  <SPEC>  OpenAPI description under test

Options:
      --cassette <FILE>  Recorded coverage evidence (repeatable). Without it all scenarios start uncovered
      --baseline <REF>   Prioritize operations whose wire behavior changed since this Git revision
      --old <SPEC>       Previous OpenAPI document instead of a Git revision
  -o, --output <FILE>    Write a new Arazzo suite for generatable gaps. Never overwrites a file
      --check            Fail if any scenarios are uncovered
      --check-changed    Fail for uncovered scenarios on changed operations only (requires --baseline or --old)
      --format <FORMAT>  Output format for the report [default: text] [possible values: text, json]
  -h, --help             Print help (see more with '--help')
```

## `suspect test mutate`

```text
Measure how well an offline suite detects changed responses

Usage: suspect test mutate [OPTIONS] --cassette <FILE> <ARAZZO>

Arguments:
  <ARAZZO>  Arazzo workflow document

Options:
      --cassette <FILE>            Recorded Suspect Cassette. No requests are sent over the network
      --max-mutants <MAX_MUTANTS>  Maximum number of individual mutations to try (1 to 10000) [default: 100]
      --check                      Fail if any change survives or the mutation budget is exhausted
      --base-url <BASE_URL>        Base URL for resolving paths in the recording
      --input <NAME=VALUE>         Provide a workflow input (repeatable)
      --inputs-file <FILE>         JSON or YAML object of workflow inputs, applied before --input
      --credentials <FILE>         Credentials file used to build the offline requests
      --conformance <LEVEL>        Contract checks to run in addition to workflow success criteria [possible values: strict, schema, off]
      --check-requests             Also validate requests built by the workflows
      --strict-format              Assert JSON Schema format keywords
      --format <FORMAT>            Output format for the report [default: text] [possible values: text, json]
  -h, --help                       Print help (see more with '--help')
```

## `suspect test run`

```text
Compile Arazzo documents into executable suites and run them, holding every reply to the contract its operation declares

Usage: suspect test run [OPTIONS] <ARAZZO>...

Arguments:
  <ARAZZO>...  Arazzo documents describing the workflows. A directory runs every `*.arazzo.yaml`, `*.arazzo.yml` and `*.arazzo.json` under it. Several documents run as one gate

Options:
      --base-url <BASE_URL>   Base URL prepended to operation paths (default: `test.base_url` from `.suspect.yaml`, `SUSPECT_BASE_URL`, else `http://localhost:8080`)
      --filter <FILTER>       Run only workflows whose id contains this substring
      --input <NAME=VALUE>    Provide a workflow input: `--input name=value` (repeatable). The value is parsed as JSON when it parses, else taken as a string; applies to every workflow that declares the input
      --cassette <CASSETTE>   Run offline against a recorded Suspect Cassette instead of live HTTP
      --format <FORMAT>       Event stream format: human text or one-JSON-per-line ndjson (default: `test.report`, else `text`) [possible values: text, ndjson]
      --message-broker <DIR>  Message broker directory for Arazzo 1.1 AsyncAPI steps: `inbox.jsonl` supplies pre-recorded messages and `outbox.jsonl` collects what the workflow published
      --credentials <FILE>    Credentials file for the security schemes the workflows exercise. Default: `.suspect/credentials.json` discovered by walking up from the Arazzo document; `test.credentials` and `SUSPECT_CREDENTIALS` override it
      --journal <FILE>        Append the run summary to this journal file. Without it the summary is the last line of an `ndjson` stream and absent from text output
      --inputs-file <FILE>    JSON or YAML object file of workflow inputs, applied before `--input` pairs (which override it)
      --conformance <LEVEL>   How much of the declared response contract each reply is held to (default: `test.conformance`, else `strict`) [possible values: strict, schema, off]
      --check-requests        Also validate every outbound HTTP request against its declared OpenAPI parameters and request body schema
      --strict-format         Assert JSON Schema `format` keywords (`uuid`, `email`, `date-time`, `uri`, `ipv4`, `ipv6`) during contract validation
      --coverage              Print an OpenAPI operation and declared-response coverage summary
      --coverage-file <FILE>  Write the machine-readable JSON contract coverage report here
      --min-coverage <PCT>    Fail (exit 1) when operation coverage is below this percentage (`0..=100`)
      --report-file <FILE>    Write the JSON run report here
      --junit <FILE>          Write a JUnit XML report here
  -h, --help                  Print help (see more with '--help')
```

## `suspect test stateful`

```text
Generate and run stateful dependency-graph test sequences against a live server

Usage: suspect test stateful [OPTIONS] <SPEC>

Arguments:
  <SPEC>  Entry OpenAPI document

Options:
      --base-url <BASE_URL>  Base URL prepended to operation paths (default: `test.base_url` from `.suspect.yaml`, `SUSPECT_BASE_URL`, else `http://localhost:8080`)
      --filter <FILTER>      Run only sequences whose target operationId contains this
      --emit                 Print the generated sequences as JSON instead of running them
      --emit-arazzo          Print an executable Arazzo 1.0.1 workflow suite instead of running
      --conformance <LEVEL>  How much of the declared response contract each reply is held to (default: `test.conformance`, else `strict`) [possible values: strict, schema, off]
      --strict-format        Assert JSON Schema `format` keywords during contract validation
      --report-file <FILE>   Write the JSON run report here
      --junit <FILE>         Write a JUnit XML report here
  -h, --help                 Print help (see more with '--help')
```

## `suspect test fuzz`

```text
Fuzz operations with schema-mutating requests against a live server

Usage: suspect test fuzz [OPTIONS] <SPEC>

Arguments:
  <SPEC>  Entry OpenAPI document

Options:
      --base-url <BASE_URL>       Base URL prepended to operation paths (default: `test.base_url` from `.suspect.yaml`, `SUSPECT_BASE_URL`, else `http://localhost:8080`)
      --runs <RUNS>               Mutant requests generated per operation [default: 25]
      --filter <FILTER>           Run only operations whose operationId contains this substring
      --credentials <FILE>        Credentials file for operations declaring security schemes
      --journal <FILE>            Append the run summary to this journal file
      --evolved                   Grammar-evolved, coverage-guided fuzzing: novel response shapes become seeds the campaign exploits
      --rounds <ROUNDS>           Evolved fuzzing: rounds per operation [default: 8]
      --per-round <PER_ROUND>     Evolved fuzzing: requests per round [default: 12]
      --conformance <LEVEL>       How much of the declared response contract each reply is held to (default: `test.conformance`, else `strict`) [possible values: strict, schema, off]
      --strict-format             Assert JSON Schema `format` keywords during contract validation
      --negative-auth             Send an unauthenticated request to every secured operation and fail if the server returns 2xx or 5xx instead of rejecting it
      --protocol-probes           Send protocol-level negative probes (malformed JSON, wrong Content-Type, unexpected extra property) to body-bearing operations
      --coverage                  Print an OpenAPI operation and declared-response coverage summary
      --coverage-file <FILE>      Write the machine-readable JSON contract coverage report here
      --regressions-out <FILE>    Save a replay recipe for each operation's first crash and first violation
      --shrink                    Retry smaller inputs live before saving. Can repeat state-changing requests
      --shrink-limit <N>          Maximum extra live test requests for the entire run (1–128, default 32)
      --check-regressions <FILE>  Run saved cases against the live server instead of generating new mutants
      --report-file <FILE>        Write the JSON run report here
      --junit <FILE>              Write a JUnit XML report here
  -h, --help                      Print help (see more with '--help')
```

## `suspect test load`

```text
Run Arazzo workflows as weighted virtual-user scenarios under a phased load profile, with latency/throughput metrics and SLO gates

Usage: suspect test load [OPTIONS] <INPUT>

Arguments:
  <INPUT>  Load profile (`*.load.yaml`) or an Arazzo document (with --workflow)

Options:
      --base-url <BASE_URL>         Base URL of the system under test; overrides the profile `target`
  -e, --env <ENV>                   Named environment from the profile's `environments`
      --workflow <WORKFLOW_ID>      Profile-less run: workflow id to use as the (only) scenario; repeatable
      --rate <RATE>                 Profile-less run: arrivals per second
      --ramp-to <RAMP_TO>           Profile-less run: ramp the arrival rate linearly to this value
      --vus <VUS>                   Profile-less run: closed-loop concurrent users
      --iterations <ITERATIONS>     Profile-less run: total iterations for --vus (instead of a duration)
      --duration <DURATION>         Profile-less run: phase length (`30s`, `2m`)
      --max-vus <MAX_VUS>           Cap on concurrently running users (arrivals beyond it are skipped)
      --input <KEY=VALUE>           Workflow input binding `key=value` applied to every scenario; repeatable
      --inputs-file <FILE>          JSON or YAML object file of workflow inputs applied to every scenario
      --credentials <FILE>          Credentials file for the security schemes the workflows exercise. Default: `.suspect/credentials.json` discovered by walking up from the Arazzo document; `SUSPECT_CREDENTIALS` overrides. Every virtual user shares one token cache
      --validate-responses          Also validate every response body against the schema the operation declares for its status; a violation counts as a contract failure. Off by default: it costs a schema compile per response on the generator
      --seed <SEED>                 RNG seed for reproducible scenario selection, pools and jitter
      --jitter <JITTER>             Inter-arrival jitter: deterministic spacing or a Poisson process [default: none] [possible values: none, poisson]
      --format <FORMAT>             Event stream format: human lines or one JSON object per line [default: text] [possible values: text, ndjson]
      --report-interval <DURATION>  Interval between progress snapshots (for example `5s`); overrides the profile
      --grace <DURATION>            How long to wait for in-flight users after the last phase
      --timeout <DURATION>          Per-request timeout; overrides the profile
      --http1                       Disable HTTP/2 negotiation
      --insecure                    Accept invalid TLS certificates
      --report-file <FILE>          Write the JSON run report here
      --junit <FILE>                Write a JUnit XML report here
      --dry-run                     Resolve and print the plan (phases, scenarios, prerequisites) without sending anything
  -h, --help                        Print help (see more with '--help')
```

## `suspect test replay`

```text
Re-issue a recorded cassette against an upstream and report drift

Usage: suspect test replay [OPTIONS] --upstream <UPSTREAM> <CASSETTE>

Arguments:
  <CASSETTE>  Recorded Suspect Cassette to replay from

Options:
      --upstream <UPSTREAM>  Upstream base URL the recorded traffic is re-issued against
      --diff                 Print unified diffs of drifted UTF-8 response bodies
      --journal <FILE>       Append the run summary to this journal file
      --report-file <FILE>   Write the JSON run report here
      --junit <FILE>         Write a JUnit XML report here
  -h, --help                 Print help
```

## `suspect traffic`

```text
Serve, record, and analyze HTTP traffic

Usage: suspect traffic <COMMAND>

Commands:
  gateway  Serve a spec as a mock or scripted scenario, proxy/validate/record against an upstream, or replay a recorded cassette
  drift    Cross-reference recorded traffic against the spec: endpoints the traffic exercised that the spec does not declare, undeclared query parameters, and declared operations the traffic never touched
  audit    Measure every response field of the spec against recorded traffic: required fields that go missing, wrong types, unlisted enum values, undocumented fields, and fields nothing has exercised
  har      Export recorded traffic as an HTTP Archive (HAR 1.2) — the interchange format profiling and debugging tools read. Accepts a Suspect Cassette or a Suspect Journal
  help     Print this message or the help of the given subcommand(s)

Options:
  -h, --help  Print help
```

## `suspect traffic gateway`

```text
Serve a spec as a mock or scripted scenario, proxy/validate/record against an upstream, or replay a recorded cassette

Usage: suspect traffic gateway [OPTIONS] <SPEC>

Arguments:
  <SPEC>  Entry OpenAPI document (required for mock/proxy/validate/record; ignored for replay/scenario)

Options:
  -p, --port <PORT>                  TCP port to bind on 127.0.0.1 (`0` picks a free port). The bound address is printed on stderr once the gateway can serve. Default: `gateway.port`, else 8080
      --mode <MODE>                  Operating mode. Default: `gateway.mode`, else `mock` [possible values: mock, proxy, validate, record, replay, scenario]
      --scenario <FILE>              Scenario mode: JSON file of scripted steps (`{"steps": [{"method", "path_suffix", "status", "body"}]}`)
      --upstream <URL>               Upstream base URL for proxy/validate/record modes (default: `gateway.upstream`)
      --cassette <CASSETTE>          Cassette path for record output or replay input
      --enforce                      Reject a request that breaks the contract instead of serving it: in `validate` mode with `400` before it reaches the upstream, in `mock` mode with the rejection the operation declares (`400` when it declares none)
      --delay-ms <DELAY_MS>          Fault injection: delay in milliseconds [default: 0]
      --delay-pct <DELAY_PCT>        Fault injection: percent of requests delayed [default: 0]
      --error-status <ERROR_STATUS>  Fault injection: status returned by faulted requests
      --error-pct <ERROR_PCT>        Fault injection: percent of requests faulted [default: 0]
      --journal <FILE>               Write the journal to this file (append) instead of stdout
      --redact-header <NAME>         Header name redacted from journals and cassettes beyond the default denylist (repeatable)
      --redact-json-key <KEY>        JSON body key redacted from journals and cassettes beyond the default denylist (repeatable)
  -h, --help                         Print help (see more with '--help')
```

## `suspect traffic drift`

```text
Cross-reference recorded traffic against the spec: endpoints the traffic exercised that the spec does not declare, undeclared query parameters, and declared operations the traffic never touched

Usage: suspect traffic drift [OPTIONS] <SPEC> <TRAFFIC>

Arguments:
  <SPEC>     Entry OpenAPI document
  <TRAFFIC>  Traffic file: a Suspect Cassette (gateway `--mode record`) or a Suspect Journal (gateway `--journal`); records are recognized line by line

Options:
      --ignore-param <NAME>        Query parameter names to ignore in gap analysis (repeatable); the CI-passed auth token lives here, for instance
      --check                      Exit with status 1 when the traffic addresses undeclared endpoints or parameters, or recorded responses break the contract
      --conformance <CONFORMANCE>  Conformance level applied to recorded cassette responses (default: `strict`) [default: strict] [possible values: strict, schema, off]
      --strict-format              Assert JSON Schema `format` keywords when validating cassette responses
      --format <FORMAT>            Output format for the finding list [default: text] [possible values: text, json, sarif, junit]
  -h, --help                       Print help (see more with '--help')
```

## `suspect traffic audit`

```text
Measure every response field of the spec against recorded traffic: required fields that go missing, wrong types, unlisted enum values, undocumented fields, and fields nothing has exercised

Usage: suspect traffic audit [OPTIONS] <SPEC> <TRAFFIC>...

Arguments:
  <SPEC>        Entry OpenAPI document
  <TRAFFIC>...  Suspect Cassettes (gateway `--mode record`)

Options:
      --suggest <FILE>   Write suggested corrections to this file as an OpenAPI Overlay, for review
      --min-samples <N>  Objects a pattern must be seen in before a correction is suggested for it [default: 20]
      --check            Exit with status 1 when the traffic contradicts the spec, or when no response could be audited. Undocumented fields do not fail
      --format <FORMAT>  Output format for the finding list [default: text] [possible values: text, json, sarif, junit]
  -h, --help             Print help (see more with '--help')
```

## `suspect traffic har`

```text
Export recorded traffic as an HTTP Archive (HAR 1.2) — the interchange format profiling and debugging tools read. Accepts a Suspect Cassette or a Suspect Journal

Usage: suspect traffic har [OPTIONS] <TRAFFIC>

Arguments:
  <TRAFFIC>  Traffic file: a Suspect Cassette or Suspect Journal

Options:
  -o, --output <FILE>  Write the archive here instead of stdout
  -h, --help           Print help
```

## `suspect release`

```text
Plan, publish, and automate SDK releases

Usage: suspect release <COMMAND>

Commands:
  plan      Recommend a release version and changelog from two spec revisions
  publish   Plan and execute SDK publishing across registries
  workflow  Render the release manifest as a tag-triggered CI workflow
  help      Print this message or the help of the given subcommand(s)

Options:
  -h, --help  Print help
```

## `suspect release plan`

```text
Recommend a release version and changelog from two spec revisions

Usage: suspect release plan [OPTIONS] [OLD] [NEW]

Arguments:
  [OLD]  The previous spec revision (file mode only)
  [NEW]  The current spec revision (file mode only)

Options:
      --current <NEW>      The current spec revision in baseline mode; the previous revision comes from git, so only one file is named
      --baseline <REF>     Plan against this git ref (tag, branch, or commit) instead of the `old` file: the "what did we last release" baseline
      --old-sdk <SESSION>  Baseline SDK session configuration for per-package recommendations
      --new-sdk <SESSION>  Candidate SDK session configuration for per-package recommendations
      --format <FORMAT>    Output format for the report [default: text] [possible values: text, json]
  -h, --help               Print help (see more with '--help')
```

## `suspect release publish`

```text
Plan and execute SDK publishing across registries

Usage: suspect release publish [OPTIONS]

Options:
      --manifest <MANIFEST>  Release manifest: a document with a `release` section (default: `suspect.project.json`)
      --dry-run              Print the plan only (the default)
      --execute              Actually run the publish commands. Publishing is destructive on the registry, so it never happens without this flag
      --resume               Resume: skip targets already recorded as published in the state file
      --tag <TAG>            Refuse unless this is the tag of the release (CI passes the tag that started it)
      --state <STATE>        State file recording completed targets [default: .release-state.json]
      --format <FORMAT>      Output format for the report [default: text] [possible values: text, json]
  -h, --help                 Print help (see more with '--help')
```

## `suspect release workflow`

```text
Render the release manifest as a tag-triggered CI workflow

Usage: suspect release workflow [OPTIONS]

Options:
      --manifest <MANIFEST>  Release manifest: a document with a `release` section (default: `suspect.project.json`)
  -o, --output <OUTPUT>      Write the workflow here instead of stdout
  -h, --help                 Print help
```

## `suspect project`

```text
Build and check a suspect project from one manifest

Usage: suspect project <COMMAND>

Commands:
  init   Write a starter `suspect.project.json` in the given directory
  check  Validate the manifest and every declared input
  build  Execute the build pipeline: overlays → publish → profiles → check → contract → docs → codegen → tests
  help   Print this message or the help of the given subcommand(s)

Options:
  -h, --help  Print help
```

## `suspect project init`

```text
Write a starter `suspect.project.json` in the given directory

Usage: suspect project init [DIR]

Arguments:
  [DIR]  Project directory (defaults to the current directory) [default: .]

Options:
  -h, --help  Print help
```

## `suspect project check`

```text
Validate the manifest and every declared input

Usage: suspect project check [OPTIONS]

Options:
      --manifest <MANIFEST>  Manifest path (defaults to `suspect.project.json`) [default: suspect.project.json]
  -h, --help                 Print help
```

## `suspect project build`

```text
Execute the build pipeline: overlays → publish → profiles → check → contract → docs → codegen → tests

Usage: suspect project build [OPTIONS]

Options:
      --manifest <MANIFEST>  Manifest path (defaults to `suspect.project.json`) [default: suspect.project.json]
      --skip-tests           Skip contract tests (docs/validate still run)
  -h, --help                 Print help
```

## `suspect ci`

```text
Run check, contract, breaking, codegen, and test stages across every project in a workspace as one gate

Usage: suspect ci [OPTIONS] [ROOT]

Arguments:
  [ROOT]  Root to search for projects [default: .]

Options:
      --baseline <REF>   Git ref each project is compared against for breaking changes (default: `diff.baseline` from `.suspect.yaml`, or `SUSPECT_GIT_BASE`)
      --stage <NAME>     Require these stages (repeatable). Missing inputs block the gate [possible values: check, validate, lint, contract, breaking, codegen, test]
      --skip-tests       Skip contract tests (they may need a live server)
      --build            Build every project before gating it: overlays, publication, validation, contract, docs and SDK generation, then the gate. One command from a clean checkout to a verified workspace
      --format <FORMAT>  Output format for the report [default: text] [possible values: text, json]
  -h, --help             Print help (see more with '--help')
```

## `suspect why`

```text
Trace a validation failure to its origin: source location, git blame, and whether recorded traffic ever passed it

Usage: suspect why [OPTIONS] <SPEC> <CONSTRAINT>

Arguments:
  <SPEC>        Spec file the failure refers to
  <CONSTRAINT>  The constraint that fired (e.g. `type` or the diagnostic text)

Options:
      --offset <OFFSET>      Byte offset of the failing constraint in the spec, when known
      --why-line <WHY_LINE>  Line of the failing constraint (1-based), with `--why-col`
      --why-col <WHY_COL>    Column of the failing constraint (1-based), with `--why-line`
      --cassette-dir <DIR>   Directory of recorded cassettes searched for historical traffic (`.jsonl`/`.ndjson`/`.json` files)
      --format <FORMAT>      Output format for the report [default: text] [possible values: text, json]
  -h, --help                 Print help (see more with '--help')
```

## `suspect rules`

```text
Run TypeScript/JavaScript custom rules on Bun over documents

Usage: suspect rules <COMMAND>

Commands:
  check  Evaluate TS rules from `.suspect/rules` against documents
  new    Scaffold a new TS rule file
  bench  Measure worker cold start and evaluate latency
  help   Print this message or the help of the given subcommand(s)

Options:
  -h, --help  Print help
```

## `suspect rules check`

```text
Evaluate TS rules from `.suspect/rules` against documents

Usage: suspect rules check [OPTIONS] <PATHS>...

Arguments:
  <PATHS>...  Documents to evaluate

Options:
      --timeout-ms <TIMEOUT_MS>      Per-evaluate deadline in milliseconds [default: 250]
      --min-severity <MIN_SEVERITY>  Report only findings at or above this severity [default: hint] [possible values: hint, info, warning, error]
      --format <FORMAT>              Output format for the finding list [default: text] [possible values: text, json, sarif, junit]
  -h, --help                         Print help (see more with '--help')
```

## `suspect rules new`

```text
Scaffold a new TS rule file

Usage: suspect rules new [OPTIONS] <NAME>

Arguments:
  <NAME>  Rule name (becomes the file name and rule id)

Options:
      --dir <DIR>  Target directory (default `.suspect/rules`)
  -h, --help       Print help
```

## `suspect rules bench`

```text
Measure worker cold start and evaluate latency

Usage: suspect rules bench [OPTIONS] <PATH>

Arguments:
  <PATH>  Document to evaluate against

Options:
      --iterations <ITERATIONS>  Warm evaluate iterations [default: 5]
      --timeout-ms <TIMEOUT_MS>  Per-evaluate deadline (large specs need more than the 250ms interactive default) [default: 30000]
  -h, --help                     Print help
```

## `suspect config`

```text
Show the configuration in effect, or with `--explain` every setting and where its value came from

Usage: suspect config [OPTIONS] [INPUT]
       suspect config <COMMAND>

Commands:
  migrate  Move a manifest's ignored `lint`, `validate` and `editor` sections into the settings file and point the manifest at it
  help     Print this message or the help of the given subcommand(s)

Arguments:
  [INPUT]  Report the configuration a command on this input would use: the nearest settings file above it, else the one above the working directory

Options:
      --explain          Print every setting with its value and origin (`flag`, `env SUSPECT_X`, `.suspect.yaml:12`, `default`), plus debug variables
      --set-only         With `--explain`: hide settings that hold their default
      --format <FORMAT>  Output format for the report [default: text] [possible values: text, json]
  -h, --help             Print help (see more with '--help')
```

## `suspect config migrate`

```text
Move a manifest's ignored `lint`, `validate` and `editor` sections into the settings file and point the manifest at it

Usage: suspect config migrate [MANIFEST]

Arguments:
  [MANIFEST]  The manifest to migrate [default: suspect.project.json]

Options:
  -h, --help  Print help
```

## `suspect auth`

```text
Manage and verify credentials for the testing flows

Usage: suspect auth <COMMAND>

Commands:
  check  Verify every configured credential without running a workflow
  help   Print this message or the help of the given subcommand(s)

Options:
  -h, --help  Print help
```

## `suspect auth check`

```text
Verify every configured credential without running a workflow

Usage: suspect auth check [OPTIONS]

Options:
      --credentials <FILE>  Credentials file (default: `test.credentials`, `SUSPECT_CREDENTIALS`, else a discovered `.suspect/credentials.json`)
  -h, --help                Print help
```

## `suspect acquire`

```text
Acquire a hash-pinned document closure or verify its offline cache

Usage: suspect acquire [OPTIONS] <MANIFEST>

Arguments:
  <MANIFEST>  Versioned manifest containing exact retrieval URIs and SHA-256 pins

Options:
      --cache-dir <CACHE_DIR>
          Content-addressed document cache [default: .suspect-cache]
      --offline
          Verify cache bytes without source-file reads or network requests
      --refresh
          Refetch every declared pin and reject byte or redirect drift
      --stale-before <STALE_BEFORE>
          Refetch pins older than this UTC YYYY-MM-DDTHH:MM:SSZ timestamp
      --max-bytes <MAX_BYTES>
          Per-document byte ceiling [default: 67108864]
      --max-total-bytes <MAX_TOTAL_BYTES>
          Total byte ceiling across the declared closure [default: 268435456]
      --timeout-seconds <TIMEOUT_SECONDS>
          End-to-end acquisition deadline in seconds [default: 30]
      --allow-redirect-origin <ALLOW_REDIRECT_ORIGIN>
          Exact destination origin allowed for a manifest-declared cross-origin redirect
      --insecure-test-origin <INSECURE_TEST_ORIGIN>
          Explicit HTTP origin for a numeric-loopback test fixture
      --format <FORMAT>
          Human-readable status or a structured provenance/diagnostic report [default: text] [possible values: text, json]
  -h, --help
          Print help (see more with '--help')
```

## `suspect watch`

```text
Re-run a command whenever documents change under the given roots

Usage: suspect watch <ROOTS>... [-- <COMMAND>...]

Arguments:
  <ROOTS>...    Directories (or files) watched recursively for yaml/yml/json changes
  [COMMAND]...  Command (with arguments) to run and re-run on each change burst

Options:
  -h, --help  Print help
```

## `suspect lsp`

```text
Run the language server over stdio

Usage: suspect lsp

Options:
  -h, --help  Print help
```

## `suspect dev`

```text
Developer tools: pipeline benchmarks and the SDK evidence matrix

Usage: suspect dev <COMMAND>

Commands:
  bench     Wall-clock micro-benchmark of the pipeline stages on one fixture
  evidence  Print the SDK verification matrix: backend x feature -> evidence
  help      Print this message or the help of the given subcommand(s)

Options:
  -h, --help  Print help
```

## `suspect dev bench`

```text
Wall-clock micro-benchmark of the pipeline stages on one fixture

Usage: suspect dev bench [OPTIONS] <FIXTURE>

Arguments:
  <FIXTURE>  Fixture document

Options:
      --iters <ITERS>    Iterations per stage (mean reported) [default: 3]
      --format <FORMAT>  Output format for the report [default: text] [possible values: text, json]
  -h, --help             Print help (see more with '--help')
```

## `suspect dev evidence`

```text
Print the SDK verification matrix: backend x feature -> evidence

Usage: suspect dev evidence [OPTIONS]

Options:
      --fragments <FRAGMENTS>  Path to the behavioral fragment directory [default: crates/suspect-codegen/tests/behavioral]
      --format <FORMAT>        Output format for the matrix [default: text] [possible values: text, json]
  -h, --help                   Print help (see more with '--help')
```

## Exit status

`0` clean, `1` findings or failed checks, `2` usage or environment error, `130` interrupted. Every command that is not a server also exits `130` on Ctrl-C; the table lists `130` only where the command stops gracefully and reports first. Servers exit `0` on Ctrl-C.

| Command | Status | Meaning |
|---|---|---|
| `suspect demo` | `0`, `2` | 2: the offline example failed or could not be written |
| `suspect init` | `0`, `1`, `2` | 1: the input has errors; 2: invalid options or the project cannot be created |
| `suspect check` | `0`, `1`, `2` | 1: an error-severity finding remains after policy and the baseline; 2: a configuration, ruleset or baseline error, or a TypeScript rule id that reuses a built-in code |
| `suspect fix` | `0`, `1`, `2` | 1: pending edits or remaining errors; 2: invalid input or unsafe write |
| `suspect review` | `0`, `1`, `2` | 1: a breaking change or unresolved risk; 2: invalid inputs, unavailable baseline or output error |
| `suspect validate` | `0`, `1`, `2` | 1: an error-severity finding from the validation checks; 2: a configuration or baseline error |
| `suspect lint` | `0`, `1`, `2` | 1: an error-severity lint, markdown or TypeScript rule finding; 2: a configuration, ruleset or baseline error |
| `suspect fmt` | `0`, `2` | 2: the input cannot be read or written |
| `suspect bundle` | `0`, `1`, `2` | 1: an unresolved `$ref` or a load error |
| `suspect upgrade` | `0`, `1`, `2` | 1: the upgraded document fails validation |
| `suspect stats` | `0`, `2` | 2: the input cannot be read |
| `suspect overlay apply` | `0`, `2` | 2: a malformed overlay or an invalid action |
| `suspect overlay explain` | `0`, `1`, `2` | 1 (`--check`): an action matches nothing |
| `suspect overlay diff` | `0`, `2` | 2: an input cannot be read |
| `suspect diff structural` | `0`, `1`, `2` | 1 (`--check`): anything differs |
| `suspect diff breaking` | `0`, `1`, `2` | 1: any break, warnings included |
| `suspect diff impact` | `0`, `1`, `2` | 1: a request breaks, a response no longer matches, or evidence is indeterminate or empty |
| `suspect diff sdk` | `0`, `1`, `2` | 1: compatibility not proven; 2: input or configuration error |
| `suspect diff routes` | `0`, `1`, `2` | 1 (`--check`): undocumented or spec-only routes; 2: no routes extracted |
| `suspect gen docs` | `0`, `2` | 2: the spec cannot be loaded or the output written |
| `suspect gen arazzo` | `0`, `1`, `2` | 1 (`--check`): the existing suite drifts from the generated output; 2: the spec cannot be loaded or the cassette cannot be imported |
| `suspect gen sdk` | `0`, `1`, `2` | 1: refused, or (`--check`) the output drifted |
| `suspect gen stubs` | `0`, `2` | 2: the spec cannot be loaded or the output written |
| `suspect gen contract` | `0`, `1`, `2` | 1 (`--check`): the package drifted |
| `suspect gen terraform` | `0`, `1`, `2` | 1: refused, or (`--check`) the output drifted |
| `suspect gen cli` | `0`, `1`, `2` | 1: refused, or (`--check`) the output drifted |
| `suspect gen mcp` | `0`, `1`, `2` | 1: refused, or (`--check`) the output drifted |
| `suspect gen template` | `0`, `1`, `2` | 1 (`--check`/`--diff`): output or ownership drifted |
| `suspect gen session` | `0`, `1`, `2` | 1: the session record is unsuccessful; 0 on Ctrl-C with `--watch` |
| `suspect gen bridge` | `0`, `2` | server: 0 on Ctrl-C |
| `suspect gen profiles` | `0`, `2` | always 0 unless output fails |
| `suspect gen admission` | `0`, `1`, `2` | 1: an error-severity admission finding |
| `suspect test gaps` | `0`, `1`, `2` | 1: behavior required by `--check` or `--check-changed` lacks coverage; 2: invalid input or output |
| `suspect test mutate` | `0`, `1`, `2` | 1: failed baseline, inconclusive mutation, or survivors or truncation with `--check`; 2: invalid input or no testable exchanges |
| `suspect test run` | `0`, `1`, `2` | 1: a workflow failed; 2: nothing to run (`--filter` matched none) |
| `suspect test stateful` | `0`, `1`, `2` | 1: a sequence failed; 2: nothing to run (`--filter` matched none) |
| `suspect test fuzz` | `0`, `1`, `2` | 1: a crash or contract violation; 2: invalid options, invalid regression file or no matching operations |
| `suspect test load` | `0`, `1`, `2`, `130` | 1: an `ensure` gate failed; 130: interrupted before any request |
| `suspect test replay` | `0`, `1`, `2` | 1: a replayed exchange drifted |
| `suspect traffic gateway` | `0`, `2` | server: 0 on Ctrl-C |
| `suspect traffic drift` | `0`, `1`, `2` | 1 (`--check`): undeclared endpoints or parameters |
| `suspect traffic audit` | `0`, `1`, `2` | 1 (`--check`): traffic contradicts the spec, or nothing was audited |
| `suspect traffic har` | `0`, `2` | 2: the traffic file cannot be read |
| `suspect release plan` | `0`, `2` | 2: an input cannot be loaded |
| `suspect release publish` | `0`, `1`, `2` | 1: preflight blocked or a publish step failed |
| `suspect release workflow` | `0`, `2` | 2: the release manifest is invalid |
| `suspect project init` | `0`, `2` | 2: the manifest cannot be written |
| `suspect project check` | `0`, `1`, `2` | 1: an error-severity finding |
| `suspect project build` | `0`, `1`, `2` | 1: a build stage failed |
| `suspect ci` | `0`, `1`, `2` | 1: a stage failed or its result is unknown; 2: invalid stage selection or no project found |
| `suspect why` | `0`, `2` | 2: the spec or git history cannot be read |
| `suspect rules check` | `0`, `1`, `2` | 1: an error-severity finding; 2: Bun is unavailable |
| `suspect rules new` | `0`, `2` | 2: the rule cannot be written |
| `suspect rules bench` | `0`, `2` | 2: Bun is unavailable |
| `suspect config` | `0`, `2` | 2: a configuration file or setting is invalid |
| `suspect config migrate` | `0`, `2` | 2: the manifest cannot be migrated |
| `suspect auth check` | `0`, `1`, `2` | 1: a security scheme does not resolve |
| `suspect acquire` | `0`, `1`, `2`, `130` | 1: acquisition or verification failed; 130: canceled |
| `suspect watch` | `0`, `2` | server: 0 on Ctrl-C |
| `suspect lsp` | `0`, `2` | server: 0 on Ctrl-C |
| `suspect dev bench` | `0`, `2` | 2: the fixture cannot be loaded |
| `suspect dev evidence` | `0`, `1`, `2` | 1: a declared feature has no evidence |

