use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use suspect_gen::filters::ts_identifier;
use suspect_ir::contract::Contract;
use suspect_ref::WorkspaceBuilder;
use suspect_source::Uri;

use super::Location;

pub(super) type Edits = BTreeMap<PathBuf, BTreeMap<(usize, usize), String>>;

pub(super) fn unique_symbols(path: &Path) -> Result<BTreeSet<String>, String> {
    let entry = Uri::from_path(path).map_err(|error| error.to_string())?;
    let workspace = Arc::new(
        WorkspaceBuilder::new()
            .build()
            .map_err(|error| error.to_string())?,
    );
    workspace
        .open(entry.as_str())
        .map_err(|error| error.to_string())?;
    let contract =
        Contract::from_workspace(&workspace, &entry).map_err(|error| error.to_string())?;
    let mut symbols = BTreeMap::new();
    for id in contract
        .operations()
        .filter_map(|operation| operation.operation_id())
    {
        symbols
            .entry(ts_identifier(id))
            .and_modify(|value| *value = None)
            .or_insert(Some(id));
    }
    Ok(symbols.into_values().flatten().map(str::to_owned).collect())
}

#[derive(Debug, Clone)]
pub(super) struct Usage {
    pub site: Location,
    pub rewrite: Option<Replacement>,
}

#[derive(Debug, Clone)]
pub(super) enum Replacement {
    Method(Range<usize>),
    Import(Range<usize>, String),
    Workflow(Range<usize>),
}

impl Replacement {
    pub fn workflow(source: &str, range: Range<usize>, operation: &str) -> Option<Self> {
        let raw = source.get(range.clone())?;
        let quoted = raw.starts_with(['\'', '"']) && raw.ends_with(raw.chars().next()?);
        let end = range.end.checked_sub(usize::from(quoted))?;
        let start = end.checked_sub(operation.len())?;
        if start < range.start || source.get(start..end)? != operation {
            return None;
        }
        Some(Self::Workflow(start..end))
    }
}

impl Usage {
    pub fn suggest(&self, edits: &mut Edits, replacement: &str) {
        if self.site.entry.is_none() {
            return;
        }
        let Some(rewrite) = &self.rewrite else { return };
        let (span, name) = match rewrite {
            Replacement::Import(span, alias) => (span, format!("{replacement} as {alias}")),
            Replacement::Method(span) => (span, replacement.to_owned()),
            Replacement::Workflow(span) => {
                if !replacement
                    .starts_with(|value: char| value.is_ascii_alphabetic() || value == '_')
                    || !replacement
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"_-.".contains(&byte))
                    || matches!(
                        replacement.to_ascii_lowercase().as_str(),
                        "true" | "false" | "null"
                    )
                {
                    return;
                }
                (span, replacement.to_owned())
            }
        };
        edits
            .entry(self.site.path.clone())
            .or_default()
            .insert((span.start, span.end), name);
    }
}

fn line(diff: &mut String, prefix: char, value: &str) {
    diff.push(prefix);
    diff.push_str(value);
    if !value.ends_with('\n') {
        diff.push_str("\n\\ No newline at end of file\n");
    }
}

pub(super) fn render(sources: &BTreeMap<PathBuf, String>, edits: Edits) -> String {
    let mut patch = String::new();
    for (path, replacements) in edits {
        let Some(text) = sources.get(&path) else {
            continue;
        };
        let path = path
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/");
        if !path
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_./@".contains(&byte))
        {
            continue;
        }
        let mut changed = text.clone();
        let mut limit = text.len();
        for ((start, end), replacement) in replacements.into_iter().rev() {
            if end <= limit && text.get(start..end).is_some() {
                changed.replace_range(start..end, &replacement);
                limit = start;
            }
        }
        if changed == *text {
            continue;
        }
        let before: Vec<_> = text.split_inclusive('\n').collect();
        let after: Vec<_> = changed.split_inclusive('\n').collect();
        if before.len() != after.len() {
            continue;
        }
        let _ = writeln!(patch, "--- a/{path}\n+++ b/{path}");
        let mut hunks: Vec<Range<usize>> = Vec::new();
        for (number, (left, right)) in before.iter().zip(&after).enumerate() {
            if left != right {
                let start = number.saturating_sub(3);
                let end = (number + 4).min(before.len());
                if let Some(range) = hunks.last_mut().filter(|range| range.end >= start) {
                    range.end = end;
                } else {
                    hunks.push(start..end);
                }
            }
        }
        for hunk in hunks {
            let start = hunk.start + 1;
            let count = hunk.len();
            let _ = writeln!(patch, "@@ -{start},{count} +{start},{count} @@");
            for index in hunk {
                if before[index] == after[index] {
                    line(&mut patch, ' ', before[index]);
                } else {
                    line(&mut patch, '-', before[index]);
                    line(&mut patch, '+', after[index]);
                }
            }
        }
    }
    patch
}
