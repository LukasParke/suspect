//! How each registry gets a package: the commands that build and publish it,
//! and the GitHub Actions steps that sign in without a stored token.
//!
//! `release publish` runs the commands on this machine, `release workflow`
//! writes them into a workflow. Both take them from here, so a release from a
//! laptop and one from CI do the same.

use std::path::{Component, Path};

/// Where the default build commands put what will be uploaded, below the
/// package directory.
pub const FILES: &str = "release-files";

/// What a registry needs, besides the package.
#[derive(Debug, Clone, Copy)]
pub struct Registry {
    /// Registry id in the release manifest.
    pub id: &'static str,
    /// Its name for people.
    pub name: &'static str,
    /// Builds the package. The files to upload go to [`FILES`] when `files`.
    pub build: &'static str,
    /// Whether `build` leaves files that `publish` uploads. Without them the
    /// registry's own tool has to build and upload in one go.
    pub files: bool,
    /// Publishes the package.
    pub publish: &'static str,
    /// Workflow steps that sign in, after the toolchain steps.
    pub sign_in: &'static str,
    /// A workflow step that publishes `FILES` in place of `publish`.
    pub upload: &'static str,
    /// Environment of the publish step in the workflow.
    pub env: &'static [(&'static str, &'static str)],
    /// The permission that the publish job needs.
    pub permission: &'static str,
    /// The one-time setup, with `{package}` in place of the package.
    pub setup: &'static str,
}

const NONE: Registry = Registry {
    id: "",
    name: "",
    build: "",
    files: false,
    publish: "",
    sign_in: "",
    upload: "",
    env: &[],
    permission: "contents: read",
    setup: "",
};

const TRUSTED: &str = "id-token: write";

static REGISTRIES: &[Registry] = &[
    Registry {
        id: "npm",
        name: "npm",
        build: "npm ci --no-audit --no-fund && npm pack --pack-destination release-files",
        files: true,
        publish: "npm publish ./release-files/*.tgz --access public",
        permission: TRUSTED,
        setup: "publish the first version yourself (`suspect release publish --execute`), then trust it at https://www.npmjs.com/package/{package}/access",
        ..NONE
    },
    Registry {
        id: "pypi",
        name: "PyPI",
        build: "uv build --out-dir release-files",
        files: true,
        publish: "uv publish release-files/*",
        upload: "      - uses: pypa/gh-action-pypi-publish@7245906fb61fa33a13554f9d5fb856fe61758086 # v1.14.3
        with:
          packages-dir: release-files
",
        permission: TRUSTED,
        setup: "trust it at https://pypi.org/manage/project/{package}/settings/publishing/, or a new package at https://pypi.org/manage/account/publishing/",
        ..NONE
    },
    Registry {
        id: "crates.io",
        name: "crates.io",
        build: "cargo package",
        // The build job has compiled it. This job has the token, so it doesn't
        // run code of the dependencies.
        publish: "cargo publish --no-verify",
        sign_in: "      - uses: rust-lang/crates-io-auth-action@3268eb413133e2960fa4ae0e963ca76380c54cd9 # v1.0.6
        id: sign-in
",
        env: &[("CARGO_REGISTRY_TOKEN", "steps.sign-in.outputs.token")],
        permission: TRUSTED,
        setup: "publish the first version yourself (`suspect release publish --execute`), then trust it at https://crates.io/crates/{package}/settings",
        ..NONE
    },
    Registry {
        id: "rubygems",
        name: "RubyGems",
        build: "gem build ./*.gemspec --strict --output release-files/package.gem",
        files: true,
        publish: "gem push release-files/package.gem",
        sign_in: "      - uses: rubygems/configure-rubygems-credentials@c6ca7f4bac0e29c9bde8eeae0a0a986b27efa05f # v2.2.0
",
        permission: TRUSTED,
        setup: "trust it at https://rubygems.org/gems/{package}/trusted_publishers, or a new gem at https://rubygems.org/profile/oidc/pending_trusted_publishers",
        ..NONE
    },
    Registry {
        id: "nuget",
        name: "NuGet",
        build: "dotnet pack ./*.csproj --configuration Release --output release-files",
        files: true,
        publish: "dotnet nuget push \"release-files/*.nupkg\" --api-key \"$NUGET_API_KEY\" --source https://api.nuget.org/v3/index.json",
        sign_in: "      - uses: NuGet/login@8d196754b4036150537f80ac539e15c2f1028841 # v1.2.0
        id: sign-in
        with:
          user: ${{ vars.NUGET_USER }}
",
        env: &[("NUGET_API_KEY", "steps.sign-in.outputs.NUGET_API_KEY")],
        permission: TRUSTED,
        setup: "trust it at https://www.nuget.org/account/trustedpublishing, and set the Actions variable NUGET_USER to your profile name",
        ..NONE
    },
    Registry {
        id: "pub.dev",
        name: "pub.dev",
        build: "dart pub get && dart analyze lib && dart pub publish --dry-run --ignore-warnings",
        publish: "dart pub publish --force",
        permission: TRUSTED,
        setup: "publish the first version yourself (`suspect release publish --execute`), then enable publishing from GitHub Actions at https://pub.dev/packages/{package}/admin",
        ..NONE
    },
    Registry {
        id: "maven-central",
        name: "Maven Central",
        build: "mvn --batch-mode --no-transfer-progress package",
        publish: "mvn --batch-mode --no-transfer-progress deploy -Prelease",
        env: &[
            ("CENTRAL_USERNAME", "secrets.CENTRAL_USERNAME"),
            ("CENTRAL_PASSWORD", "secrets.CENTRAL_PASSWORD"),
            ("MAVEN_GPG_KEY", "secrets.MAVEN_GPG_KEY"),
            ("MAVEN_GPG_PASSPHRASE", "secrets.MAVEN_GPG_PASSPHRASE"),
        ],
        setup: "it has no trusted publishing. Give the environment the secrets CENTRAL_USERNAME and CENTRAL_PASSWORD (a token from https://central.sonatype.com/account), MAVEN_GPG_KEY and MAVEN_GPG_PASSPHRASE",
        ..NONE
    },
    Registry {
        id: "go-proxy",
        name: "the Go module proxy",
        build: "go vet ./...",
        publish: GO_TAG,
        permission: "contents: write",
        ..NONE
    },
];

