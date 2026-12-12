//! One comparison for the editor, CLI, workspace gate and release planner.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;

use serde_json::Value;
use suspect_codegen::compatibility::{self, Change, Direction, Impact, Location, SchemaDelta};
use suspect_ir::contract::{Contract, ContractSeverity};
use suspect_low::{Pointer, SpecFamily};
use suspect_ref::{DocumentProvider, ProvidedDocument, Workspace, WorkspaceBuilder};
use suspect_source::Uri;
use tower_lsp::lsp_types::{DiagnosticSeverity, Range};

use super::{BreakingChange, DiffCtx, diff_declarations, lsp_range};

/// Compares a complete baseline with the editor's live, possibly unsaved workspace.
///
/// # Errors
/// Returns input or comparison failures, never an empty success for unreadable files.
pub fn compare_revisions(
    old: &Path,
    current: &Arc<Workspace>,
    entry: &Uri,
) -> Result<Vec<BreakingChange>, String> {
    compare_revisions_with_wire(old, current, entry).map(|(findings, _)| findings)
}

/// Like [`compare_revisions`], also returning compatible changes for release planning.
///
/// # Errors
/// As for [`compare_revisions`].
pub fn compare_revisions_with_wire(
    old: &Path,
    current: &Arc<Workspace>,
    entry: &Uri,
) -> Result<(Vec<BreakingChange>, Vec<Change>), String> {
    let previous = Arc::new(
        WorkspaceBuilder::new()
            .build()
            .map_err(|err| err.to_string())?,
    );
    let old_entry = Uri::from_path(old).map_err(|err| err.to_string())?;
    compare(&previous, &old_entry, current, entry)
}

fn openapi3(family: SpecFamily) -> bool {
    matches!(
        family,
        SpecFamily::Oas30 | SpecFamily::Oas31 | SpecFamily::Oas32
    )
}

fn compare(
    previous: &Arc<Workspace>,
    old_entry: &Uri,
    current: &Arc<Workspace>,
    entry: &Uri,
) -> Result<(Vec<BreakingChange>, Vec<Change>), String> {
    let old = previous
        .open(old_entry.as_str())
        .map_err(|err| err.to_string())?
        .doc();
    let new = current
        .open(entry.as_str())
        .map_err(|err| err.to_string())?
        .doc();
    let ctx = DiffCtx {
        uri: entry.as_str(),
        bytes: new.inner().bytes(),
        li: new.inner().line_index(),
    };
    let mut findings = Vec::new();
    if old.sniff_family() == SpecFamily::Oas2 && new.sniff_family() == SpecFamily::Oas2 {
        diff_declarations(old, new, &ctx, None, &mut findings);
        return Ok((findings, Vec::new()));
    }
    if !openapi3(old.sniff_family()) || !openapi3(new.sniff_family()) {
        return Err("expected two OpenAPI 3.x descriptions or two Swagger 2.0 descriptions".into());
    }
    let before =
        Arc::new(Contract::from_workspace(previous, old_entry).map_err(|err| err.to_string())?);
    let after = Arc::new(Contract::from_workspace(current, entry).map_err(|err| err.to_string())?);
    let wire = compatibility::compare(before.clone(), after.clone(), &[], &[])
        .map_err(|err| err.to_string())?
        .wire;

    for (contract, baseline) in [(&before, true), (&after, false)] {
        for diagnostic in contract
            .diagnostics()
            .iter()
            .filter(|diagnostic| diagnostic.severity == ContractSeverity::Error)
        {
            if wire.iter().any(|change| {
                let source = if baseline {
                    &change.source_before
                } else {
                    &change.source_after
                };
                change.code == "wire-contract-diagnostic"
                    && source.as_ref().is_some_and(|location| {
                        location.document == diagnostic.source.document().as_str()
                            && location.pointer == diagnostic.source.pointer()
                    })
            }) {
                continue;
            }
            let side = if baseline { "baseline" } else { "candidate" };
            let mut finding = unknown(
                entry,
                format!("{side} {}: {}", diagnostic.code, diagnostic.message),
            );
            if !baseline && let Some(handle) = current.get(diagnostic.source.document()) {
                let source = handle.doc().inner();
                finding.uri = handle.uri().to_string();
                finding.range =
                    lsp_range(source.bytes(), source.line_index(), diagnostic.at.clone());
            }
            findings.push(finding);
        }
    }
    let components = referenced_components(&after);
    diff_declarations(old, new, &ctx, Some(&components), &mut findings);
    for change in &wire {
        render(current, &after, change, &mut findings);
    }
    Ok((findings, wire))
}

