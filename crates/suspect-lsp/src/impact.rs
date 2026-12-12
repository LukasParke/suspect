use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;

use serde::Serialize;
use suspect_ir::{IrOperation, Method};
use suspect_low::Pointer;
use suspect_source::Uri;

use crate::consumers::{ConsumerIndex, Location};
use crate::meaning::{Index, Meaning};

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Impact {
    pub kind: ImpactKind,
    pub subject: String,
    pub via: String,
    pub distance: usize,
    pub source: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum ImpactKind {
    Operation,
    Workflow,
    Artifact,
    CallSite,
    Dependency,
    Traffic,
}

impl ImpactKind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Operation => "operation",
            Self::Workflow => "workflow step",
            Self::Artifact => "SDK target",
            Self::CallSite => "TypeScript call",
            Self::Dependency => "npm dependency",
            Self::Traffic => "recorded traffic",
        }
    }
}

#[derive(Default, Serialize)]
pub(crate) struct ImpactReport {
    origin: String,
    pub impacts: Vec<Impact>,
    operations: usize,
    workflows: usize,
    artifacts: usize,
    call_sites: usize,
    dependencies: usize,
    traffic: usize,
    consumers_scanned: bool,
    traffic_scanned: bool,
    pub warnings: Vec<String>,
}

impl ImpactReport {
    pub(crate) fn summary(&self) -> String {
        let mut parts = Vec::new();
        for (count, label) in [
            (self.operations, "operation"),
            (self.workflows, "workflow step"),
            (self.artifacts, "SDK target"),
            (self.call_sites, "TypeScript call"),
            (self.dependencies, "declared npm range"),
            (self.traffic, "recorded exchange"),
        ] {
            if count != 0 {
                parts.push(format!("{count} {label}(s)"));
            }
        }
        let mut summary = if parts.is_empty() {
            "no operations reached in loaded documents".to_owned()
        } else {
            format!("changing this reaches {}", parts.join(", "))
        };
        if !self.consumers_scanned {
            summary.push_str("; consumers not scanned");
        }
        if !self.traffic_scanned {
            summary.push_str("; traffic not analyzed");
        }
        if !self.warnings.is_empty() {
            summary.push_str("; incomplete evidence");
        }
        summary
    }
}

#[derive(Default)]
pub(crate) struct Evidence {
    consumers: Option<ConsumerIndex>,
    traffic: Option<(String, BTreeMap<String, usize>)>,
    warnings: Vec<String>,
}

impl Evidence {
    pub(crate) fn scan(
        root: &Path,
        cassette: Option<&Path>,
        index: &Index,
        document: &Uri,
    ) -> Self {
        let mut evidence = Self::default();
        if !document
            .as_path()
            .is_some_and(|path| path.starts_with(root))
        {
            evidence
                .warnings
                .push("Open the API inside its local workspace to index consumers.".to_owned());
            return evidence;
        }
        if !root.is_absolute() || root.parent().is_none() {
            evidence
                .warnings
                .push("Choose a project directory as workspace root.".to_owned());
            return evidence;
        }
        match ConsumerIndex::scan(root) {
            Ok(consumers) => {
                evidence.warnings.extend(consumers.warnings.iter().cloned());
                evidence.consumers = Some(consumers);
            }
            Err(error) => evidence.warnings.push(error),
        }
        if let Some(cassette) = cassette {
            match traffic_counts(root, cassette, index, document.as_str()) {
                Ok(counts) => evidence.traffic = Some((document.to_string(), counts)),
                Err(error) => evidence.warnings.push(error.to_owned()),
            }
        }
        evidence
    }
}

