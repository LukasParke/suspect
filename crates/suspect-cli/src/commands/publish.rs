//! `suspect release publish`: SDK release orchestration.
//!
//! One release manifest declares every SDK target — backend, generated
//! directory, registry, package identity, and the exact publish command.
//! The command then:
//!
//! 1. **Checks cross-backend version consistency.** Every target must carry
//!    the release version, or declare its own with a stated reason.
//! 2. **Preflights the generated artifacts.** The version is read back out
//!    of the real package descriptor each backend emits (package.json,
//!    pyproject.toml, Cargo.toml, pom.xml, composer.json, pubspec.yaml,
//!    the gemspec, the csproj, CMakeLists.txt) so a stale generation is
//!    caught before anything is uploaded. Go modules and Swift packages
//!    carry no in-file version and are verified as tag-versioned.
//! 3. **Emits an ordered plan** grouped by registry, and runs it only when
//!    explicitly asked (`--execute`). A target without its own `publish`
//!    command gets the one its registry needs ([`super::registries`]). Progress is recorded to a state file
//!    so an interrupted multi-registry release resumes instead of
//!    re-publishing what already landed.
//!
//! `suspect release workflow` renders the same manifest as a tag-triggered
//! GitHub Actions workflow.
//!
//! The manifest is the `release` section of `suspect.project.json` (or of
//! any JSON or YAML document passed with `--manifest`). A standalone
//! `release.json` with the fields at the top level is refused with the
//! move to make.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use clap::Args;
use serde::Serialize;

use super::registries;
use crate::ReportFormat;

/// Arguments for the publish orchestration.
#[derive(Debug, Args)]
pub struct PublishArgs {
    /// Release manifest: a document with a `release` section (default:
    /// `suspect.project.json`).
    #[arg(long)]
    pub manifest: Option<PathBuf>,
    /// Print the plan only (the default).
    #[arg(long, conflicts_with = "execute")]
    pub dry_run: bool,
    /// Actually run the publish commands. Publishing is destructive on the
    /// registry, so it never happens without this flag.
    #[arg(long)]
    pub execute: bool,
    /// Resume: skip targets already recorded as published in the state file.
    #[arg(long, requires = "execute")]
    pub resume: bool,
    /// Refuse unless this is the tag of the release (CI passes the tag that
    /// started it).
    #[arg(long)]
    pub tag: Option<String>,
    /// State file recording completed targets.
    #[arg(long, default_value = ".release-state.json")]
    pub state: PathBuf,
    /// Output format for the plan report.
    #[command(flatten)]
    pub report: crate::Report,
}

/// Arguments for workflow rendering.
#[derive(Debug, Args)]
pub struct WorkflowArgs {
    /// Release manifest: a document with a `release` section (default:
    /// `suspect.project.json`).
    #[arg(long)]
    pub manifest: Option<PathBuf>,
    /// Write the workflow here instead of stdout.
    #[arg(short, long)]
    pub output: Option<PathBuf>,
}

/// One SDK publish target.
#[derive(Debug, Clone)]
pub struct PublishTarget {
    /// Backend id (`typescript`, `python`, …).
    pub backend: String,
    /// Generated package directory, relative to the manifest.
    pub directory: PathBuf,
    /// Native package identity.
    pub package: String,
    /// Registry id (`npm`, `pypi`, `maven-central`, …).
    pub registry: String,
    /// The command that builds and publishes the package.
    pub command: String,
    /// Whether the manifest sets the command, instead of the registry's
    /// default.
    pub custom: bool,
    /// GitHub secrets that the workflow passes to a custom command.
    pub secrets: Vec<String>,
    /// Declared version; defaults to the release version.
    pub version: Option<String>,
    /// Why this target's version differs from the release version.
    pub version_skew_reason: Option<String>,
    /// Targets that must publish first.
    pub depends_on: Vec<String>,
}

/// A parsed release manifest.
#[derive(Debug, Clone)]
pub struct ReleaseManifest {
    /// Directory the manifest paths resolve against.
    pub root: PathBuf,
    /// The release version every target must carry.
    pub version: String,
    /// Every SDK target, in manifest order.
    pub targets: Vec<PublishTarget>,
    /// Git tag that triggers the release (informational).
    pub tag: Option<String>,
}

/// One target's preflight verdict.
#[derive(Debug, Clone, Serialize)]
pub struct TargetReport {
    /// Backend id.
    pub backend: String,
    /// Native package identity.
    pub package: String,
    /// Registry id.
    pub registry: String,
    /// Declared version for this target.
    pub version: String,
    /// The descriptor file the version was read from, when it has one.
    pub descriptor: Option<String>,
    /// Version actually present in the descriptor, when readable.
    pub observed_version: Option<String>,
    /// Preflight errors; empty means ready to publish.
    pub errors: Vec<String>,
    /// Advisory notes (tag-versioned targets, declared skew).
    pub notes: Vec<String>,
    /// The command that will run.
    pub command: String,
    /// True when already published in a resumed state file.
    pub already_published: bool,
}

