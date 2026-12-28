//! `suspect release workflow`: the release manifest as a GitHub Actions
//! workflow.
//!
//! Pushing the release tag checks every package, builds it in a job without
//! any rights, and publishes it from a job that doesn't run the package's
//! code where the registry's tools allow that. Registries with trusted
//! publishing need no stored token.

use std::fmt::Write as _;

use super::publish::{
    PublishTarget, ReleaseManifest, WorkflowArgs, locate, order_problems, parse_manifest,
    publish_order, repository_path,
};
use super::registries::{self, FILES};

const CHECKOUT: &str = "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1";
const UPLOAD: &str = "actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7.0.2";
const DOWNLOAD: &str =
    "actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333 # v8.0.2";

/// Renders the release manifest as a workflow that a release tag starts.
///
/// # Errors
/// The manifest can't be read or its targets have no valid order.
pub fn workflow(args: &WorkflowArgs) -> anyhow::Result<i32> {
    let manifest_path = locate(args.manifest.as_deref())?;
    let manifest = parse_manifest(&manifest_path)?;
    let order = publish_order(&manifest);
    for target in &manifest.targets {
        if let Some(problem) = order_problems(&manifest, target, &order).first() {
            anyhow::bail!("{}: {problem}", target.backend);
        }
    }
    let file = args
        .output
        .as_deref()
        .and_then(|path| path.file_name())
        .map_or_else(|| "this file".into(), |name| name.to_string_lossy());
    let text = render(&manifest, &repository_path(&manifest_path), &order, &file);
    match &args.output {
        Some(path) => {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(path, &text)?;
            eprintln!("wrote {}", path.display());
        }
        None => print!("{text}"),
    }
    Ok(0)
}

fn render(manifest: &ReleaseManifest, path: &str, order: &[String], file: &str) -> String {
    let targets = order
        .iter()
        .filter_map(|backend| manifest.targets.iter().find(|t| &t.backend == backend))
        .collect::<Vec<_>>();
    let mut out = String::from(
        "# Written by `suspect release workflow`. To change it, change the `release`\n\
         # section and run that command again.\n#\n\
         # A release: set the new version in the `release` section, generate the\n\
         # packages, commit them, and push the tag.\n",
    );
    let setup = targets
        .iter()
        .filter_map(|target| {
            let registry = registries::registry(&target.registry)?;
            (!registry.setup.is_empty()).then(|| {
                format!(
                    "# - {} ({}): {}\n",
                    registry.name,
                    target.package,
                    registry.setup.replace("{package}", &target.package)
                )
            })
        })
        .collect::<String>();
    if !setup.is_empty() {
        let _ = write!(
            out,
            "#\n# Once, before the first release. Trust the workflow {file} of this repository\n\
             # with the environment `release`:\n{setup}"
        );
    }
    let tag = manifest.tag.clone().unwrap_or_default();
    // Any version, so that the workflow stays the same from release to release.
    let pattern = tag.replace(&manifest.version, "*");
    let _ = write!(
        out,
        "name: Release

on:
  push:
    tags: [{pattern:?}]

permissions: {{}}

concurrency:
  group: release

jobs:
  check:
    name: Check the packages
    runs-on: ubuntu-latest
    timeout-minutes: 15
    permissions:
      contents: read
    outputs:
      versions: ${{{{ steps.versions.outputs.versions }}}}
    steps:
      - uses: {CHECKOUT}
        with:
          persist-credentials: false
{suspect}      - name: Compare the packages with the tag and the release section
        run: suspect release publish --manifest {path} --tag \"$GITHUB_REF_NAME\"
      - id: versions
        run: |
          suspect release publish --manifest {path} --format json > plan.json
          echo \"versions=$(jq --compact-output '[.targets[] | {{(.backend): .version}}] | add' plan.json)\" >> \"$GITHUB_OUTPUT\"
",
        suspect = install_suspect(),
        path = shell_word(path),
    );
    for target in &targets {
        jobs(&mut out, target);
    }
    let needs = targets
        .iter()
        .map(|target| format!("publish-{}", target.backend))
        .collect::<Vec<_>>()
        .join(", ");
    let _ = write!(
        out,
        "
  release:
    name: Create the GitHub release
    needs: [{needs}]
    runs-on: ubuntu-latest
    timeout-minutes: 10
    permissions:
      contents: write
    steps:
      - env:
          GH_TOKEN: ${{{{ github.token }}}}
          GH_REPO: ${{{{ github.repository }}}}
        run: gh release create \"$GITHUB_REF_NAME\" --verify-tag --generate-notes
"
    );
    out
}

/// The step that installs the suspect that wrote the workflow. A released
/// binary knows its commit, which nobody can move the way a tag can.
fn install_suspect() -> String {
    let action = "      - uses: LukasParke/suspect/.github/actions/suspect";
    let version = env!("CARGO_PKG_VERSION");
    let released = option_env!("GITHUB_REPOSITORY") == Some("LukasParke/suspect")
        && option_env!("GITHUB_REF_TYPE") == Some("tag");
    match option_env!("GITHUB_SHA").filter(|_| released) {
        Some(commit) => {
            format!("{action}@{commit} # v{version}\n        with:\n          version: {version}\n")
        }
        None => format!("{action}@v{version}\n"),
    }
}

