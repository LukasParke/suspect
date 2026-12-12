//! `suspect release plan`: compatibility report → changelog, semver
//! recommendation, and release notes.
//!
//! Wire compatibility and upgrading a native dependency are separate
//! decisions. A renamed operation can leave every HTTP request unchanged
//! while removing a method from a generated client.

use std::path::{Path, PathBuf};

use clap::Args;
use suspect_codegen::compatibility::{Change, CompatibilityReport, Impact, PlanStatus};

use crate::ReportFormat;

/// One release plan review.
#[derive(Debug, Args)]
pub struct ReleasePlanArgs {
    /// The previous spec revision (file mode only).
    pub old: Option<PathBuf>,
    /// The current spec revision (file mode only).
    pub new: Option<PathBuf>,
    /// The current spec revision in baseline mode; the previous revision
    /// comes from git, so only one file is named.
    #[arg(long, value_name = "NEW", conflicts_with_all = ["old", "new"])]
    pub current: Option<PathBuf>,
    /// Plan against this git ref (tag, branch, or commit) instead of the
    /// `old` file: the "what did we last release" baseline.
    #[arg(long, value_name = "REF", requires = "current")]
    pub baseline: Option<String>,
    /// Baseline SDK session configuration for per-package recommendations.
    #[arg(long, value_name = "SESSION", requires = "new_sdk")]
    pub old_sdk: Option<PathBuf>,
    /// Candidate SDK session configuration for per-package recommendations.
    #[arg(long, value_name = "SESSION", requires = "old_sdk")]
    pub new_sdk: Option<PathBuf>,
    /// Output format for the plan.
    #[command(flatten)]
    pub report: crate::Report,
}

/// One semantic difference between revisions, classified for release.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ReleaseChange {
    /// `removed` | `changed` | `added`.
    pub kind: String,
    /// JSONPath-style locator of the change in the new revision.
    pub location: String,
    /// Short human description.
    pub message: String,
}

/// How upgrading one generated package affects callers of its native interface.
#[derive(Debug, serde::Serialize)]
pub struct SdkRecommendation {
    /// SDK generation profile.
    pub backend: &'static str,
    /// Package identity in the candidate, or the previous name for a removed target.
    pub package_name: String,
    /// Previously configured package version; absent for added targets.
    pub previous_version: Option<String>,
    /// Candidate package version; absent for removed targets.
    pub candidate_version: Option<String>,
    /// Native bump, or `review` when there is insufficient evidence to recommend one.
    pub semver: &'static str,
    /// Some changes could not be classified conclusively.
    pub review_required: bool,
    /// Target-specific migration instructions, including allocated symbol renames.
    pub migrations: Vec<String>,
}

fn migration(change: &Change) -> String {
    let names = match (&change.before, &change.after) {
        (Some(serde_json::Value::String(old)), Some(serde_json::Value::String(new))) => {
            format!("{old} → {new}. ")
        }
        _ => String::new(),
    };
    format!(
        "{}: {names}{} {}",
        change.subject, change.message, change.migration
    )
    .trim_end()
    .to_owned()
}

pub(crate) fn sdk_recommendations(report: &CompatibilityReport) -> Vec<SdkRecommendation> {
    report
        .native
        .iter()
        .map(|target| {
            let before = target.before.as_ref();
            let after = target.after.as_ref();
            let unplanned = before
                .into_iter()
                .chain(after)
                .any(|snapshot| snapshot.status != PlanStatus::Planned);
            let review_required = unplanned
                || target.summary.unknowns > 0
                || target.summary.potentially_breaking_changes > 0;
            let semver = if target.summary.breaking_changes > 0 {
                "major"
            } else if review_required {
                "review"
            } else if target
                .changes
                .iter()
                .any(|change| change.code != "native-package-version-changed")
            {
                "minor"
            } else {
                "patch"
            };
            let mut migrations: Vec<_> = target
                .changes
                .iter()
                .filter(|change| change.impact != Impact::Compatible)
                .map(migration)
                .collect();
            if unplanned && migrations.is_empty() {
                migrations.push(
                    "No native interface was planned. Check the operation selection.".to_owned(),
                );
            }
            SdkRecommendation {
                backend: target.backend.name(),
                package_name: after
                    .or(before)
                    .map(|snapshot| snapshot.target.package_name.clone())
                    .unwrap_or_default(),
                previous_version: before.map(|snapshot| snapshot.target.package_version.clone()),
                candidate_version: after.map(|snapshot| snapshot.target.package_version.clone()),
                semver,
                review_required,
                migrations,
            }
        })
        .collect()
}