/// The complete publish plan.
#[derive(Debug, Serialize)]
pub struct PublishPlan {
    /// Release version.
    pub version: String,
    /// Git tag for the release.
    pub tag: String,
    /// Targets grouped by registry, in publish order.
    pub order: Vec<String>,
    /// Per-target preflight reports.
    pub targets: Vec<TargetReport>,
    /// Target count.
    pub total: usize,
    /// Ready-to-publish target count.
    pub ready: usize,
}

/// The manifest `--manifest` names, or `suspect.project.json`.
///
/// # Errors
/// No manifest was named and `suspect.project.json` does not exist.
pub fn locate(explicit: Option<&Path>) -> anyhow::Result<PathBuf> {
    if let Some(path) = explicit {
        return Ok(path.to_path_buf());
    }
    let project = Path::new(suspect_config::MANIFEST_NAME);
    if project.is_file() {
        return Ok(project.to_path_buf());
    }
    anyhow::bail!(
        "no release manifest: add a `release` section to {} or pass --manifest",
        suspect_config::MANIFEST_NAME
    )
}

/// Reads the release manifest at `path`.
fn load(path: &Path) -> anyhow::Result<ReleaseManifest> {
    parse_manifest(path)
}

/// Parses the `release` section of the document at `path` (JSON, or YAML
/// by extension). A document with the release fields at the top level
/// (the old standalone `release.json`) is refused with the move to make.
///
/// # Errors
/// IO or schema failures with the offending field named.
pub fn parse_manifest(path: &Path) -> anyhow::Result<ReleaseManifest> {
    let bytes = std::fs::read(path).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
    let value: serde_json::Value = super::structured::parse(path, &bytes).map_err(|e| {
        let kind = if super::structured::is_yaml(path) {
            "YAML"
        } else {
            "JSON"
        };
        anyhow::anyhow!("{}: invalid {kind}: {e}", path.display())
    })?;
    let root = path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let Some(release) = value.get("release") else {
        if value.get("entry").is_none() && value.get("targets").is_some() {
            anyhow::bail!(
                "{}: a standalone release manifest is not read; move its fields under \
                 `release` in {} (paths stay relative to the manifest)",
                path.display(),
                suspect_config::MANIFEST_NAME
            );
        }
        anyhow::bail!(
            "{}: the project manifest has no `release` section",
            path.display()
        );
    };
    release_from_value(release, root).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))
}

/// Reads one `release` section; keys outside the schema table are errors.
///
/// # Errors
/// A missing required field, or an unknown key.
pub fn release_from_value(
    value: &serde_json::Value,
    root: PathBuf,
) -> anyhow::Result<ReleaseManifest> {
    use suspect_config::schema::{RELEASE_FIELDS, RELEASE_TARGET_FIELDS, Setting};
    let unknown = |object: &serde_json::Value, fields: &[Setting], at: &str| {
        let Some(map) = object.as_object() else {
            anyhow::bail!("{at} must be an object");
        };
        for key in map.keys() {
            anyhow::ensure!(
                fields.iter().any(|f| f.path == key),
                "{at}: unknown key `{key}`"
            );
        }
        Ok(())
    };
    unknown(value, RELEASE_FIELDS, "`release`")?;
    let version = value
        .get("version")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow::anyhow!("release manifest `version` is required"))?
        .to_owned();
    let tag = value
        .get("tag")
        .and_then(|v| v.as_str())
        .map(str::to_owned)
        .or_else(|| Some(format!("v{version}")));
    let targets_value = value
        .get("targets")
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow::anyhow!("release manifest `targets` array is required"))?;

    let mut targets = Vec::new();
    for (index, entry) in targets_value.iter().enumerate() {
        unknown(
            entry,
            RELEASE_TARGET_FIELDS,
            &format!("release manifest target #{index}"),
        )?;
        let field = |name: &str| -> anyhow::Result<String> {
            entry
                .get(name)
                .and_then(|v| v.as_str())
                .map(str::to_owned)
                .ok_or_else(|| {
                    anyhow::anyhow!("release manifest target #{index} is missing `{name}`")
                })
        };
        let text = |name: &str| entry.get(name).and_then(|v| v.as_str()).map(str::to_owned);
        let list = |name: &str| -> Vec<String> {
            entry
                .get(name)
                .and_then(|v| v.as_array())
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|v| v.as_str())
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default()
        };
        // `gen session` calls the same backend `typescript-http`.
        let backend = field("backend")?;
        let backend = backend.strip_suffix("-http").unwrap_or(&backend).to_owned();
        let directory = field("directory")?;
        let registry = match text("registry")
            .or_else(|| registries::usual(&backend).map(str::to_owned))
        {
            Some(registry) => registry,
            None => anyhow::bail!(
                "release manifest target #{index} is missing `registry`: {backend} packages have no usual one"
            ),
        };
        let custom = text("publish");
        let command = match &custom {
            Some(command) => command.clone(),
            None => default_command(&registry, &directory)
                .map_err(|e| anyhow::anyhow!("release manifest target #{index}: {e}"))?,
        };
        targets.push(PublishTarget {
            directory: root.join(directory),
            package: field("package")?,
            command,
            custom: custom.is_some(),
            secrets: list("secrets"),
            depends_on: list("depends_on"),
            registry,
            backend,
            version: entry
                .get("version")
                .and_then(|v| v.as_str())
                .map(str::to_owned),
            version_skew_reason: entry
                .get("version_skew_reason")
                .and_then(|v| v.as_str())
                .map(str::to_owned),
        });
    }
    Ok(ReleaseManifest {
        root,
        version,
        targets,
        tag,
    })
}