/// Components used by HTTP schemas are already compared in the correct
/// direction. Standalone declarations retain the unbound component rules.
fn referenced_components(contract: &Contract) -> BTreeSet<String> {
    contract
        .schemas()
        .flat_map(|schema| schema.references())
        .filter_map(|reference| {
            let target = reference.target.as_ref()?;
            if target.document() != contract.entry() {
                return None;
            }
            let pointer = Pointer::parse(target.pointer()).ok()?;
            match pointer.tokens() {
                [components, schemas, name, ..]
                    if components.as_ref() == "components" && schemas.as_ref() == "schemas" =>
                {
                    Some(name.to_string())
                }
                _ => None,
            }
        })
        .collect()
}

fn unknown(entry: &Uri, message: String) -> BreakingChange {
    BreakingChange {
        impact: Impact::Unknown,
        severity: DiagnosticSeverity::WARNING,
        uri: entry.to_string(),
        range: Range::default(),
        message: format!("Compatibility unknown: {message}"),
    }
}

fn render(
    current: &Workspace,
    contract: &Contract,
    change: &Change,
    findings: &mut Vec<BreakingChange>,
) {
    let removed_declaration = matches!(
        change.code.as_str(),
        "wire-response-removed" | "wire-media-type-removed"
    );
    if change.impact == Impact::Compatible && !removed_declaration {
        return;
    }
    let operation = change
        .operation_id_after
        .as_ref()
        .or(change.operation_id_before.as_ref());
    let prefix = operation.map_or_else(String::new, |name| format!("{name}: "));
    let mut emit = |source: Option<&Location>, hard: bool, message: String| {
        let mut finding = unknown(contract.entry(), format!("{prefix}{message}"));
        if change.impact != Impact::Unknown {
            finding.impact = if removed_declaration {
                Impact::Breaking
            } else {
                change.impact
            };
            if hard || finding.impact == Impact::Breaking {
                finding.severity = DiagnosticSeverity::ERROR;
            }
            finding.message = format!("{prefix}{message}");
        }
        if let Some(location) = source.or(change.source_after.as_ref())
            && let Ok(uri) = Uri::parse(&location.document)
            && let Some(handle) = current.get(&uri)
        {
            finding.uri = location.document.clone();
            if let Some(span) = &location.span {
                let source = handle.doc().inner();
                finding.range =
                    lsp_range(source.bytes(), source.line_index(), span.start..span.end);
            }
        }
        findings.push(finding);
    };

    if !change.schema_deltas.is_empty() {
        for delta in &change.schema_deltas {
            let (hard, mut detail) = describe_delta(delta, change.direction);
            if change.impact == Impact::Unknown {
                let reason = change.reasoning.first().unwrap_or(&change.message);
                detail = format!("{detail}. {reason}");
            }
            emit(
                delta.source_after.as_ref(),
                hard,
                format!("{}: {detail}", change.subject),
            );
        }
        return;
    }
    let (hard, detail) = describe_change(contract, change);
    emit(None, hard, detail);
}

fn describe_change(contract: &Contract, change: &Change) -> (bool, String) {
    let before = change.before.as_ref().unwrap_or(&Value::Null);
    let after = change.after.as_ref().unwrap_or(&Value::Null);
    let subject = &change.subject;
    match change.code.as_str() {
        "wire-operation-removed" => {
            let path = before["path"].as_str().unwrap_or_default();
            let method = before["method"]
                .as_str()
                .unwrap_or_default()
                .to_ascii_uppercase();
            let survives = contract
                .document(contract.entry())
                .is_some_and(|doc| doc["paths"].get(path).is_some());
            if survives {
                return (true, format!("{method} {path}: operation removed"));
            }
            return (true, format!("path '{path}' removed ({method})"));
        }
        "wire-response-removed" => {
            let status = subject.strip_prefix("response ").unwrap_or(subject);
            return (
                true,
                format!("response '{status}' removed from the public declarations"),
            );
        }
        "wire-media-type-removed" => {
            if let Some((binding, media)) = subject.rsplit_once(", ") {
                return (true, format!("{binding}: media type '{media}' removed"));
            }
        }
        "wire-parameter-added" | "wire-parameter-removed" | "wire-requiredness-changed"
            if subject.starts_with("parameter ") =>
        {
            if let Some((location, name)) = subject
                .strip_prefix("parameter Some(")
                .and_then(|key| key.split_once("):"))
            {
                let location = location.to_ascii_lowercase();
                if change.code != "wire-parameter-removed" {
                    return (
                        true,
                        format!("parameter '{name}' ({location}) is now required"),
                    );
                }
                if before["required"] == true {
                    return (
                        true,
                        format!("required parameter '{name}' ({location}) removed"),
                    );
                }
            }
        }
        "wire-security-changed" => {
            if let Some([alternative]) = after.as_array().map(Vec::as_slice)
                && let Some(schemes) = alternative.as_object()
                && let Some(name) = schemes.keys().find(|name| {
                    !before
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|old| old.get(*name).is_some())
                })
            {
                return (false, format!("now requires security scheme '{name}'"));
            }
        }
        _ => {}
    }
    let reason = change.reasoning.first().unwrap_or(&change.message);
    (false, format!("{subject}: {reason}"))
}