/// The complete release plan.
#[derive(Debug, serde::Serialize)]
pub struct ReleasePlan {
    /// Wire recommendation: `major`, `minor`, `patch`, or `review` when unknown.
    pub semver: String,
    /// Why this wire recommendation was made.
    pub rationale: String,
    /// The wire comparison has uncertain results.
    pub review_required: bool,
    /// Breaking, potentially breaking and unknown findings.
    pub breaks: Vec<super::breaking::BreakFinding>,
    /// Verified incompatibilities without request or response payloads.
    pub verified_breaks: Vec<String>,
    /// Semantic changes classified for the changelog.
    pub changes: Vec<ReleaseChange>,
    /// Changelog body (Markdown).
    pub changelog: String,
    /// Per-SDK release notes section.
    pub sdk_notes: String,
    /// Native package recommendations; null when no SDK comparison was requested.
    pub sdk_recommendations: Option<Vec<SdkRecommendation>>,
}

fn describe(change: &Change) -> anyhow::Result<ReleaseChange> {
    let kind = match (&change.source_before, &change.source_after) {
        (None, Some(_)) => "added",
        (Some(_), None) => "removed",
        _ => "changed",
    };
    let mut location = String::from("$");
    if let Some(source) = change
        .source_after
        .as_ref()
        .or(change.source_before.as_ref())
    {
        for token in suspect_low::Pointer::parse(&source.pointer)?.tokens() {
            location.push_str(&format!("[{}]", serde_json::to_string(token)?));
        }
    }
    Ok(ReleaseChange {
        kind: kind.to_owned(),
        location,
        message: format!("{}: {}", change.subject, change.message),
    })
}

fn markdown(value: &str) -> String {
    value
        .replace(['\r', '\n'], " ")
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('`', "&#96;")
}

fn changelog(changes: &[ReleaseChange], breaks: &[super::breaking::BreakFinding]) -> String {
    let mut notes = String::from("## Changes\n\n");
    for heading in ["Removed", "Changed", "Added"] {
        let mut section = changes
            .iter()
            .filter(|change| change.kind.eq_ignore_ascii_case(heading))
            .peekable();
        if section.peek().is_some() {
            notes.push_str(&format!("### {heading}\n\n"));
            for change in section {
                notes.push_str(&format!(
                    "- `{}` — {}\n",
                    markdown(&change.location),
                    markdown(&change.message)
                ));
            }
            notes.push('\n');
        }
    }
    if !breaks.is_empty() {
        notes.push_str("### Compatibility findings\n\n");
        for finding in breaks {
            notes.push_str(&format!(
                "- **{:?}** — {}\n",
                finding.impact,
                markdown(&finding.message)
            ));
        }
    }
    notes
}

fn sdk_notes(recommendations: &[SdkRecommendation]) -> String {
    let mut notes = String::new();
    for target in recommendations {
        let review = if target.review_required {
            " (review required)"
        } else {
            ""
        };
        notes.push_str(&format!(
            "### {} · {} — {}{review}\n\n",
            target.backend,
            markdown(&target.package_name),
            target.semver.to_uppercase()
        ));
        for item in &target.migrations {
            notes.push_str(&format!("- {}\n", markdown(item)));
        }
        notes.push('\n');
    }
    notes
}