/// The registry with this id, when suspect knows it.
#[must_use]
pub fn registry(id: &str) -> Option<&'static Registry> {
    REGISTRIES.iter().find(|registry| registry.id == id)
}

/// The registry that packages of a backend normally go to.
#[must_use]
pub fn usual(backend: &str) -> Option<&'static str> {
    Some(match backend {
        "typescript" => "npm",
        "python" => "pypi",
        "rust" => "crates.io",
        "ruby" => "rubygems",
        "csharp" => "nuget",
        "dart" => "pub.dev",
        "java" | "kotlin" => "maven-central",
        "go" => "go-proxy",
        "php" => "packagist",
        "swift" => "swift-package-manager",
        "terraform" => "terraform-registry",
        _ => return None,
    })
}

/// Go finds a module in a subdirectory by a tag with that directory in front.
/// At the root of the repository the release tag is that tag already.
const GO_TAG: &str = "tag=\"$(git rev-parse --show-prefix)v$VERSION\"; git ls-remote --exit-code --tags origin \"refs/tags/$tag\" || { git tag \"$tag\"; git push origin \"$tag\"; }";

/// The default publish command for a package in `directory` (relative to the
/// manifest), or why there is none.
///
/// # Errors
/// The registry has no default command for this place.
pub fn publish_command(registry_id: &str, directory: &str) -> Result<&'static str, String> {
    match registry(registry_id) {
        Some(known) => return Ok(known.publish),
        // These read a tag of the repository, which is the release tag.
        None if matches!(registry_id, "packagist" | "swift-package-manager") => {}
        None => {
            return Err(format!(
                "suspect has no publish command for the registry `{registry_id}`: set `publish`"
            ));
        }
    }
    if Path::new(directory)
        .components()
        .all(|part| part == Component::CurDir)
    {
        Ok("git ls-remote --exit-code --tags origin \"refs/tags/v$VERSION\"")
    } else {
        Err(format!(
            "{registry_id} reads a package only from the root of a repository: give this one its own repository, or set `publish`"
        ))
    }
}

/// The workflow step that installs a backend's tools.
#[must_use]
pub fn toolchain(backend: &str) -> &'static str {
    match backend {
        "typescript" => {
            "      - uses: actions/setup-node@949feb2413d6458794dcd2491c4babbbce0c15c1 # v7.1.0
        with:
          node-version: \"24\"
          registry-url: https://registry.npmjs.org
          package-manager-cache: false
"
        }
        "python" => {
            "      - uses: astral-sh/setup-uv@68559e99cc807c1eb7e9238fd43a15bba460eec2 # v10.3.3
        with:
          enable-cache: false
"
        }
        "go" | "terraform" => {
            "      - uses: actions/setup-go@b7ad1dad31e06c5925ef5d2fc7ad053ef454303e # v7.0.0
        with:
          go-version: stable
          cache: false
"
        }
        "java" | "kotlin" => {
            "      - uses: actions/setup-java@d1374f8ac74474200d16ef8ecee22c7ae7a51880 # v6.3.0
        with:
          distribution: temurin
          java-version: \"21\"
          server-id: central
          server-username: CENTRAL_USERNAME
          server-password: CENTRAL_PASSWORD
"
        }
        "csharp" => {
            "      - uses: actions/setup-dotnet@0f4a354dd5547a28c70b7853dbd95d5b67886e73 # v6.1.0
        with:
          dotnet-version: 8.0.x
"
        }
        "ruby" => {
            "      - uses: ruby/setup-ruby@b3aaceaef7e0ee231b499e7b5f49c03fc1d32199 # v1.338.0
        with:
          ruby-version: \"3.4\"
"
        }
        "dart" => {
            "      - uses: dart-lang/setup-dart@cee4e449d4fea02e63936d7de06aebedcd436e91 # v1.9.0
"
        }
        // Rust, PHP and C++ come with the runner.
        _ => "",
    }
}
