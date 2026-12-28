//! Resource names under [`LocalRoot`].

use super::{
    super::{LocalRoot, SourceId},
    DynamicReference, Resource, ResourceIndex, ResourceScope, SchemaAnchor,
};

impl ResourceIndex {
    pub(in crate::contract) fn renamed(&self, root: &LocalRoot) -> Self {
        let id = |source: &SourceId| root.portable(source);
        let scope = |scope: &Option<ResourceScope>| scope.as_ref().map(|scope| scope.renamed(root));
        Self {
            documents: LocalRoot::keys(&self.documents, |uri| root.uri(uri), scope),
            resources: LocalRoot::keys(&self.resources, id, |all| {
                all.iter().map(|resource| resource.renamed(root)).collect()
            }),
            scopes: LocalRoot::keys(&self.scopes, id, |all| all.iter().map(scope).collect()),
            aliases: LocalRoot::keys(
                &self.aliases,
                |name| root.text(name),
                |owners| owners.iter().map(id).collect(),
            ),
            dynamics: LocalRoot::keys(&self.dynamics, id, |dynamic| dynamic.renamed(root)),
        }
    }
}

impl Resource {
    fn renamed(&self, root: &LocalRoot) -> Self {
        Self {
            source: root.portable(&self.source),
            kind: self.kind,
            canonical_uri: root.text(&self.canonical_uri),
            base_uri: root.text(&self.base_uri),
            declaration_source: root.optional(self.declaration_source.as_ref()),
            aliases: self.aliases.iter().map(|name| root.text(name)).collect(),
            anchors: self.anchors.iter().map(|a| a.renamed(root)).collect(),
        }
    }
}

impl SchemaAnchor {
    fn renamed(&self, root: &LocalRoot) -> Self {
        Self {
            name: self.name.clone(),
            source: root.portable(&self.source),
            target: root.portable(&self.target),
            resource: root.portable(&self.resource),
            kind: self.kind,
        }
    }
}

impl ResourceScope {
    fn renamed(&self, root: &LocalRoot) -> Self {
        Self {
            resource: root.portable(&self.resource),
            schema_root: root.optional(self.schema_root.as_ref()),
            base_uri: root.text(&self.base_uri),
            base_source: root.optional(self.base_source.as_ref()),
            address: root.text(&self.address),
        }
    }
}

impl DynamicReference {
    fn renamed(&self, root: &LocalRoot) -> Self {
        Self {
            source: root.portable(&self.source),
            initial_target: root.optional(self.initial_target.as_ref()),
            initial_resource: root.optional(self.initial_resource.as_ref()),
            dynamic_anchor: self.dynamic_anchor.clone(),
            candidates: self.candidates.iter().map(|a| a.renamed(root)).collect(),
        }
    }
}