fn traffic_counts(
    root: &Path,
    cassette: &Path,
    index: &Index,
    document: &str,
) -> Result<BTreeMap<String, usize>, &'static str> {
    const LIMIT: u64 = 32 << 20;
    let root = root
        .canonicalize()
        .map_err(|_| "Workspace root unavailable.")?;
    let path = root
        .join(cassette)
        .canonicalize()
        .map_err(|_| "Recording unavailable.")?;
    if !path.starts_with(&root)
        || path.extension().is_none_or(|extension| extension != "scj")
        || !path.is_file()
    {
        return Err("Choose a .scj file inside this workspace.");
    }
    let file = std::fs::File::open(path).map_err(|_| "Cannot open the recording.")?;
    if !file.metadata().is_ok_and(|info| info.len() <= LIMIT) {
        return Err("Choose a recording of at most 32 MiB.");
    }
    let routes = index
        .operations(document)
        .ok_or("Open the API entry to match recorded traffic.")?;
    let operations = routes
        .keys()
        .map(|route| {
            let (method, path) = route.split_once(' ')?;
            Some(IrOperation {
                method: Method::from_key(&method.to_ascii_lowercase())?,
                path: path.to_owned(),
                ..IrOperation::default()
            })
        })
        .collect::<Option<Vec<_>>>()
        .ok_or("The API has an unsupported request method.")?;
    let (_, entries) = suspect_journal::read_cassette(std::io::Read::take(file, LIMIT))
        .map_err(|_| "Cannot validate recording. Check its format and body hashes.")?;
    if entries.is_empty() {
        return Err("The selected recording is empty.");
    }
    if operations.len().saturating_mul(entries.len()) > 10_000_000 {
        return Err("Choose a smaller sample for interactive traffic analysis.");
    }
    let mut counts = BTreeMap::new();
    for entry in entries {
        let key = suspect_journal::request_key(&entry.url);
        let path = suspect_journal::key_path(&key);
        if let Some(operation) = suspect_ir::resolve_request(&operations, &entry.method, path)? {
            *counts
                .entry(format!("{} {}", operation.method, operation.path))
                .or_default() += 1;
        }
    }
    Ok(counts)
}

#[derive(Clone, Copy)]
struct Reach<'a> {
    document: &'a str,
    route: &'a str,
    id: &'a str,
    distance: usize,
    pointer: &'a Pointer,
}

fn operations<'a>(
    index: &'a Index,
    uri: &'a str,
    meaning: &'a Meaning,
) -> impl Iterator<Item = Reach<'a>> {
    let mut seen = BTreeSet::new();
    let mut frontier = VecDeque::from([(uri, &meaning.pointer, 0usize)]);
    if let Some(target) = &meaning.ref_target {
        frontier.push_back((target.document.as_str(), &target.pointer, 0));
    }
    let mut reached = BTreeMap::new();
    while let Some((document, pointer, distance)) = frontier.pop_front() {
        if let [paths, path, rest @ ..] = pointer.tokens()
            && paths.as_ref() == "paths"
            && let Some(operations) = index.operations(document)
        {
            let method = rest.first().map(|token| token.as_ref());
            let direct = method.is_some_and(|name| name != "parameters" && name != "$ref");
            for &verb in crate::meaning::METHODS {
                if direct && method != Some(verb) {
                    continue;
                }
                let route = format!("{} {path}", verb.to_ascii_uppercase());
                if let Some((route, id)) = operations.get_key_value(&route) {
                    reached.entry((document, route)).or_insert(Reach {
                        document,
                        route,
                        distance,
                        pointer,
                        id,
                    });
                }
            }
        }
        let mut key = format!("{document}#{}", pointer.to_path());
        let root = document.len() + 1;
        loop {
            if !seen.insert(key.clone()) {
                break;
            }
            for reference in index.references_to(&key) {
                frontier.push_back((&reference.document, &reference.source, distance + 1));
            }
            let Some(separator) = key[root..].rfind('/') else {
                break;
            };
            key.truncate(root + separator);
        }
    }

    reached.into_values()
}

