//! `suspect ci`: one gate across a whole workspace.
//!
//! Discovers every `suspect.project.json` beneath a root and runs the stages
//! that are configured: the check pass (`suspect check`), contract drift,
//! breaking against a baseline, generated-artifact drift, and contract
//! tests. One failing service does not hide the state of
//! the other nine — and the aggregate is reported per project so a CI log
//! reads as a service-by-service scorecard.

use std::path::{Path, PathBuf};

use clap::{Args, ValueEnum};
use serde::Serialize;

use super::project::{self, ProjectManifest};
use crate::ReportFormat;

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
enum Stage {
    Check,
    Validate,
    Lint,
    Contract,
    Breaking,
    Codegen,
    Test,
}

/// One CI run.
#[derive(Debug, Args)]
pub struct CiArgs {
    /// Root to search for projects.
    #[arg(default_value = ".")]
    root: PathBuf,
    /// Git ref each project is compared against for breaking changes
    /// (default: `diff.baseline` from `.suspect.yaml`, or `SUSPECT_GIT_BASE`).
    #[arg(long, value_name = "REF")]
    baseline: Option<String>,
    /// Require these stages (repeatable). Missing inputs block the gate.
    #[arg(long = "stage", value_name = "NAME", value_enum)]
    stages: Vec<Stage>,
    /// Skip contract tests (they may need a live server).
    #[arg(long)]
    skip_tests: bool,
    /// Build every project before gating it: overlays, publication,
    /// validation, contract, docs and SDK generation, then the gate. One
    /// command from a clean checkout to a verified workspace.
    #[arg(long)]
    build: bool,
    /// Output format for the aggregate report.
    #[command(flatten)]
    pub report: crate::Report,
}

/// Whether a stage ran and what it established.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StageStatus {
    /// Ran successfully.
    Passed,
    /// Ran and failed.
    Failed,
    /// Not configured, disabled or blocked by a previous build failure.
    Skipped,
    /// Insufficient evidence to clear a required check.
    Unknown,
}

/// One stage's outcome for one project.
#[derive(Debug, Clone, Serialize)]
pub struct StageResult {
    /// Stage name.
    pub stage: String,
    /// The stage's verdict, including checks that did not run.
    pub status: StageStatus,
    /// True only for an executed, passing check.
    pub passed: bool,
    /// Findings at Error or above.
    pub errors: usize,
    /// Findings below Error.
    pub warnings: usize,
    /// One-line summary.
    pub summary: String,
}

/// One project's outcome.
#[derive(Debug, Clone, Serialize)]
pub struct ProjectResult {
    /// Project name from its manifest.
    pub name: String,
    /// Manifest path.
    pub manifest: String,
    /// Stage outcomes in run order.
    pub stages: Vec<StageResult>,
}

impl ProjectResult {
    /// At least one stage passed and no required result failed or is unknown.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.stages.iter().any(|stage| stage.passed)
            && self
                .stages
                .iter()
                .all(|stage| matches!(stage.status, StageStatus::Passed | StageStatus::Skipped))
    }

    /// Total errors across stages.
    #[must_use]
    pub fn errors(&self) -> usize {
        self.stages.iter().map(|s| s.errors).sum()
    }
}

/// The aggregate report.
#[derive(Debug, Serialize)]
pub struct CiReport {
    /// Format identifier.
    pub format: String,
    /// Root searched.
    pub root: String,
    /// Per-project outcomes.
    pub projects: Vec<ProjectResult>,
    /// Projects that passed every configured stage.
    pub passed: usize,
    /// Projects with at least one failing stage.
    pub failed: usize,
}

/// Format identifier.
const FORMAT: &str = "suspect.ci.v1";

/// Every `suspect.project.json` beneath `root`, sorted.
#[must_use]
pub fn discover_projects(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    collect(root, 0, &mut found);
    found.sort();
    found
}

fn collect(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    // Bounded so a mis-aimed root cannot walk the whole filesystem.
    if depth > 8 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            // Skip dependency and VCS directories, which are never projects.
            if matches!(
                name.as_str(),
                "node_modules" | "target" | ".git" | "vendor" | "dist" | "build" | ".next"
            ) {
                continue;
            }
            collect(&path, depth + 1, out);
        } else if name == "suspect.project.json" {
            out.push(path);
        }
    }
}

