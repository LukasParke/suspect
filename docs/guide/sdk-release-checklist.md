# SDK release checklist

Runbook for releasing a generated SDK package, one backend at a time.
Generated packages change only through regeneration, never through hand edits
of generated output. See [SDK generation](sdk-generation.md) and
[SDK capabilities](../reference/sdk-capabilities.md) for configuration and
backend details.

## Generation inputs

One package is defined by its spec, the generation options and its
`TargetConfig`. Record all three with the release.

### Source spec

- An OpenAPI 3.0, 3.1, or 3.2 document (upgrade Swagger 2.0 first with
  `suspect upgrade`; see the [OpenAPI support matrix](../reference/openapi-matrix.md)),
  loaded with its full reference closure.
- `suspect gen sdk` takes a positional `SPEC` path or `--pins MANIFEST` for
  offline generation from a verified cache populated by `suspect acquire`.
- `suspect gen session --config session.json` accepts JSON or YAML with `spec`
  or `pins`, plus `targets`, `operation_ids`, `credential_env`, `sdk_defaults`,
  and `publication`.

### `sdk_defaults` policy

- Pass `sdk_defaults`, `credential_env`, and `compatibility_profiles` via
  `suspect gen sdk --defaults FILE`, a `suspect gen session` config file, or
  `suspect_codegen::backend::generate_with_options`.
- The policy is `sdk_defaults` v1: closed fields, unknown values are errors,
  and every accepted value participates in the generation fingerprint. See the
  [SDK generation guide](sdk-generation.md).

### `TargetConfig` identity

| Field | Rules |
| --- | --- |
| `backend` | One of the twelve registered profiles (`suspect gen profiles`). |
| `package_name` | TypeScript/JavaScript: npm `@scope/name`. Python: distribution name (import name `_`-normalized). Go: module path (package name is `sdk`). Rust: crate name. Swift: module name. Java and Kotlin: Maven `group:artifact`. PHP: `vendor/package`. C#: NuGet package ID. Dart and C++: package name. |
| `package_version` | Exact package SemVer, independent of OpenAPI `info.version`. Feeds the `ua/v1` identity slot, package manifests, and compatibility reports. |
| `import_name` | Optional native identity override for Python (import name), Swift (module), JVM (package), and Ruby/C#/PHP/C++ (namespace). Rejected by TypeScript, Rust, Go, and Dart. |

### `publication`: what registries show

An OpenAPI description doesn't say under which licence you publish an SDK, so
packages are private until you do. `publication` sits next to `sdk_defaults`:

```yaml
publication:
  description: A client for the Widget API
  license: MIT                      # SPDX: `MIT`, `MIT OR Apache-2.0`
  authors: [Ada Example <ada@example.com>]
  repository: https://github.com/example/widgets
  repositories:                     # only for SDKs with their own repository
    python-http: https://github.com/example/widgets-python
  homepage: https://widgets.example # the repository when omitted
  keywords: [widgets, api]
```

Each fact goes to the field its ecosystem has for it, such as `license` in
`package.json` or `<scm>` in `pom.xml`. That also removes what kept the package
private: `"private": true` (npm), `Private :: Do Not Upload` (PyPI),
`publish = false` (Cargo) and `publish_to: none` (pub). A value that a registry
would refuse stops the generation.

Maven Central accepts only signed packages, so the Java and Kotlin `pom.xml`
gets a profile for that. `mvn deploy -Prelease` signs the package and publishes
it. The account is the server `central` in `settings.xml`. The key comes from
the environment variables `MAVEN_GPG_KEY` and `MAVEN_GPG_PASSPHRASE`, so a CI job
needs no GnuPG. Add `-DskipPublishing=true` to try it without uploading.

Put a `LICENSE` file next to the package manifest. Generation leaves it alone,
the packages include it, and pub.dev and pkg.go.dev require one.

Run `suspect gen sdk ... --check --format json` before writing and review the
resulting attribution identity because it appears on every wire request.

## Pre-publish gates

Run from the repository root. Default tests run offline; native toolchain tests
are marked `#[ignore]` and run with `-- --ignored` when the target toolchain is
installed.

- **Shared planner, options, compatibility, and determinism**:
  `cargo test -p suspect-codegen --test shared`
- **Per-backend suites** (pagination, OAuth lifecycle, typed SSE, incoming
  webhooks, attribution, credential env):
  `cargo test -p suspect-codegen --test <backend>` (where `<backend>` is one of
  `typescript`, `python`, `go`, `rust`, `swift`, `java`, `kotlin`, `csharp`,
  `ruby`, `php`, `dart`, `cpp`). See the
  [generated-SDK feature matrix](../reference/sdk-features.md) for current
  per-backend acceptance coverage (note: C# credential-env tests live in
  `cargo test -p suspect-codegen --lib csharp_sdk::credential_env_tests`).
