//! Breaking-change detection between two spec revisions, for CI.
//!
//! Compares independent OpenAPI revisions using the editor's compatibility
//! gate. Arazzo revisions go to the Arazzo differ instead.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use suspect_codegen::compatibility::{Change, Impact};
use suspect_ref::WorkspaceBuilder;
use suspect_source::Uri;

use crate::FindingsFormat;

/// One breaking-change review.
#[derive(Debug, clap::Args)]
pub struct BreakingArgs {
    /// The previous spec revision (file mode only).
    pub old: Option<PathBuf>,
    /// The current spec revision (file mode only).
    pub new: Option<PathBuf>,
    /// The current spec revision in baseline mode; the previous revision
    /// comes from git, so only one file is named.
    #[arg(long, value_name = "NEW", conflicts_with_all = ["old", "new"])]
    pub current: Option<PathBuf>,
    /// Compare against this git ref (tag, branch, or commit) instead of the
    /// `old` file: the "what did we last publish" baseline.
    #[arg(long, value_name = "REF", requires = "current")]
    pub baseline: Option<String>,
    /// Output format for the report.
    #[command(flatten)]
    pub findings: crate::Findings,
}

/// One compatibility finding in the candidate's source coordinates.
#[derive(Debug, Clone, serde::Serialize)]
pub struct BreakFinding {
    /// Gate policy: `error` or `warning`.
    pub severity: String,
    /// Evidence classification, including cases where no proof was possible.
    pub impact: Impact,
    /// Human-readable break description.
    pub message: String,
    /// Candidate document containing the change, including external schemas.
    pub file: String,
    /// One-based line within the candidate document.
    pub line: u32,
    /// One-based UTF-16 column within the candidate line.
    pub col: u32,
}

/// Reviews two independent source closures using the same rules as the editor.
///
/// # Errors
/// Propagates file IO and contract compilation failures.
pub fn break_findings(old: &Path, new: &Path) -> anyhow::Result<Vec<BreakFinding>> {
    compare_revisions(old, new).map(|(findings, _)| findings)
}

/// Returns both gate findings and the complete wire evidence, including
/// compatible additions needed for release planning.
///
/// # Errors
/// As for [`break_findings`].
pub fn compare_revisions(
    old: &Path,
    new: &Path,
) -> anyhow::Result<(Vec<BreakFinding>, Vec<Change>)> {
    let workspace = Arc::new(WorkspaceBuilder::new().build()?);
    let entry = Uri::from_path(new)?;
    let (changes, wire) =
        suspect_lsp::commands::compare_revisions_with_wire(old, &workspace, &entry)
            .map_err(anyhow::Error::msg)?;
    let findings = changes
        .into_iter()
        .map(|change| BreakFinding {
            severity: if change.severity == tower_lsp::lsp_types::DiagnosticSeverity::ERROR {
                "error"
            } else {
                "warning"
            }
            .to_owned(),
            impact: change.impact,
            file: Uri::parse(&change.uri)
                .ok()
                .and_then(|uri| uri.as_path())
                .map_or(change.uri, |path| path.display().to_string()),
            message: change.message,
            line: change.range.start.line + 1,
            col: change.range.start.character + 1,
        })
        .collect();
    Ok((findings, wire))
}

/// Runs the review and prints the report; exits non-zero when any break
/// exists.
///
/// # Errors
/// Propagates output serialization failures.
pub fn breaking(args: &BreakingArgs) -> anyhow::Result<i32> {
    if let Some(new) = args.current.as_deref() {
        let git_ref = crate::baseline::resolve_ref(new, args.baseline.clone(), "--baseline")?;
        let staged = crate::baseline::materialize(&git_ref, new)?;
        return by_family(&staged, new, args.findings.format);
    }
    let (Some(old), Some(new)) = (args.old.as_deref(), args.new.as_deref()) else {
        anyhow::bail!(
            "usage: suspect diff breaking <OLD> <NEW> | suspect diff breaking --current <NEW> --baseline <REF>"
        );
    };
    by_family(old, new, args.findings.format)
}

/// Picks the differ from NEW's family: Arazzo documents go to the Arazzo
/// differ, everything else to the OpenAPI break differ. Each keeps its
/// own report shape.
fn by_family(
    old: &std::path::Path,
    new: &std::path::Path,
    format: FindingsFormat,
) -> anyhow::Result<i32> {
    let family = crate::load_doc(new).map(|doc| doc.sniff_family());
    if matches!(family, Ok(suspect_low::SpecFamily::Arazzo10)) {
        super::arazzo_diff::arazzo_diff_between(old, new, format)
    } else {
        breaking_between(old, new, format)
    }
}

/// Compares two revisions and renders the report.
///
/// # Errors
/// Propagates output serialization failures.
pub fn breaking_between(
    old: &std::path::Path,
    new: &std::path::Path,
    format: FindingsFormat,
) -> anyhow::Result<i32> {
    use crate::output;
    let findings = break_findings(old, new)?;
    let rendered: Vec<output::Finding> = findings
        .iter()
        .map(|f| output::Finding {
            file: f.file.clone(),
            severity: if f.severity == "error" {
                output::Severity::Error
            } else if f.severity == "warning" {
                output::Severity::Warning
            } else {
                output::Severity::Info
            },
            code: "breaking-change".into(),
            message: f.message.clone(),
            line: f.line,
            col: f.col,
            range: None,
        })
        .collect();
    match format {
        // The JSON report keeps the break records, not the rendered lines.
        FindingsFormat::Json => output::print_json(&findings)?,
        _ => output::print_findings_as(&rendered, format)?,
    }
    Ok(i32::from(!findings.is_empty()))
}
