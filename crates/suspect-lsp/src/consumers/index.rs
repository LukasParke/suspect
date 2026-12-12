use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use suspect_arazzo::{ArazzoDoc, SourceType};
use suspect_gen::filters::ts_identifier;
use suspect_low::{LowDoc, SpecFamily};
use suspect_source::{Source, Uri};

use super::patch::{Replacement, Usage};
use super::{Location, Package, absolute, typescript};

const MAX_BYTES: u64 = 64 * 1024 * 1024;
const MAX_FILE: u64 = 2 * 1024 * 1024;
const MAX_ENTRIES: usize = 32_768;

/// Reusable consumer index. No network access, source execution, or writes.
#[derive(Debug, Clone, Default)]
pub struct ConsumerIndex {
    /// Configured targets and npm dependency ranges.
    pub packages: Vec<Package>,
    /// Reasons the scan may be incomplete.
    pub warnings: Vec<String>,
    pub(super) calls: BTreeMap<String, Vec<Usage>>,
    pub(super) steps: BTreeMap<String, Vec<Usage>>,
    pub(super) routes: BTreeMap<String, Vec<Location>>,
    pub(super) sources: BTreeMap<PathBuf, String>,
}

impl ConsumerIndex {
    /// Index a local directory for editor queries, without retaining source files.
    ///
    /// # Errors
    /// Returns an error if the scan root is invalid or unreadable.
    pub fn scan(root: &Path) -> Result<Self, String> {
        Self::build(root, false)
    }

    pub(super) fn for_review(root: &Path) -> Result<Self, String> {
        Self::build(root, true)
    }

    /// Call candidates, including unbound methods whose spelling matches.
    #[must_use]
    pub fn call_sites(&self, operation_id: &str) -> Vec<Location> {
        self.calls
            .get(&ts_identifier(operation_id))
            .into_iter()
            .flatten()
            .map(|usage| usage.site.clone())
            .collect()
    }

    /// Steps addressed by operation ID across all workspace sources.
    #[must_use]
    pub fn workflows(&self, operation_id: &str) -> Vec<Location> {
        self.steps
            .get(operation_id)
            .into_iter()
            .flatten()
            .map(|usage| usage.site.clone())
            .collect()
    }

    /// Steps explicitly bound to one source, excluding ambiguous names.
    #[must_use]
    pub fn workflows_for(&self, entry: &Path, operation_id: &str) -> Vec<Location> {
        let Ok(entry) = absolute(entry) else {
            return Vec::new();
        };
        self.workflows(operation_id)
            .into_iter()
            .filter(|site| site.entry.as_ref() == Some(&entry))
            .collect()
    }