/// Builds and publishes a package with the registry's own commands.
fn default_command(registry: &str, directory: &str) -> Result<String, String> {
    let publish = registries::publish_command(registry, directory)?;
    Ok(match registries::registry(registry) {
        Some(known) => format!("{} && {publish}", known.build),
        None => publish.to_owned(),
    })
}

/// A path as the repository sees it: relative to the current directory, with
/// `/`, and `.` for the directory itself.
pub(crate) fn repository_path(path: &Path) -> String {
    let here = std::env::current_dir().unwrap_or_default();
    let path = path.strip_prefix(&here).unwrap_or(path);
    let parts = path
        .components()
        .filter(|part| !matches!(part, std::path::Component::CurDir))
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    match parts.join("/") {
        path if path.is_empty() => ".".to_owned(),
        path => path.replace("//", "/"),
    }
}

/// The package descriptor a backend emits, and how its version is declared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionSource {
    /// A file carrying an explicit version string.
    File {
        /// The descriptor file the version was read from.
        path: PathBuf,
        /// The version the descriptor declares.
        version: String,
    },
    /// No in-file version: the release tag *is* the version (Go modules,
    /// Swift and Composer packages, Terraform providers).
    Tag,
}

/// Locates and reads a backend's package descriptor version.
///
/// # Errors
/// Returns a message naming the missing descriptor.
pub fn descriptor_version(backend: &str, dir: &Path) -> anyhow::Result<VersionSource> {
    let read = |name: &str| -> anyhow::Result<String> {
        std::fs::read_to_string(dir.join(name))
            .map_err(|e| anyhow::anyhow!("{}: {e}", dir.join(name).display()))
    };
    let json_version = |text: &str| -> Option<String> {
        let value: serde_json::Value = serde_json::from_str(text).ok()?;
        value
            .get("version")
            .and_then(|v| v.as_str())
            .map(str::to_owned)
    };
    let tagged = |text: &str, key: &str| -> Option<String> {
        // `key = "1.2.3"` (Cargo.toml, pyproject.toml, gemspec)
        for line in text.lines() {
            let line = line.trim();
            if let Some(rest) = line.strip_prefix(key) {
                let rest = rest.trim_start().trim_start_matches('=').trim();
                let value = rest.trim_matches(|c| c == '"' || c == '\'' || c == ',');
                if !value.is_empty() {
                    return Some(value.to_owned());
                }
            }
        }
        None
    };
    let xml_version = |text: &str| -> Option<String> {
        // The first <version> after the project coordinates.
        let artifact = text.find("<artifactId>")?;
        text[artifact..]
            .split_once("<version>")
            .and_then(|(_, rest)| rest.split_once("</version>"))
            .map(|(value, _)| value.trim().to_owned())
    };

    let source = match backend {
        "typescript" => VersionSource::File {
            path: dir.join("package.json"),
            version: json_version(&read("package.json")?)
                .ok_or_else(|| anyhow::anyhow!("package.json has no `version`"))?,
        },
        "python" => {
            let text = read("pyproject.toml")?;
            let version = tagged(&text, "version")
                .ok_or_else(|| anyhow::anyhow!("pyproject.toml has no `version`"))?;
            VersionSource::File {
                path: dir.join("pyproject.toml"),
                version,
            }
        }
        "rust" => {
            let text = read("Cargo.toml")?;
            let version = tagged(&text, "version")
                .ok_or_else(|| anyhow::anyhow!("Cargo.toml has no `version`"))?;
            VersionSource::File {
                path: dir.join("Cargo.toml"),
                version,
            }
        }
        "java" | "kotlin" => {
            let text = read("pom.xml")?;
            let version = xml_version(&text)
                .ok_or_else(|| anyhow::anyhow!("pom.xml has no project `<version>`"))?;
            VersionSource::File {
                path: dir.join("pom.xml"),
                version,
            }
        }
        "csharp" => {
            let project = find_csproj(dir)?;
            let text = std::fs::read_to_string(&project)?;
            let version = text
                .split_once("<PackageVersion>")
                .and_then(|(_, rest)| rest.split_once("</PackageVersion>"))
                .map(|(value, _)| value.trim().to_owned())
                .or_else(|| {
                    text.split_once("<Version>")
                        .and_then(|(_, rest)| rest.split_once("</Version>"))
                        .map(|(value, _)| value.trim().to_owned())
                })
                .ok_or_else(|| {
                    anyhow::anyhow!("{} has no <PackageVersion>/<Version>", project.display())
                })?;
            VersionSource::File {
                path: project,
                version,
            }
        }
        "ruby" => {
            let gemspec = find_extension(dir, "gemspec")?;
            let text = std::fs::read_to_string(&gemspec)?;
            let version = text
                .split_once(".version")
                .and_then(|(_, rest)| {
                    rest.split_once('"')
                        .and_then(|(_, tail)| tail.split_once('"'))
                })
                .map(|(value, _)| value.to_owned())
                .ok_or_else(|| anyhow::anyhow!("{} has no version", gemspec.display()))?;
            VersionSource::File {
                path: gemspec,
                version,
            }
        }
        // Packagist takes the version from the tag, so generated packages
        // leave it out of composer.json.
        "php" => match json_version(&read("composer.json")?) {
            Some(version) => VersionSource::File {
                path: dir.join("composer.json"),
                version,
            },
            None => VersionSource::Tag,
        },
        "dart" => {
            let text = read("pubspec.yaml")?;
            let version = text
                .lines()
                .map(str::trim)
                .find_map(|line| line.strip_prefix("version:"))
                .map(|rest| rest.trim().to_owned())
                .ok_or_else(|| anyhow::anyhow!("pubspec.yaml has no `version`"))?;
            VersionSource::File {
                path: dir.join("pubspec.yaml"),
                version,
            }
        }
        "cpp" => {
            let text = read("CMakeLists.txt")?;
            // The `project(<name> VERSION <x.y.z> ...)` line declares the
            // package version; other VERSION tokens (e.g.
            // `cmake_minimum_required(VERSION 3.24)`) are unrelated.
            let version = text
                .lines()
                .find(|l| l.trim_start().starts_with("project("))
                .and_then(|l| l.split_once("VERSION"))
                .and_then(|(_, rest)| rest.split_whitespace().next())
                .map(str::to_owned)
                .ok_or_else(|| anyhow::anyhow!("CMakeLists.txt has no project VERSION"))?;
            VersionSource::File {
                path: dir.join("CMakeLists.txt"),
                version,
            }
        }
        // These are versioned by their release tag.
        "go" | "swift" | "terraform" => VersionSource::Tag,
        other => {
            return Err(anyhow::anyhow!(
                "unknown backend `{other}`: no descriptor mapping"
            ));
        }
    };
    Ok(source)
}