fn add_consumers(
    consumers: &ConsumerIndex,
    operation: Reach<'_>,
    related: &mut BTreeMap<(ImpactKind, String), Impact>,
    warnings: &mut Vec<String>,
) {
    let Reach {
        document,
        route,
        distance,
        id,
        ..
    } = operation;
    let Some(entry) = Uri::from(document).as_path() else {
        return;
    };
    let here =
        |path: &Option<std::path::PathBuf>| path.as_ref().is_none_or(|target| *target == entry);
    let mut add = |kind, subject: String, via: String| {
        let key = (kind, subject.clone());
        let impact = Impact {
            kind,
            subject,
            via,
            distance: distance + 1,
            source: document.to_owned(),
        };
        related
            .entry(key)
            .and_modify(|existing: &mut Impact| {
                if existing.distance > impact.distance {
                    *existing = impact.clone();
                }
            })
            .or_insert(impact);
    };
    let mut location = |kind, site: &Location| {
        if !here(&site.entry) {
            return;
        }
        let binding = site
            .step
            .as_deref()
            .or(site.package.as_deref())
            .unwrap_or("call");
        let certainty = if site.entry.is_some() {
            ""
        } else {
            " (possible name match)"
        };
        add(
            kind,
            format!("{}:{}:{}", site.path.display(), site.line, site.column),
            format!("{binding} → {route}{certainty}"),
        );
    };
    if let Some((method, path)) = route.split_once(' ') {
        let pointer = Pointer::root()
            .push("paths")
            .push(path)
            .push(&method.to_ascii_lowercase());
        for site in consumers.workflows_at(&pointer.to_path()) {
            location(ImpactKind::Workflow, site);
        }
    }
    if id.is_empty() {
        warnings.push(format!(
            "{route} has no operationId; name-based matches unavailable."
        ));
    } else {
        for site in consumers.workflows(id) {
            location(ImpactKind::Workflow, &site);
        }
        for site in consumers.call_sites(id) {
            location(ImpactKind::CallSite, &site);
        }
    }
    for target in consumers
        .targets(id)
        .into_iter()
        .filter(|target| target.entry.as_ref() == Some(&entry))
    {
        let published = target
            .published_version
            .as_ref()
            .map(|version| format!("; last recorded publish {version}"))
            .unwrap_or_default();
        add(
            ImpactKind::Artifact,
            format!(
                "{}@{} ({}{published})",
                target.name, target.version, target.profile
            ),
            format!("{} → {route}", target.path.display()),
        );
        if target.profile == "typescript-http" {
            for dependency in consumers
                .packages
                .iter()
                .filter(|pkg| pkg.profile == "npm" && pkg.name == target.name && here(&pkg.entry))
            {
                add(
                    ImpactKind::Dependency,
                    format!(
                        "{}@{} in {}",
                        dependency.name,
                        dependency.version,
                        dependency.path.display()
                    ),
                    format!("declares a dependency on {}", target.name),
                );
            }
        }
    }
}

pub(crate) fn impact_of(
    index: &Index,
    uri: &str,
    meaning: &Meaning,
    evidence: Option<&Evidence>,
) -> ImpactReport {
    let mut report = ImpactReport {
        origin: format!("{uri}#{}", meaning.pointer.to_path()),
        consumers_scanned: evidence.is_some_and(|data| data.consumers.is_some()),
        traffic_scanned: evidence
            .and_then(|data| data.traffic.as_ref())
            .is_some_and(|(source, _)| source == uri),
        warnings: evidence
            .map(|data| data.warnings.clone())
            .unwrap_or_default(),
        ..ImpactReport::default()
    };

    let mut related = BTreeMap::new();
    for operation in operations(index, uri, meaning) {
        let Reach {
            document,
            route,
            distance,
            pointer,
            id,
        } = operation;
        report.operations += 1;
        let relation = if distance == 0 {
            "contains"
        } else {
            "references"
        };
        let via = if id.is_empty() {
            format!("{relation} {pointer}")
        } else {
            format!("{id} {relation} {pointer}")
        };
        report.impacts.push(Impact {
            kind: ImpactKind::Operation,
            subject: route.to_owned(),
            via,
            distance,
            source: document.to_owned(),
        });
        let Some(evidence) = evidence else { continue };
        if let Some((source, counts)) = &evidence.traffic
            && source == document
        {
            report.traffic_scanned = true;
            if let Some(count) = counts.get(route) {
                report.traffic += count;
                report.impacts.push(Impact {
                    kind: ImpactKind::Traffic,
                    subject: format!("{count} exchange(s)"),
                    via: route.to_owned(),
                    distance: distance + 1,
                    source: document.to_owned(),
                });
            }
        }
        let Some(consumers) = &evidence.consumers else {
            continue;
        };

        add_consumers(consumers, operation, &mut related, &mut report.warnings);
    }
    for item in related.into_values() {
        match item.kind {
            ImpactKind::Artifact => report.artifacts += 1,
            ImpactKind::CallSite => report.call_sites += 1,
            ImpactKind::Workflow => report.workflows += 1,
            ImpactKind::Dependency => report.dependencies += 1,
            _ => {}
        }
        report.impacts.push(item);
    }
    report.impacts.sort_by(|left, right| {
        (left.distance, left.kind, &left.subject).cmp(&(right.distance, right.kind, &right.subject))
    });
    report
}

#[cfg(test)]
#[path = "impact_tests.rs"]
mod tests;
