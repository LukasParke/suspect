//! Local consumer evidence for review and editor impact queries.

mod index;
mod patch;
mod typescript;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::{Path, PathBuf};

use serde::Serialize;
use suspect_codegen::compatibility::{Change, Location as Source};
use suspect_gen::filters::ts_identifier;
use suspect_source::Uri;

pub use index::ConsumerIndex;

/// One source occurrence, relative to the explicitly scanned directory.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Location {
    /// Relative consumer path.
    pub path: PathBuf,
    /// One-based source line.
    pub line: usize,
    /// One-based Unicode scalar column.
    pub column: usize,
    /// Arazzo workflow and step, when applicable.
    pub step: Option<String>,
    /// Imported SDK module, if traceable.
    pub package: Option<String>,
    /// Absolute local description identified by the source or SDK declaration.
    /// Absent for name-only matches, which are never patched.
    pub entry: Option<PathBuf>,
}

/// Local version evidence, not a claim about any registry.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Package {
    /// SDK name.
    pub name: String,
    /// Configured SDK version or the consumer's declared npm range.
    pub version: String,
    /// Last local release-state record for this package and backend, if present.
    pub published_version: Option<String>,
    /// Root-relative manifest path.
    pub path: PathBuf,
    /// Configured backend, or `npm` for a consumer dependency.
    pub profile: String,
    /// Absolute path to the local description, if known.
    pub entry: Option<PathBuf>,
    /// Selected operation IDs, empty for unrestricted targets.
    pub operation_ids: Vec<String>,
}

/// Source changes joined to consumer evidence for a single operation.
#[derive(Debug, Serialize, Default)]
pub struct OperationImpact {
    /// Prior operation ID.
    pub before: Option<String>,
    /// Candidate operation ID.
    pub after: Option<String>,
    /// Changed keyword and use-site addresses across both revisions.
    pub sources: Vec<Source>,
    /// Matching TypeScript calls, including possible unbound names.
    pub call_sites: Vec<Location>,
    /// Matching workflow steps.
    pub workflows: Vec<Location>,
    /// Matching configured SDK targets.
    pub targets: Vec<Package>,
    /// Review actions from the compatibility engine.
    pub migrations: BTreeSet<String>,
}

/// Consumer graph for a specific change, without private source text in reports.
#[derive(Debug, Serialize)]
pub struct ConsumerReport {
    /// At least one bound caller or workflow still references a renamed operation.
    pub migration_required: bool,
    /// Changed operations and their affected consumers.
    pub operations: Vec<OperationImpact>,
    /// Configured SDKs and locally declared dependency versions.
    pub packages: Vec<Package>,
    /// Scan limits, skipped files and evidence gaps.
    pub warnings: Vec<String>,
    #[serde(skip)]
    patch: String,
}

impl ConsumerReport {
    /// Review-only unified diff. Empty when no rename could be safely bound.
    #[must_use]
    pub fn migration_patch(&self) -> &str {
        &self.patch
    }

    /// Human-readable graph with navigable consumer locations.
    #[must_use]
    pub fn summary(&self) -> String {
        let mut text = format!(
            "{} operation(s) with source-level changes\n",
            self.operations.len()
        );
        for item in &self.operations {
            let mut label = item
                .before
                .as_deref()
                .or(item.after.as_deref())
                .unwrap_or("unnamed")
                .to_owned();
            if let (Some(before), Some(after)) = (&item.before, &item.after)
                && before != after
            {
                let _ = write!(label, " → {after}");
            }
            let _ = writeln!(
                text,
                "{label}: {} TypeScript call(s), {} workflow step(s), {} SDK target(s)",
                item.call_sites.len(),
                item.workflows.len(),
                item.targets.len()
            );
            for site in item.call_sites.iter().chain(&item.workflows) {
                let binding = site
                    .step
                    .as_deref()
                    .or(site.package.as_deref())
                    .unwrap_or("TypeScript");
                let confidence = if site.entry.is_none() {
                    " (possible name match)"
                } else {
                    ""
                };
                let _ = writeln!(
                    text,
                    "  {}:{}:{} {binding}{confidence}",
                    site.path.display(),
                    site.line,
                    site.column
                );
            }
            for suggestion in &item.migrations {
                let _ = writeln!(text, "  {suggestion}");
            }
        }
        for package in &self.packages {
            let _ = writeln!(
                text,
                "  {}@{} ({}, {})",
                package.name,
                package.version,
                package.profile,
                package.path.display()
            );
            if let Some(version) = &package.published_version {
                let _ = writeln!(text, "    Last recorded publish: {version}");
            }
        }
        for warning in &self.warnings {
            let _ = writeln!(text, "  warning: {warning}");
        }
        text.retain(|value| value == '\n' || !value.is_control());
        text
    }
}

fn absolute(path: &Path) -> Result<PathBuf, String> {
    Uri::from_path(path)
        .map_err(|error| error.to_string())?
        .as_path()
        .ok_or_else(|| format!("not a local path: {}", path.display()))
}

