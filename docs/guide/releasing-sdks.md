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
    "tag": "v1.2.0",
    "targets": [
      {
        "backend": "typescript",
        "directory": "sdk/typescript",
        "package": "@example/petstore",
        "registry": "npm",
        "publish": "npm publish --access public"
      },
      {
        "backend": "python",
        "directory": "sdk/python",
        "package": "example-petstore",
        "registry": "pypi",
        "publish": "uv publish"
      },
      {
        "backend": "go",
        "directory": "sdk/go",
        "package": "github.com/example/petstore-go",
        "registry": "go-proxy",
        "publish": "git tag sdk/go/v1.2.0 && git push origin sdk/go/v1.2.0"
      },
      {
        "backend": "terraform",
        "directory": "sdk/terraform",
        "package": "registry.terraform.io/example/petstore",
        "registry": "terraform-registry",
        "publish": "goreleaser release --clean",
        "depends_on": ["go"]
      }
    ]
  }
}
```

### Target fields

| Field | Required | Purpose |
|---|---|---|
| `backend` | yes | Backend id (`typescript`, `python`, `go`, `rust`, `swift`, `java`, `kotlin`, `csharp`, `ruby`, `php`, `dart`, `cpp`, `terraform`) |
| `directory` | yes | Generated package directory, relative to the manifest |
| `package` | yes | Native package identity |
| `registry` | yes | Registry identifier (`npm`, `pypi`, `crates.io`, `maven-central`, etc.) |
| `publish` | yes | Exact shell command run inside `directory` |
| `version` | no | Override when a target intentionally ships a different version |
| `version_skew_reason` | when `version` differs | Required rationale explaining why the target's version differs from `release.version` |
| `depends_on` | no | List of backend ids that must publish before this target |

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

1. **Cross-backend version consistency**: every target matches `release.version`
   unless it declares both `version` and `version_skew_reason`.
2. **Real package descriptor check**: `suspect` reads the actual generated
   descriptor on disk (`package.json`, `pyproject.toml`, `Cargo.toml`,
   `pom.xml`, `composer.json`, `pubspec.yaml`, `*.gemspec`, `*.csproj`,
   `CMakeLists.txt`) to confirm the generated artifact matches the declared
   version before anything uploads. Tag-versioned ecosystems (Go modules, Swift
   packages) are verified as tag-versioned and noted in the report.
3. **Dependency ordering**: targets are ordered respecting `depends_on` and
   grouped by registry.
4. **Resumable state**: with `--execute`, each completed target is written to
   `--state` (default `.release-state.json`) so `--resume` skips targets that
   already landed.

Exit status is `0` when preflight (and `--execute`, if requested) succeeds,
`1` when preflight finds a blocker or a publish command fails, and `2` on
manifest/usage errors.

## 4. Generate a CI release workflow: `suspect release workflow`

Render the same `release` section into a tag-triggered GitHub Actions workflow:

```console
$ suspect release workflow -o .github/workflows/release-sdks.yml
```

Because the workflow is generated directly from `suspect.project.json`, adding
or reordering a target in one manifest keeps local dry-runs and CI publishing
identical.