/// Plans a release between two spec revisions.
///
/// # Errors
/// File IO, workspace, or contract failures.
pub fn plan(old: &Path, new: &Path) -> anyhow::Result<ReleasePlan> {
    let (breaks, wire) = super::breaking::compare_revisions(old, new)?;
    let changes = wire
        .iter()
        .map(describe)
        .collect::<anyhow::Result<Vec<_>>>()?;
    let breaking = breaks
        .iter()
        .filter(|finding| finding.impact == Impact::Breaking)
        .count();
    let legacy =
        wire.is_empty() && crate::load_doc(new)?.sniff_family() == suspect_low::SpecFamily::Oas2;
    let potential = breaks
        .iter()
        .any(|finding| finding.impact == Impact::PotentiallyBreaking);
    let uncertain = legacy
        || potential
        || breaks
            .iter()
            .any(|finding| finding.impact == Impact::Unknown);
    let verified_breaks: Vec<String> = if potential && !legacy {
        super::proof::prove(old, new, None)?
            .into_iter()
            .map(|proof| {
                format!(
                    "{} ({}): {}",
                    proof.operation, proof.direction, proof.reason
                )
            })
            .collect()
    } else {
        Vec::new()
    };
    let (semver, rationale) = if !verified_breaks.is_empty() {
        (
            "major",
            format!(
                "verified incompatible requests or responses: {}",
                verified_breaks.len()
            ),
        )
    } else if breaking > 0 {
        ("major", format!("breaking changes: {breaking}"))
    } else if legacy {
        ("review", "Swagger 2.0 compares declarations only; upgrade to OpenAPI 3.x for a wire recommendation".to_owned())
    } else if uncertain {
        (
            "review",
            "wire compatibility could not be established".to_owned(),
        )
    } else if wire
        .iter()
        .any(|change| change.code != "wire-operation-id-renamed")
    {
        (
            "minor",
            format!("compatible contract changes: {}", changes.len()),
        )
    } else {
        (
            "patch",
            "no wire changes detected within the comparison scope".to_owned(),
        )
    };
    let mut changelog = changelog(&changes, &breaks);
    if breaks.is_empty() && changes.is_empty() {
        changelog.push_str(&format!("_{rationale}._\n"));
    }
    if !verified_breaks.is_empty() {
        changelog.push_str("\n### Verified counterexamples\n\n");
        for detail in &verified_breaks {
            changelog.push_str(&format!("- {}\n", markdown(detail)));
        }
    }
    Ok(ReleasePlan {
        semver: semver.to_owned(),
        rationale,
        review_required: uncertain,
        breaks,
        verified_breaks,
        changes,
        changelog,
        sdk_notes:
            "Native SDKs not compared. Supply --old-sdk and --new-sdk to check generated callers."
                .to_owned(),
        sdk_recommendations: None,
    })
}

/// Runs the release plan command.
///
/// # Errors
/// File IO or contract failures.
pub fn release_plan(args: &ReleasePlanArgs) -> anyhow::Result<i32> {
    let staged;
    let (old, new) = if let Some(current) = &args.current {
        let git_ref = crate::baseline::resolve_ref(current, args.baseline.clone(), "--baseline")?;
        staged = crate::baseline::materialize(&git_ref, current)?;
        (&*staged, current.as_path())
    } else if let (Some(old), Some(new)) = (args.old.as_deref(), args.new.as_deref()) {
        (old, new)
    } else {
        anyhow::bail!(
            "usage: suspect release plan <OLD> <NEW> | suspect release plan --current <NEW> --baseline <REF>"
        );
    };
    let mut result = plan(old, new)?;
    if let (Some(before), Some(after)) = (&args.old_sdk, &args.new_sdk) {
        let report = super::codegen_compare::compare_bound_sessions(before, after, old, new)?;
        let recommendations = sdk_recommendations(&report);
        result.sdk_notes = sdk_notes(&recommendations);
        result.sdk_recommendations = Some(recommendations);
    }
    render(&result, args.report.format)
}

/// Renders a plan for two revisions.
///
/// # Errors
/// IO, contract, or serialization failures.
pub fn render_plan(old: &Path, new: &Path, format: ReportFormat) -> anyhow::Result<i32> {
    render(&plan(old, new)?, format)
}

fn render(plan: &ReleasePlan, format: ReportFormat) -> anyhow::Result<i32> {
    match format {
        ReportFormat::Json => println!("{}", serde_json::to_string_pretty(plan)?),
        ReportFormat::Text => {
            println!("Recommended bump: {} (wire)", plan.semver.to_uppercase());
            println!("Rationale: {}", plan.rationale);
            if plan.review_required {
                println!("Review required: some wire changes are uncertain.");
            }
            println!();
            print!("{}", plan.changelog);
            println!();
            println!("## SDK notes");
            println!("{}", plan.sdk_notes);
        }
    }
    Ok(0)
}