    /// Steps addressed by path pointer rather than operation ID.
    #[must_use]
    pub fn workflows_at(&self, pointer: &str) -> &[Location] {
        self.routes
            .get(pointer)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    /// SDK targets whose selectors include this operation.
    #[must_use]
    pub fn targets(&self, operation_id: &str) -> Vec<Package> {
        self.packages
            .iter()
            .filter(|target| {
                target.profile != "npm"
                    && (target.operation_ids.is_empty()
                        || target.operation_ids.iter().any(|id| id == operation_id))
            })
            .cloned()
            .collect()
    }

    fn build(root: &Path, review: bool) -> Result<Self, String> {
        let root = absolute(root)?;
        if !root.is_dir() {
            return Err(format!(
                "consumer root is not a directory: {}",
                root.display()
            ));
        }
        let mut index = Self::default();
        let mut files = Vec::new();
        let mut budget = MAX_ENTRIES;
        index.walk(&root, &mut files, &mut budget, 0)?;
        files.sort();
        let mut remaining = MAX_BYTES;
        let mut dependencies = Vec::new();
        let mut releases = BTreeMap::new();
        let mut parser = tree_sitter::Parser::new();
        for file in files {
            let relative = file
                .strip_prefix(&root)
                .map_err(|error| error.to_string())?
                .to_owned();
            let size = fs::metadata(&file)
                .map(|meta| meta.len())
                .unwrap_or_default();
            if size > MAX_FILE {
                index.warnings.push(format!(
                    "{}: file exceeds scan size limit",
                    relative.display()
                ));
                continue;
            }
            if size > remaining {
                index
                    .warnings
                    .push("consumer scan reached the workspace byte limit".into());
                break;
            }
            remaining -= size;
            let Ok(text) = fs::read_to_string(&file) else {
                index
                    .warnings
                    .push(format!("{}: unreadable or not UTF-8", relative.display()));
                continue;
            };
            let uri = Uri::from_path(&file).map_err(|error| error.to_string())?;
            if matches!(
                relative.file_name().and_then(|name| name.to_str()),
                Some("suspect.project.json" | "package.json" | ".release-state.json")
            ) {
                match serde_json::from_str::<Value>(&text) {
                    Ok(state) if relative.ends_with(".release-state.json") => {
                        releases.insert(relative.with_file_name("suspect.project.json"), state);
                    }
                    Ok(manifest) => index.manifest(
                        &relative,
                        &uri,
                        &manifest,
                        releases.remove(&relative),
                        &mut dependencies,
                    ),
                    Err(error) => index
                        .warnings
                        .push(format!("{}: {error}", relative.display())),
                }
            } else if typescript::is_source(&relative) {
                if let Err(message) =
                    typescript::scan(&mut parser, &relative, &text, &mut index.calls)
                {
                    index
                        .warnings
                        .push(format!("{}: {message}", relative.display()));
                } else if review {
                    index.sources.insert(relative, text);
                }
            } else if text.contains("arazzo") {
                let doc = LowDoc::parse(uri, Source::from_vec(text.as_bytes().to_vec()));
                if doc.sniff_family() == SpecFamily::Arazzo10 {
                    if doc.syntax_errors().is_empty() {
                        index.workflow(&relative, &doc, &text);
                        if review {
                            index.sources.insert(relative, text);
                        }
                    } else {
                        index
                            .warnings
                            .push(format!("{}: invalid Arazzo syntax", relative.display()));
                    }
                }
            }
        }
        index.bind_packages(dependencies);
        Ok(index)
    }

    fn walk(
        &mut self,
        dir: &Path,
        files: &mut Vec<PathBuf>,
        budget: &mut usize,
        depth: usize,
    ) -> Result<(), String> {
        if depth > 12 {
            self.warnings
                .push(format!("{}: directory depth limit", dir.display()));
            return Ok(());
        }
        let children = fs::read_dir(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
        for entry in children {
            if *budget == 0 {
                break;
            }
            *budget -= 1;
            if *budget == 0 {
                self.warnings
                    .push("consumer scan reached the workspace entry limit".into());
                break;
            }
            let entry = entry.map_err(|error| error.to_string())?;
            let kind = entry.file_type().map_err(|error| error.to_string())?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if (name.starts_with('.') && !(name == ".release-state.json" && kind.is_file()))
                || matches!(
                    name,
                    "target" | "node_modules" | "vendor" | "dist" | "build" | "coverage"
                )
            {
                continue;
            }
            if kind.is_dir() {
                self.walk(&entry.path(), files, budget, depth + 1)?;
            } else if kind.is_file()
                && (typescript::is_source(&entry.path())
                    || matches!(
                        entry.path().extension().and_then(|ext| ext.to_str()),
                        Some("yaml" | "yml" | "json")
                    ))
                && !matches!(name, "package-lock.json" | "tsconfig.json")
            {
                files.push(entry.path());
            }
        }
        Ok(())
    }

    fn manifest(
        &mut self,
        path: &Path,
        uri: &Uri,
        manifest: &Value,
        state: Option<Value>,
        dependencies: &mut Vec<Package>,
    ) {
        if path.ends_with("package.json") {
            for key in [
                "dependencies",
                "devDependencies",
                "peerDependencies",
                "optionalDependencies",
            ] {
                for (name, version) in manifest[key].as_object().into_iter().flatten() {
                    let Some(version) = version.as_str() else {
                        continue;
                    };
                    if version.contains([':', '/', '@']) {
                        continue;
                    }
                    dependencies.push(Package {
                        name: name.clone(),
                        version: version.into(),
                        published_version: None,
                        path: path.into(),
                        profile: "npm".into(),
                        entry: None,
                        operation_ids: vec![],
                    });
                }
            }
        } else {
            let entry = manifest["entry"]
                .as_str()
                .and_then(|value| uri.join(value).ok()?.as_path());
            for target in manifest["codegen"].as_array().into_iter().flatten() {
                let (Some(name), Some(version), Some(profile)) = (
                    target["package_name"].as_str(),
                    target["package_version"].as_str(),
                    target["profile"].as_str(),
                ) else {
                    self.warnings
                        .push(format!("{}: incomplete SDK target", path.display()));
                    continue;
                };
                let operation_ids = target["operation_id"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|value| value.as_str().map(str::to_owned))
                    .collect();
                let backend = profile.trim_end_matches("-http");
                let published_version = state.as_ref().and_then(|published| {
                    let mut releases = manifest["release"]["targets"]
                        .as_array()?
                        .iter()
                        .filter(|release| release["backend"] == backend);
                    let target = releases.next()?;
                    if target["package"] != name || releases.next().is_some() {
                        return None;
                    }
                    published[backend].as_str().map(str::to_owned)
                });
                self.packages.push(Package {
                    name: name.into(),
                    version: version.into(),
                    published_version,
                    path: path.into(),
                    profile: profile.into(),
                    entry: entry.clone(),
                    operation_ids,
                });
            }
        }
    }

    fn bind_packages(&mut self, dependencies: Vec<Package>) {
        let mut bindings = BTreeMap::<String, BTreeSet<Option<PathBuf>>>::new();
        for target in &self.packages {
            if target.profile == "typescript-http" {
                bindings
                    .entry(target.name.clone())
                    .or_default()
                    .insert(target.entry.clone());
            }
        }
        let resolve = |name: &str| {
            let candidates = bindings.get(name)?;
            (candidates.len() == 1)
                .then(|| candidates.first().cloned().flatten())
                .flatten()
        };
        let mut imported = BTreeSet::new();
        for usage in self.calls.values_mut().flatten() {
            if let Some(name) = &usage.site.package {
                imported.insert(name.clone());
                usage.site.entry = resolve(name);
            }
        }
        for mut dep in dependencies {
            if imported.contains(&dep.name) || bindings.contains_key(&dep.name) {
                dep.entry = resolve(&dep.name);
                self.packages.push(dep);
            }
        }
        self.packages.sort();
        self.packages.dedup();
    }

    fn workflow(&mut self, path: &Path, doc: &LowDoc, text: &str) {
        let workflow_doc = ArazzoDoc::new(doc);
        let sources: Vec<_> = workflow_doc
            .source_descriptions()
            .iter()
            .filter(|source| source.kind == SourceType::OpenApi)
            .collect();
        for workflow in workflow_doc.workflows() {
            for step in workflow.steps() {
                let (node, name, key, by_id) = if let Some(id) = step.operation_id() {
                    let (name, id) = id
                        .strip_prefix("$sourceDescriptions.")
                        .and_then(|rest| rest.split_once('.'))
                        .map_or((None, id), |(name, id)| (Some(name), id));
                    (step.node().get("operationId"), name, id, true)
                } else if let Some((name, pointer)) =
                    step.operation_path().and_then(|path| path.split_once('#'))
                {
                    let name = name
                        .trim_matches(['{', '}'])
                        .trim_start_matches("$sourceDescriptions.")
                        .trim_end_matches(".url")
                        .trim_end_matches('.');
                    (
                        step.node().get("operationPath"),
                        (!name.is_empty()).then_some(name),
                        pointer,
                        false,
                    )
                } else {
                    continue;
                };
                let Some(node) = node else { continue };
                let mut candidates = sources
                    .iter()
                    .filter(|source| name.is_none_or(|value| source.name == value));
                let entry = candidates
                    .next()
                    .filter(|_| candidates.next().is_none())
                    .and_then(|source| doc.uri().join(source.url).ok()?.as_path());
                let (line, column) = node.line_col();
                let site = Location {
                    path: path.to_owned(),
                    line: line as usize + 1,
                    column: column as usize + 1,
                    step: Some(format!("{}.{}", workflow.workflow_id, step.step_id)),
                    package: None,
                    entry,
                };
                if by_id {
                    let rewrite = if doc.inner().anchors().is_empty() {
                        Replacement::workflow(text, node.byte_range(), key)
                    } else {
                        None
                    };
                    self.steps
                        .entry(key.to_owned())
                        .or_default()
                        .push(Usage { site, rewrite });
                } else {
                    self.routes.entry(key.to_owned()).or_default().push(site);
                }
            }
        }
    }
}