fn find_csproj(dir: &Path) -> anyhow::Result<PathBuf> {
    find_extension(dir, "csproj")
}

fn find_extension(dir: &Path, extension: &str) -> anyhow::Result<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| anyhow::anyhow!("{}: {e}", dir.display()))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|e| e.to_str()) == Some(extension))
        .collect();
    // Prefer a non-example project when several exist (C# ships both).
    found.sort_by_key(|path| {
        path.file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.starts_with("Examples"))
            .unwrap_or(false)
    });
    found
        .into_iter()
        .next()
        .ok_or_else(|| anyhow::anyhow!("no .{extension} in {}", dir.display()))
}

/// Builds the publish plan: version consistency plus artifact preflight.
///
/// # Errors
/// Manifest IO and descriptor read failures are captured per target.
pub fn build_plan(manifest: &ReleaseManifest, published: &BTreeMap<String, String>) -> PublishPlan {
    let order = publish_order(manifest);
    let mut reports = Vec::new();
    for target in &manifest.targets {
        let mut errors = order_problems(manifest, target, &order);
        let mut notes = Vec::new();

        // Cross-backend version consistency.
        let declared = target
            .version
            .clone()
            .unwrap_or_else(|| manifest.version.clone());
        if target.version.is_some() && target.version != Some(manifest.version.clone()) {
            match &target.version_skew_reason {
                Some(reason) => notes.push(format!(
                    "version skew ({declared} vs release {}): {reason}",
                    manifest.version
                )),
                None => errors.push(format!(
                    "version {declared} differs from the release version {} without a version_skew_reason",
                    manifest.version
                )),
            }
        }

        // Artifact preflight: the generated descriptor must carry the version.
        let mut descriptor = None;
        let mut observed = None;
        match descriptor_version(&target.backend, &target.directory) {
            Ok(VersionSource::Tag) => {
                notes.push("versioned by the release tag (no in-file version)".to_owned());
            }
            Ok(VersionSource::File { path, version }) => {
                descriptor = Some(
                    path.strip_prefix(&manifest.root)
                        .unwrap_or(&path)
                        .display()
                        .to_string(),
                );
                observed = Some(version.clone());
                if version != declared {
                    errors.push(format!(
                        "{} declares {version}, manifest says {declared}: regenerate before publishing",
                        path.display()
                    ));
                }
            }
            Err(e) => errors.push(e.to_string()),
        }

        let already_published = published.get(&target.backend).cloned() == Some(declared.clone());

        reports.push(TargetReport {
            backend: target.backend.clone(),
            package: target.package.clone(),
            registry: target.registry.clone(),
            version: declared,
            descriptor,
            observed_version: observed,
            errors,
            notes,
            command: target.command.clone(),
            already_published,
        });
    }

    let ready = reports.iter().filter(|r| r.errors.is_empty()).count();
    let total = reports.len();
    PublishPlan {
        version: manifest.version.clone(),
        tag: manifest.tag.clone().unwrap_or_default(),
        order,
        targets: reports,
        total,
        ready,
    }
}