- **Elimination gates** (per the [SDK elimination audit](../design/elimination-audit.md)):
  `cargo test -p suspect-codegen --test <backend> <backend>_elimination:: -- --nocapture`
- **Drift check**: regenerate and run `suspect gen sdk ... --check --format json`
  (or `suspect gen session ... --check`); drift must be empty before publishing.

## Emitted package metadata

| Backend (profile) | Package metadata emitted | Notes |
| --- | --- | --- |
| TypeScript/JS (`typescript-http`) | `package.json`, `package-lock.json`, `tsconfig.json`, `tsconfig.docs.json`, `typedoc.json` | ESM `exports` subpaths (`/operations`, `/models`, `/codecs`, `/json`); `files` allowlist; `engines.node >= 22`. |
| Python (`python-http`) | `pyproject.toml`, `py.typed`, `manifest.json` | `hatchling` build backend, `requires-python >= 3.11`, `src/<import>/` layout. |
| Go (`go-http`) | `go.mod` | Module path = `package_name`, `go 1.23`, zero external dependencies. |
| Rust (`rust-http`) | `Cargo.toml` | Feature-gated (`http`, `reqwest-rustls`), pinned optional deps, `rust-version = "1.88"`, `publish = false` by default. |
| Swift (`swift-http`) | `Package.swift`, `sdk-manifest.json` | Swift tools 6.0, language mode v6, DocC bundle, zero external dependencies. |
| Java (`java-http`) | `pom.xml`, `sdk-manifest.json` | `maven.compiler.release 21`, zero runtime dependencies, reproducible `outputTimestamp`. |
| Kotlin (`kotlin-http`) | `pom.xml` | Kotlin 2.4.20 + coroutines 1.11.0, JVM release 21, Dokka docs. |
| C# (`csharp-http`) | `*.csproj` | `net8.0`, zero `PackageReference`, embedded protocol/validation resources, XML docs enabled. |
| Ruby (`ruby-http`) | `*.gemspec`, `.yardopts`, `sig/*.rbs` | Required Ruby version, stdlib gem constraints, RBS signatures. |
| PHP (`php-http`) | `composer.json` | Classmap autoload, PHP `^8.3`, `ext-json`, PHPStan dev tool, `suggest ext-curl`. |
| Dart (`dart-http`) | `pubspec.yaml`, `CHANGELOG.md`, `analysis_options.yaml`, `dartdoc_options.yaml` | SDK constraint `>=3.9.4 <4.0.0`; portable `lib/<name>.dart` + `lib/<name>_io.dart`. |
| C++ (`cpp-http`) | `CMakeLists.txt`, `cmake/<name>Config.cmake.in`, `Doxyfile`, `sdk-manifest.json` | C++20 (`cxx_std_20`), optional `libcurl` adapter, `find_package` export template. |

Published packages hold what an application uses: code, types and the guide.
The evidence about them (`http-manifest.json`, `sdk-manifest.json`, example and
documentation coverage) and the source of compiled code stay in the repository.
Go modules and Swift packages are their repository, so they include everything.

Generation is pure ([ADR 0009](../adr/0009-generation-is-pure.md)): no registry
credentials, signing material, or publish scripts are emitted or executed.

## Compatibility gate

Keep the previously published session config frozen as `published.session.json`
and compare against the candidate:

```sh
suspect diff sdk published.session.json candidate.session.json --format json
```

Exit `0` means compatible within the recorded scope; `1` means breaking,
potentially breaking, or unknown findings to triage; `2` means an input or
configuration error. See
[SDK compatibility reports](sdk-compatibility-reports.md).

## Manual sign-offs

1. **Toolchain versions**: confirm the publishing host matches the pinned
   toolchains in `crates/suspect-codegen/src/toolchain.rs` and the
   [SDK elimination audit](../design/elimination-audit.md).
2. **Registry accounts and publishing**: configure trusted publishing / 2FA for
   the target registries (npm, PyPI, crates.io, Go tags, SwiftPM, RubyGems,
   NuGet, Maven Central, pub.dev, Packagist, or C++ distribution).
3. **License metadata**: confirm that `publication.license` and the `LICENSE`
   file agree.
4. **Identity and compatibility review**: verify `package_name`,
   `package_version`, `env_prefix`, `import_name`, and archive the `diff sdk`
   compatibility report and migration notes with the release.
5. **Reproducibility**: confirm a second regeneration from the same frozen
   inputs reports zero drift with `--check`.

## Related documentation

- [Automating SDK releases](releasing-sdks.md) (`suspect release plan`, `publish`, `workflow`)
- [SDK generation](sdk-generation.md)
- [Runtime environment credentials](../reference/credential-env.md)
- [OpenAPI support matrix](../reference/openapi-matrix.md)
- [Generated-SDK feature matrix](../reference/sdk-features.md)
- [SDK elimination audit](../design/elimination-audit.md)
- [SDK capabilities](../reference/sdk-capabilities.md)
- [SDK compatibility reports](sdk-compatibility-reports.md)
