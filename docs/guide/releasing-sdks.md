# Automating SDK releases

`suspect release` automates version recommendations, multi-registry preflight
verification, resumable publishing, and tag-triggered CI workflow generation
across all twelve native SDK backends.

Pair this guide with the [SDK release checklist](sdk-release-checklist.md) for
generation inputs, test gates, and registry sign-off prerequisites. Every flag
is in the [command reference](../reference/cli.md#suspect-release).

## 1. Recommend a version and changelog: `suspect release plan`

`suspect release plan` uses the same compatibility findings as
[`suspect diff breaking`](diff-and-evolution.md#breaking-changes-suspect-diff-breaking).
It compares the resolved contracts, including changes behind unchanged external
`$ref`s. It does not infer removals from the editing steps in an Overlay:
changing a description alone is a patch, even when an Overlay would remove the
old string before setting the new one.

```console
# Compare two files
$ suspect release plan v1/openapi.yaml v2/openapi.yaml

# Compare working tree against the last release tag in git
$ suspect release plan --current openapi.yaml --baseline v1.4.0

# Structured JSON output for release bots
$ suspect release plan --current openapi.yaml --baseline v1.4.0 --format json

# Include native package recommendations and symbol migrations
$ suspect release plan v1/openapi.yaml v2/openapi.yaml \
    --old-sdk v1/sdk.session.json --new-sdk v2/sdk.session.json
```

Recommendation rules:

| Signal | Recommended bump |
|---|---|
| A known break or a verified counterexample | `major` |
| Only potential or unknown breaks | `review` (no automatic bump) |
| Compatible contract additions or changes | `minor` |
| No wire change, including an operation ID rename alone | `patch` |

With `--current`, the default baseline comes from `diff.baseline` in
`.suspect.yaml` or `SUSPECT_GIT_BASE`. The plan is advisory: exit `0` means
the report was produced, not that the change is safe. In JSON, check
`review_required` as well as `semver`: even a major recommendation can have
unresolved findings. For potential OpenAPI 3.x breaks the planner tries to
produce examples that pass one revision and fail the other. The
`verified_breaks` list reports the route, direction, and reason, not the
payloads. Finding no example is not a proof of compatibility. Swagger 2.0
supports declaration checks only; upgrade to OpenAPI 3.x for a complete
wire recommendation.

### Wire releases versus native packages

Pass **both** [SDK session configurations](sdk-incremental-generation.md#generate-check-or-preview)
to compare the generated interfaces. Each must describe its corresponding
spec revision, including referenced files; a mismatched or incomplete pair
is an input error. The comparison neither writes SDK packages nor runs a
native toolchain.

The top-level `semver` is for HTTP clients on the wire. Each entry in
`sdk_recommendations` has its own native `semver`, `review_required`,
package versions, and `migrations`. Renaming `createOrder` to `placeOrder`
without changing the route can mean a wire patch but a major TypeScript bump:
the old method no longer exists. A target with an unavailable plan or
uncertain native changes needs review; no automatic native bump is suggested
unless there is also a known breaking change. Without the two session files
`sdk_recommendations` is `null`, not evidence that SDKs are unaffected.

## 2. Declare the `release` section in `suspect.project.json`

Multi-registry publishing reads the `release` section of `suspect.project.json`
(or any JSON/YAML document passed via `--manifest`). A legacy standalone
`release.json` with top-level `targets` is rejected; place the fields under
`release`:

```json
{
  "version": 1,
  "entry": "openapi.yaml",
  "release": {
    "version": "1.2.0",
    "targets": [
      {"backend": "typescript", "directory": "sdk/typescript", "package": "@example/petstore"},
      {"backend": "python", "directory": "sdk/python", "package": "example-petstore"},
      {"backend": "go", "directory": "sdk/go", "package": "github.com/example/petstore/sdk/go"},
      {
        "backend": "terraform",
        "directory": "sdk/terraform",
        "package": "example/petstore",
        "publish": "goreleaser release --clean",
        "secrets": ["GPG_PRIVATE_KEY"],
        "depends_on": ["go"]
      }
    ]
  }
}
```

### Target fields

| Field | Required | Purpose |
|---|---|---|
| `backend` | yes | Backend id (`typescript`, `python`, `go`, `rust`, `swift`, `java`, `kotlin`, `csharp`, `ruby`, `php`, `dart`, `cpp`, `terraform`). `typescript-http` means the same as `typescript` |
| `directory` | yes | Generated package directory, relative to the manifest |
| `package` | yes | Native package identity |
| `registry` | no | Where the package goes. Unset: the usual registry of the backend, from the table below |
| `publish` | for registries that aren't in the table | Shell command that builds and publishes the package. It runs in `directory` with the version in `VERSION` |
| `secrets` | no | GitHub secrets that the [workflow](#4-generate-a-ci-release-workflow-suspect-release-workflow) passes to `publish` as environment variables |
| `version` | no | Override when a target intentionally ships a different version |
| `version_skew_reason` | when `version` differs | Required rationale explaining why the target's version differs from `release.version` |
| `depends_on` | no | List of backend ids that must publish before this target |

### What happens without `publish`

| Registry | Backend | Build | Publish | Sign-in on GitHub |
|---|---|---|---|---|
| `npm` | TypeScript | `npm ci`, `npm pack` | `npm publish` | trusted publishing |
| `pypi` | Python | `uv build` | `uv publish` | trusted publishing |
| `crates.io` | Rust | `cargo package` | `cargo publish` | trusted publishing |
| `rubygems` | Ruby | `gem build` | `gem push` | trusted publishing |
| `nuget` | C# | `dotnet pack` | `dotnet nuget push` | trusted publishing |
| `pub.dev` | Dart | `dart analyze`, a dry run | `dart pub publish` | trusted publishing |
| `maven-central` | Java, Kotlin | `mvn package` | `mvn deploy -Prelease` | a token and a signing key |
| `go-proxy` | Go | `go vet` | a tag with the directory in front, such as `sdk/go/v1.2.0` | nothing |
| `packagist`, `swift-package-manager` | PHP, Swift | nothing | the release tag. Both read a package only from the root of a repository | nothing |

The files to upload go to `release-files` in the package directory. Add that
to `.gitignore`.

## 3. Preflight and publish: `suspect release publish`

Publishing defaults to **dry-run** so nothing ever reaches a registry by
accident:

```console
# Preflight every target and print the ordered publish plan (default: --dry-run)
$ suspect release publish
$ suspect release publish --format json

# Execute the plan across registries
$ suspect release publish --execute

# Resume an interrupted multi-registry release from .release-state.json
$ suspect release publish --execute --resume --state .release-state.json
```

### What preflight verifies before running any command

1. **The tag**, when you pass it with `--tag`: it must be `release.tag`, or
   `v` plus `release.version`.
2. **Cross-backend version consistency**: every target matches `release.version`
   unless it declares both `version` and `version_skew_reason`.
3. **Real package descriptor check**: `suspect` reads the actual generated
   descriptor on disk (`package.json`, `pyproject.toml`, `Cargo.toml`,
   `pom.xml`, `composer.json`, `pubspec.yaml`, `*.gemspec`, `*.csproj`,
   `CMakeLists.txt`) to confirm the generated artifact matches the declared
   version before anything uploads. Go modules, Swift and Composer packages and
   Terraform providers take their version from a tag, which the report notes.
4. **Dependency ordering**: a target publishes after everything in its
   `depends_on`, and otherwise next to others of the same registry. A cycle or
   an unknown backend blocks the release.
5. **Resumable state**: with `--execute`, each completed target is written to
   `--state` (default `.release-state.json`) so `--resume` skips targets that
   already landed.

Exit status is `0` when preflight (and `--execute`, if requested) succeeds,
`1` when preflight finds a blocker or a publish command fails, and `2` on
manifest/usage errors.

## 4. Generate a CI release workflow: `suspect release workflow`

Render the same `release` section into a GitHub Actions workflow:

```console
$ suspect release workflow -o .github/workflows/release.yml
```

Push the release tag, and the workflow

1. checks the tag, the `release` section and the generated packages against each
   other,
2. builds each package in a job that can only read the repository,
3. publishes each package, in the order of `depends_on`, and
4. creates the GitHub release with generated notes.

If one registry fails, "Re-run failed jobs" publishes only what is missing.

The workflow stays the same from one version to the next. Render it again after
you add, remove or reorder targets.

### Before the first release

The top of the file lists what to set up once at each registry. With trusted
publishing the registry accepts this workflow and the environment `release`
instead of a token, so there is no token to store, rotate or leak. Add yourself
as a reviewer to the environment to approve each release.

npm, crates.io and pub.dev need the package to exist first. Publish that first
version from your machine with `suspect release publish --execute`.

### What limits the damage

- No job has a right that it doesn't need, and all actions are pinned to a
  commit.
- For npm, PyPI, RubyGems and NuGet, the job that may publish gets only the
  built files. It doesn't check out the repository or run code of the package or
  its dependencies.
- Only the jobs in the environment `release` can read its secrets, and each gets
  only its own.
- No job uses a shared cache.

A target with its own `publish` command has one job that builds and publishes.