/// What makes it impossible to publish a target in a valid order.
pub(crate) fn order_problems(
    manifest: &ReleaseManifest,
    target: &PublishTarget,
    order: &[String],
) -> Vec<String> {
    let mut problems = Vec::new();
    let same = |other: &&PublishTarget| other.backend == target.backend;
    if manifest.targets.iter().filter(same).count() > 1 {
        problems.push(format!(
            "two targets have the backend `{}`: give the second one its own manifest",
            target.backend
        ));
    }
    let place = |backend: &str| order.iter().position(|placed| placed == backend);
    for dependency in &target.depends_on {
        match place(dependency) {
            None => problems.push(format!(
                "depends_on `{dependency}` is not a declared target"
            )),
            Some(other) if Some(other) >= place(&target.backend) => {
                problems.push(format!("depends_on `{dependency}` is part of a cycle"))
            }
            Some(_) => {}
        }
    }
    problems
}

/// Orders targets: registry groups in first-appearance order, except that
/// `depends_on` always comes first. A cycle is broken by manifest order, and
/// preflight reports it.
#[must_use]
pub fn publish_order(manifest: &ReleaseManifest) -> Vec<String> {
    let first_of = |registry: &str| {
        manifest
            .targets
            .iter()
            .position(|target| target.registry == registry)
    };
    let mut remaining = manifest.targets.iter().collect::<Vec<_>>();
    remaining.sort_by_key(|target| first_of(&target.registry));
    let mut order: Vec<String> = Vec::new();
    while !remaining.is_empty() {
        let next = remaining
            .iter()
            .position(|target| {
                target
                    .depends_on
                    .iter()
                    .all(|dependency| !remaining.iter().any(|other| &other.backend == dependency))
            })
            .unwrap_or(0);
        order.push(remaining.remove(next).backend.clone());
    }
    order
}

/// Loads previously published targets from a state file.
///
/// # Errors
/// Returns an empty map for a missing file; surfaces malformed state.
pub fn load_state(path: &Path) -> anyhow::Result<BTreeMap<String, String>> {
    if !path.exists() {
        return Ok(BTreeMap::new());
    }
    let text = std::fs::read_to_string(path)?;
    serde_json::from_str(&text).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))
}

/// Records published targets to the state file.
///
/// # Errors
/// Filesystem failures.
pub fn save_state(path: &Path, published: &BTreeMap<String, String>) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(
        path,
        format!("{}\n", serde_json::to_string_pretty(published)?),
    )?;
    Ok(())
}