/// Join the existing wire comparison to a bounded, local-only consumer scan.
///
/// # Errors
/// Reports invalid paths and an unreadable scan root.
pub fn analyze_changes(
    old: &Path,
    new: &Path,
    root: &Path,
    changes: &[Change],
) -> Result<ConsumerReport, String> {
    let entries = [absolute(old)?, absolute(new)?];
    let mut index = ConsumerIndex::for_review(root)?;
    let renames = changes
        .iter()
        .any(|change| change.code == "wire-operation-id-renamed");
    let unique = if renames {
        [patch::unique_symbols(old)?, patch::unique_symbols(new)?]
    } else {
        Default::default()
    };
    let mut edits = patch::Edits::new();
    let mut migration_required = false;
    let mut groups = BTreeMap::new();
    for change in changes {
        let ids = (&change.operation_id_before, &change.operation_id_after);
        let route = change
            .source_before
            .as_ref()
            .or(change.source_after.as_ref())
            .and_then(operation_pointer);
        if ids == (&None, &None) && route.is_none() {
            continue;
        }
        let unnamed = if ids == (&None, &None) { route } else { None };
        let item = groups
            .entry((ids, unnamed))
            .or_insert_with(|| OperationImpact {
                before: ids.0.clone(),
                after: ids.1.clone(),
                ..OperationImpact::default()
            });
        if !change.migration.is_empty() {
            item.migrations.insert(change.migration.clone());
        }
        for source in [change.source_before.as_ref(), change.source_after.as_ref()]
            .into_iter()
            .chain(
                change
                    .schema_deltas
                    .iter()
                    .flat_map(|delta| [delta.source_before.as_ref(), delta.source_after.as_ref()]),
            )
            .flatten()
        {
            if !item.sources.contains(source) {
                item.sources.push(source.clone());
            }
        }
    }
    for item in groups.values_mut() {
        let rename = match (&item.before, &item.after) {
            (Some(before), Some(after)) if before != after => {
                item.migrations.insert(format!(
                    "Update workflow operationId {before} → {after} and review SDK method {} → {}.",
                    ts_identifier(before),
                    ts_identifier(after)
                ));
                if unique[0].contains(before) && unique[1].contains(after) {
                    Some(after.as_str())
                } else {
                    index.warnings.push(format!(
                        "Ambiguous operation or SDK symbol {before} → {after}; not patched."
                    ));
                    None
                }
            }
            _ => None,
        };
        let matches =
            |entry: &Option<PathBuf>| entry.as_ref().is_none_or(|path| entries.contains(path));
        let ids = item
            .before
            .iter()
            .chain(&item.after)
            .collect::<BTreeSet<_>>();
        let targets = ids
            .iter()
            .flat_map(|id| index.targets(id))
            .filter(|pkg| matches(&pkg.entry))
            .collect::<BTreeSet<_>>();
        let mut calls = BTreeSet::new();
        let mut steps = BTreeSet::new();
        for id in ids {
            let rename_to = rename.filter(|_| item.before.as_ref() == Some(id));
            let symbol = ts_identifier(id);
            for usage in index.calls.get(&symbol).into_iter().flatten() {
                if matches(&usage.site.entry) {
                    calls.insert(usage.site.clone());
                    if let Some(after) = rename_to
                        && usage.site.entry.is_some()
                        && ts_identifier(after) != symbol
                        && let Some(target) = targets.iter().find(|target| {
                            target.profile == "typescript-http"
                                && Some(&target.name) == usage.site.package.as_ref()
                                && target.entry == usage.site.entry
                        })
                    {
                        migration_required = true;
                        if target.operation_ids.is_empty()
                            || target.operation_ids.iter().any(|name| name == after)
                        {
                            usage.suggest(&mut edits, &ts_identifier(after));
                        }
                    }
                }
            }
            for usage in index.steps.get(id).into_iter().flatten() {
                if matches(&usage.site.entry) {
                    steps.insert(usage.site.clone());
                    if let Some(after) = rename_to
                        && usage.site.entry.is_some()
                    {
                        migration_required = true;
                        usage.suggest(&mut edits, after);
                    }
                }
            }
        }
        for pointer in item.sources.iter().filter_map(operation_pointer) {
            steps.extend(
                index
                    .routes
                    .get(&pointer)
                    .into_iter()
                    .flatten()
                    .filter(|site| matches(&site.entry))
                    .cloned(),
            );
        }
        item.call_sites = calls.into_iter().collect();
        item.workflows = steps.into_iter().collect();
        item.targets = targets.into_iter().collect();
    }
    let patch = patch::render(&index.sources, edits);
    let referenced = groups
        .values()
        .flat_map(|operation| {
            operation.targets.iter().map(|target| &target.name).chain(
                operation
                    .call_sites
                    .iter()
                    .filter_map(|site| site.package.as_ref()),
            )
        })
        .collect::<BTreeSet<_>>();
    index.packages.retain(|package| {
        referenced.contains(&package.name)
            && package
                .entry
                .as_ref()
                .is_none_or(|path| entries.contains(path))
    });
    Ok(ConsumerReport {
        migration_required,
        operations: groups.into_values().collect(),
        packages: index.packages,
        warnings: index.warnings,
        patch,
    })
}

fn operation_pointer(location: &Source) -> Option<String> {
    let mut parts = location.pointer.strip_prefix("/paths/")?.split('/');
    Some(format!("/paths/{}/{}", parts.next()?, parts.next()?))
}

#[cfg(test)]
mod tests;