/// The build and publish jobs of one package.
fn jobs(out: &mut String, target: &PublishTarget) {
    let id = &target.backend;
    let directory = repository_path(&target.directory);
    let known = registries::registry(&target.registry);
    let name = known.map_or(target.registry.as_str(), |registry| registry.name);
    let toolchain = registries::toolchain(id);
    let standard = known.filter(|_| !target.custom);
    let mut needs = vec!["check".to_owned()];
    needs.extend(
        target
            .depends_on
            .iter()
            .map(|other| format!("publish-{other}")),
    );
    let version = format!("${{{{ fromJSON(needs.check.outputs.versions).{id} }}}}");

    if let Some(registry) = standard {
        needs.push(format!("build-{id}"));
        let _ = write!(
            out,
            "
  build-{id}:
    name: {}
    needs: check
    runs-on: ubuntu-latest
    timeout-minutes: 30
    permissions:
      contents: read
    steps:
      - uses: {CHECKOUT}
        with:
          persist-credentials: false
{toolchain}{}",
            scalar(&format!("Build {}", target.package)),
            run(registry.build, &directory, registry.files, &[]),
        );
        if registry.files {
            let _ = write!(
                out,
                "      - uses: {UPLOAD}
        with:
          name: {id}
          path: {}
          if-no-files-found: error
",
                scalar(&join(&directory, FILES)),
            );
        }
    }

    let permission = known.map_or("contents: read", |registry| registry.permission);
    // A job that only uploads files has no use for the repository.
    let uploads = standard.is_some_and(|registry| registry.files);
    let read = if uploads || permission.starts_with("contents:") {
        ""
    } else {
        "      contents: read\n"
    };
    let _ = write!(
        out,
        "
  publish-{id}:
    name: {}
    needs: [{}]
    runs-on: ubuntu-latest
    timeout-minutes: 60
    environment: release
    permissions:
{read}      {permission}
    steps:
",
        scalar(&format!("Publish {} to {name}", target.package)),
        needs.join(", "),
    );
    let sign_in = known.map_or("", |registry| registry.sign_in);
    let mut env = vec![("VERSION".to_owned(), version)];
    if let Some(registry) = known {
        env.extend(
            registry
                .env
                .iter()
                .map(|(name, value)| ((*name).to_owned(), format!("${{{{ {value} }}}}"))),
        );
    }
    env.extend(
        target
            .secrets
            .iter()
            .map(|name| (name.clone(), format!("${{{{ secrets.{name} }}}}"))),
    );
    match standard {
        // Only the files of the build job: nothing of the package runs here.
        Some(registry) if uploads => {
            let _ = write!(
                out,
                "      - uses: {DOWNLOAD}
        with:
          name: {id}
          path: {FILES}
"
            );
            if registry.upload.is_empty() {
                let _ = write!(
                    out,
                    "{toolchain}{sign_in}{}",
                    run(registry.publish, ".", false, &env)
                );
            } else {
                out.push_str(registry.upload);
            }
        }
        _ => {
            // Only a job that pushes a tag keeps the repository's credentials.
            let keep = permission == "contents: write";
            let command = standard.map_or(target.command.as_str(), |registry| registry.publish);
            let _ = write!(
                out,
                "      - uses: {CHECKOUT}
        with:
          persist-credentials: {keep}
{toolchain}{sign_in}{}",
                run(command, &directory, false, &env)
            );
        }
    }
}

/// A step that runs `command` in `directory`. The shell stops at the first
/// line that fails, so each `&&` part gets its own.
fn run(command: &str, directory: &str, files: bool, env: &[(String, String)]) -> String {
    let mut out = String::from("      - ");
    if directory != "." {
        let _ = write!(out, "working-directory: {}\n        ", scalar(directory));
    }
    if !env.is_empty() {
        out.push_str("env:\n");
        for (name, value) in env {
            let _ = writeln!(out, "          {name}: {value}");
        }
        out.push_str("        ");
    }
    out.push_str("run: |\n");
    if files {
        let _ = writeln!(out, "          mkdir -p {FILES}");
    }
    for line in command.lines().flat_map(|line| line.split(" && ")) {
        let _ = writeln!(out, "          {line}");
    }
    out
}

fn join(directory: &str, name: &str) -> String {
    if directory == "." {
        name.to_owned()
    } else {
        format!("{directory}/{name}")
    }
}

/// A YAML string. JSON's spelling is valid YAML, and plain text needs none.
fn scalar(text: &str) -> String {
    let plain = text.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '.')
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " ./_-@".contains(c));
    if plain {
        text.to_owned()
    } else {
        serde_json::Value::from(text).to_string()
    }
}

/// One word of a shell command.
fn shell_word(text: &str) -> String {
    if text
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "./_-".contains(c))
    {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
#[path = "release_workflow_tests.rs"]
mod tests;