/// Runs the gate.
///
/// # Errors
/// Manifest or IO failures; a failing stage is reported, not raised.
pub fn ci(args: &CiArgs) -> anyhow::Result<i32> {
    anyhow::ensure!(
        !(args.skip_tests && args.stages.contains(&Stage::Test)),
        "ci: --stage test conflicts with --skip-tests"
    );
    // Lexical, like `project build` and SDK generation (which keep an
    // entry's spelling so relative references resolve from it): a
    // canonicalized root would spell the same spec differently (`\\?\`, 8.3
    // short names, symlinks) and the codegen drift check would compare
    // artifacts recording a different source URI.
    let root = std::path::absolute(&args.root).unwrap_or_else(|_| args.root.clone());
    let projects = discover_projects(&root);
    if projects.is_empty() {
        eprintln!(
            "ci: no suspect.project.json found under {} (run `suspect project init` in a service)",
            root.display()
        );
        return Ok(2);
    }
    let wanted: Vec<_> = Stage::value_variants()
        .iter()
        .copied()
        .filter(|stage| {
            if args.stages.is_empty() {
                !matches!(stage, Stage::Validate | Stage::Lint)
            } else {
                args.stages.contains(stage)
            }
        })
        .collect();

    // A machine-readable run emits exactly one document: stage chatter is
    // redirected away so a CI consumer can parse stdout directly.
    let machine_readable = !matches!(args.report.format, ReportFormat::Text);
    let _silence = machine_readable.then(crate::silence::Silenced::start);

    let results: Vec<_> = projects
        .iter()
        .map(|manifest| gate_project(manifest, args, &wanted))
        .collect();

    let report = CiReport {
        format: FORMAT.to_owned(),
        root: root.display().to_string(),
        passed: results.iter().filter(|r| r.passed()).count(),
        failed: results.iter().filter(|r| !r.passed()).count(),
        projects: results,
    };

    // Print after the silencing guard is dropped so the report itself is
    // never redirected.
    drop(_silence);
    match args.report.format {
        ReportFormat::Json => {
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        ReportFormat::Text => {
            for project in &report.projects {
                let verdict = if project.passed() { "PASS" } else { "FAIL" };
                println!("{verdict}  {}", project.name);
                for stage in &project.stages {
                    let mark = match stage.status {
                        StageStatus::Passed => "ok  ",
                        StageStatus::Failed => "FAIL",
                        StageStatus::Skipped => "SKIP",
                        StageStatus::Unknown => "UNKNOWN",
                    };
                    println!(
                        "        [{mark}] {:<9} {} error(s), {} warning(s) — {}",
                        stage.stage, stage.errors, stage.warnings, stage.summary
                    );
                }
            }
            println!();
            println!(
                "{} project(s): {} passed, {} failed",
                report.projects.len(),
                report.passed,
                report.failed
            );
        }
    }
    Ok(i32::from(report.failed > 0))
}

fn gate_project(manifest: &Path, args: &CiArgs, wanted: &[Stage]) -> ProjectResult {
    let project = match project::parse_manifest(manifest) {
        Ok(project) => project,
        Err(error) => {
            return ProjectResult {
                name: manifest.parent().and_then(Path::file_name).map_or_else(
                    || "project".to_owned(),
                    |name| name.to_string_lossy().into_owned(),
                ),
                manifest: manifest.display().to_string(),
                stages: vec![unknown("manifest", error.to_string())],
            };
        }
    };
    let mut stages = Vec::new();
    let ready = if args.build {
        let build = build_stage(&project);
        let ready = build.passed;
        stages.push(build);
        ready
    } else {
        true
    };
    let config = project_config(manifest);
    let published = args.build || project.publish_declared;
    let current = if published {
        &project.publish_output
    } else {
        &project.entry
    };
    for check in wanted {
        let label = check.to_possible_value().expect("all CI stages are named");
        let name = label.get_name();
        if !ready {
            stages.push(skipped(name, "build failed"));
            continue;
        }
        let result = match check {
            Stage::Check | Stage::Validate | Stage::Lint => {
                let spec = if *check == Stage::Lint && !current.exists() {
                    &project.entry
                } else {
                    current
                };
                check_stage(name, spec, published && spec == current, &config)
            }
            Stage::Contract => contract_stage(&project),
            Stage::Breaking => {
                let baseline =
                    args.baseline
                        .as_deref()
                        .or(config.resolved.settings.diff.baseline.as_deref());
                breaking_stage(&project.entry, current, baseline, &config)
            }
            Stage::Codegen => codegen_stage(&project),
            Stage::Test if args.skip_tests => skipped(name, "--skip-tests"),
            Stage::Test => test_stage(&project, &config),
        };
        if result.status == StageStatus::Skipped && !args.stages.is_empty() {
            stages.push(unknown(name, result.summary));
        } else {
            stages.push(result);
        }
    }
    ProjectResult {
        name: project.name,
        manifest: manifest.display().to_string(),
        stages,
    }
}

fn stage(
    name: &str,
    status: StageStatus,
    errors: usize,
    warnings: usize,
    summary: String,
) -> StageResult {
    StageResult {
        stage: name.to_owned(),
        status,
        passed: status == StageStatus::Passed,
        errors,
        warnings,
        summary,
    }
}

fn checked(name: &str, errors: usize, warnings: usize, summary: String) -> StageResult {
    let status = if errors == 0 {
        StageStatus::Passed
    } else {
        StageStatus::Failed
    };
    stage(name, status, errors, warnings, summary)
}

fn skipped(name: &str, reason: &str) -> StageResult {
    stage(name, StageStatus::Skipped, 0, 0, reason.to_owned())
}

fn unknown(name: &str, reason: String) -> StageResult {
    stage(name, StageStatus::Unknown, 1, 0, reason)
}

/// A project's configuration, resolved from its manifest's directory.
///
/// A rejected value does not stop the gate: the stage the key belongs to
/// fails and names it, and the other stages run on what did apply.
pub struct ProjectConfig {
    /// The settings that applied.
    pub resolved: suspect_config::Resolved,
    /// Rejected values and unreadable files, each with `file:line`.
    pub problems: Vec<suspect_config::Notice>,
}

impl ProjectConfig {
    /// The problems a stage owns: those naming one of its keys (messages
    /// start with the quoted key), plus a broken file or `extends`, which
    /// fail every stage that reads configuration.
    fn problems_for(&self, section: &str) -> Vec<String> {
        self.problems
            .iter()
            .filter(|p| {
                let named = p
                    .message
                    .strip_prefix('`')
                    .and_then(|m| m.split(['.', '`']).next());
                matches!(named, None | Some("extends")) || named == Some(section)
            })
            .map(ToString::to_string)
            .collect()
    }
}

/// [`ProjectConfig`] for one manifest.
#[must_use]
pub fn project_config(manifest: &Path) -> ProjectConfig {
    let dir = manifest.parent().unwrap_or(Path::new("."));
    resolve_project(dir)
}

fn resolve_project(dir: &Path) -> ProjectConfig {
    match suspect_config::resolve(dir) {
        Ok(resolved) => {
            crate::settings::emit_warnings(&resolved);
            ProjectConfig {
                resolved,
                problems: Vec::new(),
            }
        }
        Err(error) => {
            crate::settings::emit_warnings(&error.resolved);
            ProjectConfig {
                resolved: *error.resolved,
                problems: error.problems,
            }
        }
    }
}

/// The check pass over the published spec (else the entry spec), with
/// the project's configuration and findings baseline: what `suspect
/// check --no-sdk` reports for it by hand. `validate` and `lint` are the same
/// stage with the `suspect validate` / `suspect lint` filter. A rejected
/// value in a section the stage reads fails it and names the value.
fn check_stage(name: &str, spec: &Path, published: bool, config: &ProjectConfig) -> StageResult {
    use crate::commands::check;
    if !spec.is_file() {
        let reason = if published {
            "was never published"
        } else {
            "is not a readable spec file"
        };
        return unknown(name, format!("{} {reason}", spec.display()));
    }
    let sections: &[&str] = match name {
        "validate" => &["validate", "check"],
        "lint" => &["lint", "rules", "check"],
        _ => &["lint", "validate", "rules", "check"],
    };
    let mut problems: Vec<String> = Vec::new();
    for section in sections {
        for problem in config.problems_for(section) {
            if !problems.contains(&problem) {
                problems.push(problem);
            }
        }
    }
    if !problems.is_empty() {
        return stage(
            name,
            StageStatus::Unknown,
            problems.len(),
            0,
            problems.join("; "),
        );
    }
    let resolved = &config.resolved;
    let checks = match name {
        "validate" => Some(check::VALIDATE),
        "lint" => Some(check::LINT),
        _ => None,
    };
    // SDK readiness is the codegen stage's gate, which runs the generator
    // itself; the check stage reports the document.
    let options = check::Options::new(resolved, checks, None, Some(false));
    let outcome = match check::run(&[spec.to_path_buf()], resolved, &options) {
        Ok(outcome) => outcome,
        Err(error) => return unknown(name, error.to_string()),
    };
    let baseline = match resolved
        .settings
        .check
        .baseline
        .as_deref()
        .map(check::baseline::Baseline::read)
        .transpose()
    {
        Ok(baseline) => baseline,
        Err(error) => return unknown(name, error.to_string()),
    };
    let shown = check::Shown::new(&outcome, baseline.as_ref());
    let (errors, warnings) = shown.counts();
    let mut summary = spec.display().to_string();
    if let Some(ruleset) = &resolved.settings.lint.ruleset
        && name != "validate"
    {
        summary.push_str(&format!(", {} ruleset", ruleset.display()));
    }
    let floor = resolved.settings.lint.floor();
    if floor != suspect_config::SeverityName::Hint {
        summary.push_str(&format!(", at or above {}", floor.label()));
    }
    if shown.baselined() > 0 {
        summary.push_str(&format!(", {} baselined", shown.baselined()));
    }
    checked(name, errors, warnings, summary)
}

fn build_stage(project: &ProjectManifest) -> StageResult {
    eprintln!("ci: building {}", project.name);
    match project::build(project, true) {
        Ok(0) => checked("build", 0, 0, "artifacts built".to_owned()),
        Ok(exit) => checked("build", 1, 0, format!("project build failed (exit {exit})")),
        Err(error) => checked("build", 1, 0, format!("project build failed: {error:#}")),
    }
}

fn contract_stage(project: &ProjectManifest) -> StageResult {
    let Some(output) = &project.contract else {
        return skipped("contract", "no contract package declared");
    };
    let spec = &project.publish_output;
    if !spec.is_file() {
        return unknown(
            "contract",
            format!("{} was never published", spec.display()),
        );
    }
    let check = super::contract::contract(&super::contract::ContractArgs {
        input: spec.clone(),
        out: output.clone(),
        to: None,
        overlays: Vec::new(),
        check: true,
    });
    match check {
        Ok(0) => checked("contract", 0, 0, "package up to date".to_owned()),
        Ok(_) => checked("contract", 1, 0, "contract package is stale".to_owned()),
        Err(error) => unknown("contract", error.to_string()),
    }
}

fn breaking_stage(
    source: &Path,
    current: &Path,
    baseline: Option<&str>,
    config: &ProjectConfig,
) -> StageResult {
    use suspect_codegen::compatibility::Impact;
    let problems = config.problems_for("diff");
    if !problems.is_empty() {
        return unknown("breaking", problems.join("; "));
    }
    let Some(git_ref) = baseline else {
        return skipped("breaking", "no baseline: pass --baseline <REF>");
    };
    let staged = match crate::baseline::materialize(git_ref, source) {
        Ok(staged) => staged,
        Err(error) => return unknown("breaking", error.to_string()),
    };
    let findings = match super::breaking::break_findings(&staged, current) {
        Ok(findings) => findings,
        Err(error) => return unknown("breaking", error.to_string()),
    };
    let errors = findings
        .iter()
        .filter(|finding| finding.severity == "error")
        .count();
    let warnings = findings.len() - errors;
    let status = if findings.is_empty() {
        StageStatus::Passed
    } else if findings
        .iter()
        .all(|finding| finding.impact == Impact::Unknown)
    {
        StageStatus::Unknown
    } else {
        StageStatus::Failed
    };
    let mut summary = format!("against {git_ref}");
    if let Some(first) = findings.first() {
        summary.push_str(&format!(": {}", first.message));
    }
    stage("breaking", status, errors, warnings, summary)
}

fn codegen_stage(project: &ProjectManifest) -> StageResult {
    let targets = &project.codegen;
    if targets.is_empty() {
        return skipped("codegen", "no codegen targets");
    }
    let shared = match super::sdk::SharedSpec::compile_scoped(&project.publish_output, targets) {
        Ok(compiled) => std::sync::Arc::new(compiled),
        Err(error) => return unknown("codegen", error.to_string()),
    };
    let mut drifted = 0;
    for mut target in targets.iter().cloned() {
        target.check = true;
        if super::sdk::generate_codegen_target_shared(&shared, &target).unwrap_or(1) != 0 {
            drifted += 1;
        }
    }
    checked(
        "codegen",
        drifted,
        0,
        format!(
            "{}/{} target(s) current",
            targets.len() - drifted,
            targets.len()
        ),
    )
}

fn test_stage(project: &ProjectManifest, config: &ProjectConfig) -> StageResult {
    let Some(tests) = project
        .tests
        .as_ref()
        .filter(|tests| !tests.arazzo.is_empty())
    else {
        return skipped("test", "no contract tests declared");
    };
    let problems = config.problems_for("test");
    if !problems.is_empty() {
        return unknown("test", problems.join("; "));
    }
    let mut failed = 0;
    let mut errors = Vec::new();
    for suite in &tests.arazzo {
        match tests.run_suite(suite, &config.resolved) {
            Ok(0) => {}
            Ok(1) => failed += 1,
            Ok(exit) => errors.push(format!("{}: exit {exit}", suite.display())),
            Err(error) => errors.push(format!("{}: {error:#}", suite.display())),
        }
    }
    let total = tests.arazzo.len();
    let passed = total - failed - errors.len();
    let mut summary = format!("{passed}/{total} suite(s) green");
    if !errors.is_empty() {
        summary.push_str(&format!(": {}", errors.join("; ")));
    }
    if failed == 0 && !errors.is_empty() {
        return stage("test", StageStatus::Unknown, errors.len(), 0, summary);
    }
    checked("test", failed + errors.len(), 0, summary)
}
