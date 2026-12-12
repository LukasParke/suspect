//! Preview or apply verified, insertion-only quick fixes to one OpenAPI document.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context as _, Result, ensure};
use suspect_diag::{CheckId, Finding};
use suspect_low::{LowDoc, Pointer, ValueKind};
use suspect_lsp::actions::{derive_operation_id, derive_response_description};
use suspect_ref::{DocumentProvider, ProvidedDocument, Workspace};
use suspect_source::Uri;

use super::check::{self, Shown, baseline::Baseline};
use super::onboarding::quoted;

/// Arguments for `suspect fix`.
#[derive(Debug, clap::Args)]
pub struct FixArgs {
    /// OpenAPI document to check for missing operation IDs and response descriptions.
    pub path: PathBuf,
    /// Apply the verified insertions. Without this flag, only preview them.
    #[arg(long)]
    pub write: bool,
}

#[derive(PartialEq, Eq)]
struct Insertion {
    target: Pointer,
    field: &'static str,
    value: String,
    text: String,
}

fn proposed_field(code: &str, pointer: &Pointer) -> Option<(&'static str, String)> {
    let tokens: Vec<&str> = pointer.tokens().iter().map(AsRef::as_ref).collect();
    match (code, tokens.as_slice()) {
        ("oas-operation-missing-operationId", ["paths", path, method])
            if path.starts_with('/')
                && method.chars().all(|letter| letter.is_ascii_alphabetic()) =>
        {
            Some(("operationId", derive_operation_id(method, path)))
        }
        (
            "oas-response-missing-description",
            ["paths" | "webhooks", _, _, "responses", name] | ["components", "responses", name],
        ) if !name.is_empty()
            && name
                .chars()
                .all(|letter| letter.is_ascii_alphanumeric() || "._-".contains(letter)) =>
        {
            Some(("description", derive_response_description(name)))
        }
        _ => None,
    }
}

fn proposal(finding: &Finding) -> Option<(Pointer, &'static str, String)> {
    if finding.check != CheckId::Validate {
        return None;
    }
    let target = Pointer::parse(finding.pointer.as_deref()?).ok()?;
    let (field, value) = proposed_field(&finding.code, &target)?;
    Some((target, field, value))
}

pub(super) fn can_propose(finding: &Finding) -> bool {
    proposal(finding).is_some()
}

