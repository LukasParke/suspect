//! Renames local documents so that generated files are the same on every machine.

use std::{collections::BTreeMap, sync::Arc};

use suspect_source::Uri;

use super::{
    Contract, ContractDiagnostic, SchemaContext, SchemaNode, SchemaReference, SourceId,
    http::{HttpIndex, OperationNode},
};

const ROOT: &str = "file:///";

/// The deepest folder that holds every local document of a contract.
///
/// [`LocalRoot::portable`] names documents as if that folder were the file
/// system root: `file:///home/me/pets/api.yaml` becomes `file:///api.yaml`.
/// Relative references between the documents still hold. Documents that were
/// fetched over HTTP keep their URL, which relative servers resolve against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalRoot(String);

impl LocalRoot {
    /// `None` when there is nothing to rename.
    #[must_use]
    pub fn of(contract: &Contract) -> Option<Self> {
        let mut folders = contract
            .documents
            .keys()
            .map(Uri::as_str)
            .filter(|uri| uri.starts_with(ROOT))
            .filter_map(|uri| uri.rfind('/').map(|end| &uri[..=end]));
        let mut root = folders.next()?;
        for folder in folders {
            while !folder.starts_with(root) {
                let parent = root.trim_end_matches('/').rfind('/')?;
                root = &root[..=parent];
            }
        }
        (root.len() > ROOT.len()).then(|| Self(root.to_owned()))
    }

    /// The machine-independent name of `source`.
    #[must_use]
    pub fn portable(&self, source: &SourceId) -> SourceId {
        SourceId {
            document: self.uri(&source.document),
            pointer: source.pointer.clone(),
        }
    }

    /// The file that a [`portable`](Self::portable) name came from.
    #[must_use]
    pub fn original(&self, source: &SourceId) -> SourceId {
        SourceId {
            document: rename(source.document.as_str(), ROOT, &self.0)
                .and_then(|uri| Uri::parse(&uri).ok())
                .unwrap_or_else(|| source.document.clone()),
            pointer: source.pointer.clone(),
        }
    }

    pub(super) fn uri(&self, uri: &Uri) -> Uri {
        rename(uri.as_str(), &self.0, ROOT)
            .and_then(|uri| Uri::parse(&uri).ok())
            .unwrap_or_else(|| uri.clone())
    }
    pub(super) fn text(&self, uri: &str) -> String {
        rename(uri, &self.0, ROOT).unwrap_or_else(|| uri.to_owned())
    }
    pub(super) fn optional(&self, source: Option<&SourceId>) -> Option<SourceId> {
        source.map(|source| self.portable(source))
    }
    fn list(&self, sources: &[SourceId]) -> Vec<SourceId> {
        sources.iter().map(|source| self.portable(source)).collect()
    }
    pub(super) fn keys<K: Ord, V, W>(
        map: &BTreeMap<K, V>,
        key: impl Fn(&K) -> K,
        value: impl Fn(&V) -> W,
    ) -> BTreeMap<K, W> {
        map.iter().map(|(k, v)| (key(k), value(v))).collect()
    }
}

fn rename(uri: &str, from: &str, to: &str) -> Option<String> {
    uri.strip_prefix(from).map(|rest| format!("{to}{rest}"))
}

impl Contract {
    /// This contract with every local document named by [`LocalRoot::portable`].
    /// Document contents are shared, not copied.
    #[must_use]
    pub fn with_portable_documents(&self, root: &LocalRoot) -> Self {
        let id = |source: &SourceId| root.portable(source);
        Self {
            entry: root.uri(&self.entry),
            openapi_version: self.openapi_version.clone(),
            documents: LocalRoot::keys(&self.documents, |uri| root.uri(uri), Arc::clone),
            schemas: LocalRoot::keys(&self.schemas, id, |node| node.renamed(root)),
            roots: root.list(&self.roots),
            diagnostics: self
                .diagnostics
                .iter()
                .map(|diagnostic| ContractDiagnostic {
                    source: id(&diagnostic.source),
                    ..diagnostic.clone()
                })
                .collect(),
            reference_targets: LocalRoot::keys(&self.reference_targets, id, |target| {
                root.optional(target.as_ref())
            }),
            source_versions: LocalRoot::keys(&self.source_versions, id, Clone::clone),
            schema_contexts: LocalRoot::keys(&self.schema_contexts, id, |contexts| {
                contexts
                    .iter()
                    .map(|context| context.renamed(root))
                    .collect()
            }),
            resources: self.resources.renamed(root),
            http: HttpIndex {
                operations: self
                    .http
                    .operations
                    .iter()
                    .map(|operation| operation.renamed(root))
                    .collect(),
            },
            origins: self
                .origins
                .iter()
                .map(|(merged, origin)| (id(merged), id(origin)))
                .collect(),
        }
    }
}

impl SchemaNode {
    fn renamed(&self, root: &LocalRoot) -> Self {
        Self {
            id: root.portable(&self.id),
            span: self.span.clone(),
            dialect: self.dialect.clone(),
            dialect_source: root.optional(self.dialect_source.as_ref()),
            default_dialect_source: root.optional(self.default_dialect_source.as_ref()),
            children: root.list(&self.children),
            references: self
                .references
                .iter()
                .map(|reference| SchemaReference {
                    keyword: reference.keyword.clone(),
                    target: root.optional(reference.target.as_ref()),
                })
                .collect(),
        }
    }
}

impl SchemaContext {
    fn renamed(&self, root: &LocalRoot) -> Self {
        Self {
            version: self.version.clone(),
            version_source: root.portable(&self.version_source),
            dialect: self.dialect.clone(),
            dialect_source: root.optional(self.dialect_source.as_ref()),
            default_dialect_source: root.optional(self.default_dialect_source.as_ref()),
        }
    }
}

impl OperationNode {
    fn renamed(&self, root: &LocalRoot) -> Self {
        Self {
            source: root.portable(&self.source),
            method: self.method.clone(),
            kind: self.kind,
            route: self.route.clone(),
            path_item: root.portable(&self.path_item),
            callback: self
                .callback
                .as_ref()
                .map(|(source, name)| (root.portable(source), name.clone())),
            parameters: root.list(&self.parameters),
            servers: root.optional(self.servers.as_ref()),
            security: root.optional(self.security.as_ref()),
        }
    }
}