/// Runs the publish orchestration.
///
/// # Errors
/// Manifest, descriptor, or command failures.
pub fn publish(args: &PublishArgs) -> anyhow::Result<i32> {
    let manifest = load(&locate(args.manifest.as_deref())?)?;
    if let (Some(given), Some(tag)) = (&args.tag, &manifest.tag) {
        anyhow::ensure!(
            given == tag,
            "the tag is `{given}`, but the release section describes `{tag}`"
        );
    }
    let published = if args.resume {
        load_state(&args.state)?
    } else {
        BTreeMap::new()
    };
    let plan = build_plan(&manifest, &published);

    match args.report.format {
        ReportFormat::Json => println!("{}", serde_json::to_string_pretty(&plan)?),
        ReportFormat::Text => render_text(&plan),
    }

    let blocked = plan.targets.iter().find(|t| !t.errors.is_empty());
    if let Some(blocked) = blocked {
        eprintln!(
            "publish blocked: {} target(s) failed preflight (first: {} — {})",
            plan.targets.iter().filter(|t| !t.errors.is_empty()).count(),
            blocked.backend,
            blocked.errors.join("; ")
        );
        return Ok(1);
    }

    if !args.execute {
        eprintln!(
            "dry run: {} target(s) ready; re-run with --execute to publish (nothing was uploaded)",
            plan.ready
        );
        return Ok(0);
    }

    // Execute in plan order; record each completed target.
    let mut state = published;
    for backend in &plan.order {
        let Some(target) = manifest.targets.iter().find(|t| &t.backend == backend) else {
            continue;
        };
        let declared = target
            .version
            .clone()
            .unwrap_or_else(|| manifest.version.clone());
        if state.get(backend) == Some(&declared) {
            eprintln!("skip {}: already published as {declared}", target.backend);
            continue;
        }
        eprintln!(
            "publishing {} {} to {}",
            target.backend, target.package, target.registry
        );
        let files = target.directory.join(registries::FILES);
        if !target.custom && registries::registry(&target.registry).is_some_and(|r| r.files) {
            // Only what this run builds may be uploaded.
            if files.exists() {
                std::fs::remove_dir_all(&files)?;
            }
            std::fs::create_dir_all(&files)?;
        }
        // The defaults are written for a POSIX shell.
        let status = if target.custom {
            host_shell(&target.command)
        } else {
            shell("sh", "-c", &target.command)
        }
        .current_dir(&target.directory)
        .env("VERSION", &declared)
        .status()
        .map_err(|e| anyhow::anyhow!("{}: {e}", target.command))?;
        if !status.success() {
            eprintln!(
                "publish failed for {} — stopping; rerun with --resume",
                target.backend
            );
            save_state(&args.state, &state)?;
            return Ok(1);
        }
        state.insert(target.backend.clone(), declared);
        save_state(&args.state, &state)?;
    }
    eprintln!("published {} target(s)", plan.ready);
    Ok(0)
}

/// The host shell running a target's publish command: `sh -c` on Unix,
/// `cmd /C` on Windows (where `sh` exists only with Git Bash on `PATH`).
fn host_shell(command: &str) -> std::process::Command {
    let (shell, flag) = if cfg!(windows) {
        ("cmd", "/C")
    } else {
        ("sh", "-c")
    };
    self::shell(shell, flag, command)
}

fn shell(shell: &str, flag: &str, command: &str) -> std::process::Command {
    let mut process = std::process::Command::new(shell);
    process.arg(flag).arg(command);
    process
}