fn insertion(doc: &LowDoc, source: &str, finding: &Finding) -> Option<(usize, Insertion)> {
    if finding.document != *doc.uri() {
        return None;
    }
    let (target, field, value) = proposal(finding)?;
    let node = doc.root().pointer(&target)?;
    let range = node.byte_range();
    if finding.range.as_ref()? != &range
        || node.is_alias()
        || doc
            .inner()
            .anchors()
            .values()
            .any(|(anchor, _)| anchor.contains(&range.start))
        || node.kind() != ValueKind::Object
        || !node.duplicate_keys().is_empty()
        || node
            .entries()
            .iter()
            .any(|entry| entry.key_node.decoded_scalar().as_ref() == field.as_bytes())
    {
        return None;
    }
    let start = range.start;
    let (at, text) = if source.get(range)?.starts_with('{') {
        let rest = &source[start + 1..];
        let before = &rest[..rest.len() - rest.trim_start().len()];
        let separator = if node.entries().is_empty() {
            String::new()
        } else {
            format!(",{before}")
        };
        (
            start + 1 + before.len(),
            format!(r#""{field}": "{value}"{separator}"#),
        )
    } else {
        let prefix = source.get(..start)?;
        let (previous, indent) = prefix.rsplit_once('\n')?;
        if !indent.bytes().all(|byte| byte == b' ') {
            return None;
        }
        let newline = if previous.ends_with('\r') {
            "\r\n"
        } else {
            "\n"
        };
        let mut at = start - indent.len();
        for line in source[..at].split_inclusive('\n').rev() {
            if !line.trim().is_empty() && !line.trim_start().starts_with('#') {
                break;
            }
            at -= line.len();
        }
        (at, format!("{indent}{field}: {value}{newline}"))
    };
    Some((
        at,
        Insertion {
            target,
            field,
            value,
            text,
        },
    ))
}

fn with_candidate(workspace: &Workspace, uri: &Uri, source: &str) -> Result<Arc<DocumentProvider>> {
    let mut documents = Vec::new();
    for name in workspace.uris() {
        let bytes = if &name == uri {
            source.as_bytes()
        } else {
            workspace
                .get(&name)
                .context("missing referenced document")?
                .doc()
                .inner()
                .bytes()
        };
        documents.push(ProvidedDocument::new(name.clone(), name, bytes)?);
    }
    Ok(Arc::new(DocumentProvider::new(documents)?))
}

fn verify_findings(before: &[Finding], after: &[Finding]) -> Result<()> {
    let mut counts = HashMap::new();
    for (findings, increment) in [(before, 1), (after, -1)] {
        for finding in findings {
            let key = (
                &finding.document,
                &finding.code,
                &finding.pointer,
                finding.check,
                finding.severity,
            );
            let count = counts.entry(key).or_insert(0);
            *count += increment;
            ensure!(
                *count >= 0,
                "fix would introduce {}: {}; nothing written",
                finding.code,
                finding.message
            );
        }
    }
    Ok(())
}

fn verify_edits(
    workspace: &Arc<Workspace>,
    uri: &Uri,
    edits: &BTreeMap<usize, Insertion>,
) -> Result<()> {
    let session = suspect_oas::Session::new(Arc::clone(workspace));
    let api = session.open(uri.as_str())?;
    let mut identifiers = HashSet::new();
    for operation in api.operations() {
        if let Some(node) = operation.node().get("operationId") {
            let id = node.decoded_scalar();
            ensure!(
                identifiers.insert(id.clone()),
                "duplicate operationId `{}`; choose a unique name by hand; nothing written",
                String::from_utf8_lossy(&id)
            );
        }
    }
    let root = workspace
        .get(uri)
        .context("missing candidate document")?
        .doc()
        .root();
    for edit in edits.values() {
        let inserted = root
            .pointer(&edit.target)
            .and_then(|node| node.get(edit.field));
        ensure!(
            inserted.and_then(|node| node.as_str()) == Some(edit.value.as_str()),
            "could not verify {} at {}; nothing written",
            edit.field,
            edit.target
        );
    }
    Ok(())
}

fn replace(path: &Path, original: &str, candidate: &str) -> Result<()> {
    let mut output =
        tempfile::NamedTempFile::new_in(path.parent().context("no parent directory")?)?;
    output.write_all(candidate.as_bytes())?;
    let metadata = path.symlink_metadata()?;
    ensure!(
        metadata.is_file() && !metadata.permissions().readonly(),
        "not a writable regular file"
    );
    output.as_file().set_permissions(metadata.permissions())?;
    output.as_file().sync_all()?;
    ensure!(
        fs::read(path)? == original.as_bytes(),
        "document changed during fix; nothing written"
    );
    output.persist(path)?;
    Ok(())
}

fn remaining(shown: &Shown<'_>, path: &Path) -> i32 {
    let (errors, other) = shown.counts();
    if errors + other != 0 {
        println!(
            "{} finding(s) need review; run `suspect check {}` for details.",
            errors + other,
            quoted(path)
        );
    }
    i32::from(errors > 0)
}

/// Runs the configured checks, then checks the proposed edits on the same reference snapshot.
///
/// # Errors
/// Refuses unreadable, ambiguous or stale input and edits that introduce new findings.
pub fn fix(args: &FixArgs) -> Result<i32> {
    let path = &args.path;
    let paths = std::slice::from_ref(path);
    let metadata = path
        .symlink_metadata()
        .with_context(|| format!("cannot read {}", path.display()))?;
    ensure!(
        metadata.is_file(),
        "{}: expected a regular file, not a symlink or directory",
        path.display()
    );
    let absolute = path.canonicalize()?;
    let uri = Uri::from_path(&absolute)?;
    let resolved = crate::settings::resolve_one(path, suspect_config::Layer::flags())?;
    let options = check::Options::new(&resolved, None, None, None);
    let baseline = resolved
        .settings
        .check
        .baseline
        .as_deref()
        .map(Baseline::read)
        .transpose()?;
    let before = check::run(paths, &resolved, &options)?;
    let shown = Shown::new(&before, baseline.as_ref());
    if before
        .findings
        .iter()
        .any(|finding| finding.check == CheckId::Syntax)
    {
        anyhow::bail!(
            "repair syntax errors before applying fixes; run `suspect check {}`",
            quoted(path)
        );
    }
    let workspace = before.documents.workspace(&uri)?;
    let doc = workspace.get(&uri).context("missing input document")?.doc();
    ensure!(
        suspect_oas::OasVersion::sniff(doc).is_some(),
        "fix requires an OpenAPI 3.x document"
    );
    let original = fs::read_to_string(&absolute).context("fix requires a UTF-8 document")?;
    let source = original.strip_prefix('\u{feff}').unwrap_or(&original);
    ensure!(
        source.as_bytes() == doc.inner().bytes(),
        "document changed during fix; nothing written"
    );

    let mut edits = BTreeMap::new();
    for finding in shown.new_findings() {
        if let Some((at, edit)) = insertion(doc, source, finding) {
            ensure!(
                edits.get(&at).is_none_or(|other| other == &edit),
                "conflicting fixes; nothing written"
            );
            edits.insert(at, edit);
        }
    }
    if edits.is_empty() {
        println!("{}: no automatic fixes available.", path.display());
        return Ok(remaining(&shown, path));
    }

    let mut candidate = String::with_capacity(original.len());
    let mut previous = 0;
    for (at, edit) in &edits {
        candidate.push_str(&source[previous..*at]);
        candidate.push_str(&edit.text);
        previous = *at;
    }
    candidate.push_str(&source[previous..]);
    let provider = with_candidate(workspace, &uri, &candidate)?;
    let after = check::run_with_provider(paths, &resolved, &options, Some(provider))?;
    verify_edits(after.documents.workspace(&uri)?, &uri, &edits)?;
    verify_findings(&before.findings, &after.findings)?;
    verify_findings(&before.suppressed, &after.suppressed)?;

    for (at, edit) in &edits {
        let (line, _) = doc.inner().line_index().line_col(source.as_bytes(), *at);
        println!(
            "{}:{} {}\n+ {}",
            path.display(),
            line + 1,
            edit.target,
            edit.text.trim_end()
        );
    }
    if !args.write {
        println!(
            "Preview: {} fix(es). Run `suspect fix {} --write` to apply.",
            edits.len(),
            quoted(path)
        );
        return Ok(1);
    }
    if original.len() != source.len() {
        candidate.insert(0, '\u{feff}');
    }
    replace(&absolute, &original, &candidate)?;
    println!("Applied {} fix(es) to {}.", edits.len(), path.display());
    Ok(remaining(&Shown::new(&after, baseline.as_ref()), path))
}