fn describe_delta(delta: &SchemaDelta, direction: Option<Direction>) -> (bool, String) {
    let before = delta.before.as_ref().unwrap_or(&Value::Null);
    let after = delta.after.as_ref().unwrap_or(&Value::Null);
    let keyword = &delta.keyword;
    let request = direction == Some(Direction::Request);
    if matches!(keyword.as_str(), "required" | "enum") {
        let added = request == (keyword == "required");
        let (from, to) = if added {
            (before, after)
        } else {
            (after, before)
        };
        let mut details = Vec::new();
        for value in to.as_array().into_iter().flatten() {
            if from.as_array().is_some_and(|values| values.contains(value)) {
                continue;
            }
            let name = value
                .as_str()
                .map_or_else(|| value.to_string(), str::to_owned);
            details.push(match (keyword.as_str(), added) {
                ("required", true) => format!("property '{name}' added to required"),
                ("required", false) => format!("required property '{name}' removed"),
                (_, true) => format!("enum value '{name}' added"),
                (_, false) => format!("enum value '{name}' removed"),
            });
        }
        if !details.is_empty() {
            return (true, details.join("; "));
        }
    }
    if keyword == "additionalProperties" && after == false {
        return (false, "additionalProperties set to false".into());
    }
    if before.is_number() && after.is_number() {
        return (false, format!("{keyword} changed from {before} to {after}"));
    }
    (false, format!("{keyword} changed"))
}

fn snapshot<'a>(
    documents: impl Iterator<Item = (Uri, &'a [u8])>,
) -> Result<Arc<Workspace>, String> {
    let sources = documents
        .map(|(uri, bytes)| ProvidedDocument::new(uri.clone(), uri, bytes))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|err| err.to_string())?;
    let provider = DocumentProvider::new(sources).map_err(|err| err.to_string())?;
    WorkspaceBuilder::new()
        .document_provider(Arc::new(provider))
        .build()
        .map(Arc::new)
        .map_err(|err| err.to_string())
}

/// Compares two closed sets of editor documents. A missing old reference
/// cannot silently read its current contents from disk.
#[must_use]
pub fn breaking_changes(
    workspace: &Workspace,
    old_text_by_uri: &HashMap<String, String>,
) -> Vec<BreakingChange> {
    let mut entries = workspace.uris();
    entries.sort();
    let previous = snapshot(
        old_text_by_uri
            .iter()
            .filter_map(|(url, text)| Some((Uri::parse(url).ok()?, text.as_bytes()))),
    );
    let current = snapshot(
        entries
            .iter()
            .filter_map(|uri| Some((uri.clone(), workspace.get(uri)?.doc().inner().bytes()))),
    );
    let mut findings = Vec::new();
    for entry in entries {
        if !old_text_by_uri.contains_key(entry.as_str()) {
            continue;
        }
        let (previous, current) = match (&previous, &current) {
            (Ok(previous), Ok(current)) => (previous, current),
            (Err(message), _) | (_, Err(message)) => return vec![unknown(&entry, message.clone())],
        };
        if let Some(handle) = workspace.get(&entry)
            && handle.doc().sniff_family() == SpecFamily::Unknown
        {
            if let Ok(old) = previous.open(entry.as_str()) {
                let source = handle.doc().inner();
                let ctx = DiffCtx {
                    uri: entry.as_str(),
                    bytes: source.bytes(),
                    li: source.line_index(),
                };
                diff_declarations(old.doc(), handle.doc(), &ctx, None, &mut findings);
            }
            continue;
        }
        match compare(previous, &entry, current, &entry) {
            Ok((changes, _)) => findings.extend(changes),
            Err(message) => findings.push(unknown(&entry, message)),
        }
    }
    findings
}