fn render_text(plan: &PublishPlan) {
    println!("release {} (tag {})", plan.version, plan.tag);
    println!();
    for backend in &plan.order {
        let Some(target) = plan.targets.iter().find(|t| &t.backend == backend) else {
            continue;
        };
        let status = if !target.errors.is_empty() {
            "BLOCKED"
        } else if target.already_published {
            "already"
        } else {
            "ready"
        };
        println!(
            "  {status:>8}  {:<11} {:<28} {} {}",
            target.backend, target.package, target.registry, target.version
        );
        for note in &target.notes {
            println!("            note: {note}");
        }
        for error in &target.errors {
            println!("            error: {error}");
        }
    }
    println!();
    println!("{}/{} target(s) ready", plan.ready, plan.total);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest_with(entries: &str) -> ReleaseManifest {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("suspect.project.json");
        std::fs::write(
            &path,
            format!(r#"{{"release": {{"version": "1.4.0", "targets": [{entries}]}}}}"#),
        )
        .unwrap();
        parse_manifest(&path).unwrap()
    }

    #[test]
    fn publish_commands_run_in_the_host_shell_and_report_their_status() {
        // `exit N` means the same in `sh -c` and `cmd /C`.
        assert!(host_shell("exit 0").status().unwrap().success());
        assert_eq!(host_shell("exit 3").status().unwrap().code(), Some(3));
    }

    #[test]
    fn version_skew_requires_a_stated_reason() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("composer.json"),
            r#"{"name": "acme/sdk", "version": "1.2.0"}"#,
        )
        .unwrap();
        let manifest = ReleaseManifest {
            root: dir.path().to_path_buf(),
            version: "1.4.0".to_owned(),
            tag: Some("v1.4.0".to_owned()),
            targets: vec![PublishTarget {
                backend: "php".to_owned(),
                directory: dir.path().to_path_buf(),
                package: "acme/sdk".to_owned(),
                registry: "packagist".to_owned(),
                command: "composer publish".to_owned(),
                custom: true,
                secrets: Vec::new(),
                version: Some("1.2.0".to_owned()),
                version_skew_reason: None,
                depends_on: Vec::new(),
            }],
        };
        let plan = build_plan(&manifest, &BTreeMap::new());
        assert!(
            plan.targets[0]
                .errors
                .iter()
                .any(|e| e.contains("version_skew_reason"))
        );

        // With a reason, the skew is a note, not an error.
        let mut explained = manifest.clone();
        explained.targets[0].version_skew_reason = Some("PHP SDK lags the release line".to_owned());
        let plan = build_plan(&explained, &BTreeMap::new());
        assert!(plan.targets[0].errors.is_empty(), "{:?}", plan.targets[0]);
        assert!(plan.targets[0].notes.iter().any(|n| n.contains("skew")));
    }

    #[test]
    fn stale_generation_is_caught_before_publishing() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"name": "@acme/sdk", "version": "0.9.0"}"#,
        )
        .unwrap();
        let manifest = ReleaseManifest {
            root: dir.path().to_path_buf(),
            version: "1.4.0".to_owned(),
            tag: None,
            targets: vec![PublishTarget {
                backend: "typescript".to_owned(),
                directory: dir.path().to_path_buf(),
                package: "@acme/sdk".to_owned(),
                registry: "npm".to_owned(),
                command: "npm publish".to_owned(),
                custom: true,
                secrets: Vec::new(),
                version: None,
                version_skew_reason: None,
                depends_on: Vec::new(),
            }],
        };
        let plan = build_plan(&manifest, &BTreeMap::new());
        assert_eq!(plan.targets[0].observed_version.as_deref(), Some("0.9.0"));
        assert!(
            plan.targets[0]
                .errors
                .iter()
                .any(|e| e.contains("regenerate before publishing")),
            "{:?}",
            plan.targets[0]
        );
    }

    #[test]
    fn go_and_swift_are_tag_versioned() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = ReleaseManifest {
            root: dir.path().to_path_buf(),
            version: "1.4.0".to_owned(),
            tag: None,
            targets: ["go", "swift"]
                .into_iter()
                .map(|backend| PublishTarget {
                    backend: backend.to_owned(),
                    directory: dir.path().to_path_buf(),
                    package: "acme".to_owned(),
                    registry: "internal".to_owned(),
                    command: "git tag".to_owned(),
                    custom: true,
                    secrets: Vec::new(),
                    version: None,
                    version_skew_reason: None,
                    depends_on: Vec::new(),
                })
                .collect(),
        };
        let plan = build_plan(&manifest, &BTreeMap::new());
        for target in &plan.targets {
            assert!(target.errors.is_empty(), "{target:?}");
            assert!(target.notes.iter().any(|n| n.contains("release tag")));
        }
    }

    #[test]
    fn depends_on_orders_publishing() {
        let manifest = manifest_with(
            r#"
        {"backend": "typescript", "directory": "a", "package": "p", "registry": "npm", "publish": "npm publish", "depends_on": ["python"]},
        {"backend": "python", "directory": "b", "package": "p", "registry": "npm", "publish": "twine upload"}
        "#,
        );
        let order = publish_order(&manifest);
        assert_eq!(
            order,
            vec!["python".to_owned(), "typescript".to_owned()],
            "dependency publishes first"
        );
    }

    #[test]
    fn a_dependency_in_another_registry_publishes_first_and_a_cycle_is_an_error() {
        let manifest = manifest_with(
            r#"
        {"backend": "terraform", "directory": "a", "package": "p", "publish": "goreleaser release", "depends_on": ["go"]},
        {"backend": "go", "directory": "b", "package": "p"}
        "#,
        );
        assert_eq!(publish_order(&manifest), ["go", "terraform"]);
        let manifest = manifest_with(
            r#"
        {"backend": "python", "directory": "a", "package": "p", "depends_on": ["ruby"]},
        {"backend": "ruby", "directory": "b", "package": "p", "depends_on": ["python"]}
        "#,
        );
        let plan = build_plan(&manifest, &BTreeMap::new());
        assert!(
            plan.targets
                .iter()
                .any(|t| t.errors.iter().any(|e| e.contains("cycle"))),
            "{plan:?}"
        );
    }

    #[test]
    fn known_registries_need_no_command_and_others_say_so() {
        let manifest = manifest_with(
            r#"
        {"backend": "typescript-http", "directory": "sdk/ts", "package": "@acme/sdk"},
        {"backend": "go", "directory": "sdk/go", "package": "example.com/sdk"}
        "#,
        );
        assert_eq!(manifest.targets[0].backend, "typescript");
        assert_eq!(manifest.targets[0].registry, "npm");
        assert!(
            manifest.targets[0]
                .command
                .ends_with("npm publish ./release-files/*.tgz --access public")
        );
        assert!(
            manifest.targets[1]
                .command
                .contains("git push origin \"$tag\""),
            "{}",
            manifest.targets[1].command
        );
        for (target, message) in [
            (
                r#"{"backend": "php", "directory": "sdk/php", "package": "a/b"}"#,
                "only from the root of a repository",
            ),
            (
                r#"{"backend": "typescript", "directory": "a", "package": "p", "registry": "internal"}"#,
                "no publish command for the registry `internal`",
            ),
            (
                r#"{"backend": "cpp", "directory": "a", "package": "p"}"#,
                "missing `registry`",
            ),
        ] {
            let value: serde_json::Value =
                serde_json::from_str(&format!(r#"{{"version": "1.0.0", "targets": [{target}]}}"#))
                    .unwrap();
            let error = release_from_value(&value, PathBuf::from("."))
                .unwrap_err()
                .to_string();
            assert!(error.contains(message), "{error}");
        }
    }

    #[test]
    fn a_composer_package_without_a_version_takes_it_from_the_tag() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("composer.json"), r#"{"name": "a/b"}"#).unwrap();
        assert_eq!(
            descriptor_version("php", dir.path()).unwrap(),
            VersionSource::Tag
        );
        assert_eq!(
            descriptor_version("terraform", dir.path()).unwrap(),
            VersionSource::Tag
        );
    }

    #[test]
    fn registry_groups_publish_in_first_appearance_order() {
        let manifest = manifest_with(
            r#"
        {"backend": "typescript", "directory": "a", "package": "p", "registry": "npm", "publish": "x"},
        {"backend": "python", "directory": "b", "package": "p", "registry": "pypi", "publish": "x"},
        {"backend": "ruby", "directory": "c", "package": "p", "registry": "npm", "publish": "x"}
        "#,
        );
        assert_eq!(
            publish_order(&manifest),
            vec![
                "typescript".to_owned(),
                "ruby".to_owned(),
                "python".to_owned()
            ]
        );
    }

    #[test]
    fn resumed_targets_are_reported_as_published() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("package.json"), r#"{"version": "1.4.0"}"#).unwrap();
        let manifest = ReleaseManifest {
            root: dir.path().to_path_buf(),
            version: "1.4.0".to_owned(),
            tag: None,
            targets: vec![PublishTarget {
                backend: "typescript".to_owned(),
                directory: dir.path().to_path_buf(),
                package: "p".to_owned(),
                registry: "npm".to_owned(),
                command: "npm publish".to_owned(),
                custom: true,
                secrets: Vec::new(),
                version: None,
                version_skew_reason: None,
                depends_on: Vec::new(),
            }],
        };
        let published = BTreeMap::from([("typescript".to_owned(), "1.4.0".to_owned())]);
        let plan = build_plan(&manifest, &published);
        assert!(plan.targets[0].already_published);
        assert!(plan.targets[0].errors.is_empty());
    }

    const TARGET: &str = r#"{"backend": "typescript", "directory": "sdk/ts", "package": "@acme/sdk", "registry": "npm", "publish": "npm publish"}"#;

    #[test]
    fn the_project_manifest_release_section_is_the_release_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("suspect.project.json");
        std::fs::write(
            &project,
            format!(
                r#"{{"version": 1, "entry": "openapi.yaml", "release": {{"version": "1.4.0", "targets": [{TARGET}]}}}}"#
            ),
        )
        .unwrap();
        let manifest = parse_manifest(&project).unwrap();
        assert_eq!(manifest.version, "1.4.0");
        assert_eq!(manifest.tag.as_deref(), Some("v1.4.0"));
        assert_eq!(
            manifest.targets[0].directory,
            dir.path().join("sdk/ts"),
            "paths resolve from the project directory"
        );
        // The old standalone form is refused with the move to make.
        let standalone = dir.path().join("release.json");
        std::fs::write(
            &standalone,
            format!(r#"{{"version": "1.4.0", "targets": [{TARGET}]}}"#),
        )
        .unwrap();
        let error = parse_manifest(&standalone).unwrap_err().to_string();
        assert!(
            error.contains(
                "a standalone release manifest is not read; move its fields under `release`"
            ),
            "{error}"
        );
    }

    #[test]
    fn a_yaml_release_manifest_parses() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("release.yaml");
        std::fs::write(
            &path,
            "release:\n  version: 1.4.0\n  targets:\n    - backend: python\n      directory: sdk/py\n      package: acme\n      registry: pypi\n      publish: twine upload dist/*\n",
        )
        .unwrap();
        let manifest = parse_manifest(&path).unwrap();
        assert_eq!(manifest.version, "1.4.0");
        assert_eq!(manifest.targets[0].registry, "pypi");
    }

    #[test]
    fn the_release_section_is_closed_and_required() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("suspect.project.json");
        std::fs::write(
            &project,
            r#"{"version": 1, "entry": "openapi.yaml", "release": {"version": "1", "targets": [], "tags": "v1"}}"#,
        )
        .unwrap();
        let error = parse_manifest(&project).unwrap_err().to_string();
        assert!(error.contains("unknown key `tags`"), "{error}");
        std::fs::write(&project, r#"{"version": 1, "entry": "openapi.yaml"}"#).unwrap();
        let error = parse_manifest(&project).unwrap_err().to_string();
        assert!(error.contains("no `release` section"), "{error}");
    }

    #[test]
    fn state_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state.json");
        assert!(load_state(&state).unwrap().is_empty());
        let mut published = BTreeMap::new();
        published.insert("python".to_owned(), "1.4.0".to_owned());
        save_state(&state, &published).unwrap();
        assert_eq!(load_state(&state).unwrap(), published);
    }
}
