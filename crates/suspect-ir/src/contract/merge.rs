//! Writes an `allOf` that only adds members to an object as that object.
//!
//! `allOf: [{$ref: Base}, {properties: …}]` is how OpenAPI documents extend a
//! schema. Its value is one object, and a merged schema says so with keywords
//! that every reader understands. A merge happens only when the result accepts
//! exactly the same values; every other `allOf` stays as it was declared.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde_json::{Map, Value};
use suspect_ref::resource_uri;

use super::{
    Contract, ContractDiagnostic, ContractSeverity, SchemaDialect, SchemaId, SchemaNode,
    SchemaReference, SourceId,
    shape::{self, Kind},
};

/// Schemas one merge may read, against documents that expand without end.
const MAX_ATOMS: usize = 4096;
const MAX_DEPTH: usize = 64;

impl Contract {
    /// This contract with each `allOf` that describes one object written as
    /// that object, when both accept exactly the same values.
    ///
    /// The merged schema keeps its address. A member that was declared inline
    /// moves to `properties`; one that comes from a named schema and declares a
    /// type of its own refers to it, so that the type stays shared.
    /// [`Contract::origin`] finds the declaration of a moved schema.
    #[must_use]
    pub fn with_merged_objects(&self) -> Self {
        let mut merger = Merger {
            original: self,
            contract: self.clone(),
            targets: self
                .schemas
                .values()
                .flat_map(|node| &node.references)
                .filter_map(|reference| reference.target.clone())
                .chain(self.reference_targets.values().flatten().cloned())
                .collect(),
            settled: BTreeMap::new(),
            merging: Vec::new(),
            atoms: 0,
        };
        for schema in self.schemas() {
            if !schema.ignores_ref_siblings() && schema.raw().get("allOf").is_some() {
                merger.settle(schema.id());
            }
        }
        merger.contract
    }

    /// Where `source` was declared, when merging moved it; `source` otherwise.
    #[must_use]
    pub fn origin(&self, source: &SourceId) -> SourceId {
        let mut pointer = source.pointer.as_str();
        loop {
            let at = SourceId {
                document: source.document.clone(),
                pointer: pointer.to_owned(),
            };
            if let Some(origin) = self.origins.get(&at) {
                return SourceId {
                    document: origin.document.clone(),
                    pointer: format!("{}{}", origin.pointer, &source.pointer[pointer.len()..]),
                };
            }
            let Some((parent, _)) = pointer.rsplit_once('/') else {
                return source.clone();
            };
            pointer = parent;
        }
    }

    /// [`Contract::origin`] of a source address that was written down as text.
    #[must_use]
    pub fn origin_at(&self, document: &str, pointer: &str) -> Option<SourceId> {
        let (document, _) = self
            .documents()
            .find(|(known, _)| known.as_str() == document)?;
        Some(self.origin(&SourceId {
            document: document.clone(),
            pointer: pointer.to_owned(),
        }))
    }

    /// Whether `schema` was an `allOf` before [`Contract::with_merged_objects`].
    #[must_use]
    pub fn is_merged(&self, schema: &SchemaId) -> bool {
        self.origins.get(schema) == Some(schema)
    }
}

/// The parts of one merged schema, before they are placed in the document.
enum Part {
    /// The same schema at a new address.
    Move(SchemaId),
    /// A reference to a schema that stays where it is.
    Refer(SchemaId),
    Merged(Box<Merged>),
    /// Parts that don't merge exactly, still under `allOf`.
    All(Vec<Part>),
}

struct Merged {
    /// The first schema it was made from.
    source: SchemaId,
    keywords: Map<String, Value>,
    properties: Option<Vec<(String, Part)>>,
    items: Option<Part>,
}

/// A schema at its new address, and where it was declared.
struct Placed {
    to: SchemaId,
    from: SchemaId,
    target: Option<SchemaId>,
}

struct Merger<'a> {
    original: &'a Contract,
    contract: Contract,
    /// Everything a reference names. Those schemas can't move.
    targets: BTreeSet<SourceId>,
    /// Whether each visited `allOf` is done; `false` while it is being merged.
    settled: BTreeMap<SchemaId, bool>,
    /// The schemas being merged, to stop at a recursive combination.
    merging: Vec<BTreeSet<SchemaId>>,
    atoms: usize,
}

impl Merger<'_> {
    fn raw(&self, id: &SchemaId) -> Option<&Value> {
        self.contract.source(id)
    }

    fn is_old(&self, id: &SchemaId) -> bool {
        self.contract
            .schemas
            .get(id)
            .is_some_and(|node| matches!(node.dialect, SchemaDialect::OpenApi30))
    }

    fn settle(&mut self, id: &SchemaId) {
        if self.settled.contains_key(id) || self.contract.schema(id).is_none() {
            return;
        }
        self.settled.insert(id.clone(), false);
        for inner in self.inside(id) {
            self.settle(&inner);
        }
        if !self.targeted_inside(id)
            && let Some(part) = self.intersection(id)
        {
            self.replace(id, part);
        }
        self.settled.insert(id.clone(), true);
    }

    /// Every `allOf` declared inside `id`, innermost first.
    fn inside(&self, id: &SchemaId) -> Vec<SchemaId> {
        let mut found = Vec::new();
        let mut pending = self.children(id);
        while let Some(at) = pending.pop() {
            pending.extend(self.children(&at));
            if self.raw(&at).is_some_and(|raw| raw.get("allOf").is_some()) {
                found.push(at);
            }
        }
        found.sort_by_key(|at| std::cmp::Reverse(at.pointer.len()));
        found
    }

    fn children(&self, id: &SchemaId) -> Vec<SchemaId> {
        self.contract
            .schemas
            .get(id)
            .map(|node| node.children.clone())
            .unwrap_or_default()
    }

    /// Whether something refers to a schema that merging `id` would move.
    fn targeted_inside(&self, id: &SchemaId) -> bool {
        let inside = id.child("allOf");
        self.targets
            .range(inside.clone()..)
            .take_while(|target| {
                target.document == id.document && target.pointer.starts_with(&inside.pointer)
            })
            .any(|target| within(target, &inside))
    }

    /// `id` as one schema, or `None` when that would change what it accepts.
    fn intersection(&mut self, id: &SchemaId) -> Option<Part> {
        let raw = self.raw(id)?.as_object()?.clone();
        let members = (0..raw.get("allOf")?.as_array()?.len())
            .map(|index| id.child("allOf").child(&index.to_string()))
            .filter(|member| !self.raw(member).is_some_and(only_annotations))
            .collect::<Vec<_>>();
        let own = raw.keys().any(|key| key != "allOf" && !annotation(key));
        if !own
            && !raw.contains_key("discriminator")
            && let [only] = members.as_slice()
            && self.is_reference(only)
        {
            // OpenAPI 3.0 ignores what stands beside a `$ref`, so `allOf` is how
            // a member there describes itself.
            if raw.len() > 1 && self.is_old(id) {
                return None;
            }
            return Some(Part::Refer(self.target(only)?));
        }
        let mut atoms = Vec::new();
        self.expand(id, id, 0, &mut atoms)?;
        self.merge(id, &atoms)
            .map(|merged| Part::Merged(merged.into()))
    }

    /// The schemas that `id` is the intersection of, with references followed.
    fn expand(
        &mut self,
        root: &SchemaId,
        id: &SchemaId,
        depth: usize,
        out: &mut Vec<SchemaId>,
    ) -> Option<()> {
        self.atoms += 1;
        if depth > MAX_DEPTH || out.len() > MAX_ATOMS || self.atoms > 250 * MAX_ATOMS {
            return None;
        }
        // A schema that is being merged contains this one, so it has no end.
        if id != root && self.settled.get(id) == Some(&false) && !within(id, root) {
            return None;
        }
        let schema = self.contract.schema(id)?;
        let dialect = &self.contract.schemas.get(root)?.dialect;
        if schema.dialect() != dialect
            || self.contract.diagnostics.iter().any(|diagnostic| {
                diagnostic.source == *id && diagnostic.severity == ContractSeverity::Error
            })
        {
            return None;
        }
        let reference_only = schema.ignores_ref_siblings();
        let raw = schema.raw().as_object()?;
        if !reference_only && !raw.keys().all(|key| annotation(key) || merges(key)) {
            return None;
        }
        // `nullable` is a keyword in OpenAPI 3.0 only, and only beside `type`.
        if raw.contains_key("nullable")
            && !(matches!(dialect, SchemaDialect::OpenApi30) && raw.contains_key("type"))
        {
            return None;
        }
        let has_reference = raw.contains_key("$ref");
        let members = raw
            .get("allOf")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        let own = !reference_only
            && raw
                .keys()
                .any(|key| !matches!(key.as_str(), "$ref" | "allOf"));
        if has_reference {
            let target = self.target(id)?;
            if out.contains(&target) {
                return None;
            }
            self.settle(&target);
            self.expand(root, &target, depth + 1, out)?;
        }
        if !reference_only {
            for index in 0..members {
                self.expand(
                    root,
                    &id.child("allOf").child(&index.to_string()),
                    depth + 1,
                    out,
                )?;
            }
        }
        if own {
            out.push(id.clone());
        }
        Some(())
    }

    fn target(&self, id: &SchemaId) -> Option<SchemaId> {
        self.contract
            .schemas
            .get(id)?
            .references
            .iter()
            .find(|reference| reference.keyword == "$ref")?
            .target
            .clone()
    }

    /// Whether `id` is another schema under a new description at most.
    fn is_reference(&self, id: &SchemaId) -> bool {
        self.contract.schema(id).is_some_and(|schema| {
            schema.raw().get("$ref").is_some()
                && (schema.ignores_ref_siblings()
                    || schema
                        .raw()
                        .as_object()
                        .is_some_and(|raw| raw.keys().all(|key| key == "$ref" || annotation(key))))
        })
    }

    /// The schema that `id` names, through any number of references.
    fn named(&self, id: &SchemaId) -> SchemaId {
        let mut at = id.clone();
        for _ in 0..MAX_DEPTH {
            if !self.is_reference(&at) {
                break;
            }
            let Some(target) = self.target(&at) else {
                break;
            };
            at = target;
        }
        at
    }

    /// Whether every value of `derived` is a value of `base`, because the
    /// document declares it with `allOf`.
    fn extends(&self, derived: &SchemaId, base: &SchemaId) -> bool {
        let mut pending = vec![derived.clone()];
        let mut seen = BTreeSet::new();
        while let Some(at) = pending.pop() {
            if at == *base {
                return true;
            }
            if seen.len() > MAX_ATOMS || !seen.insert(at.clone()) {
                continue;
            }
            let Some(schema) = self.original.schema(&at) else {
                continue;
            };
            pending.extend(
                schema
                    .references()
                    .iter()
                    .filter(|reference| reference.keyword == "$ref")
                    .filter_map(|reference| reference.target.clone()),
            );
            if !schema.ignores_ref_siblings()
                && let Some(members) = schema.raw().get("allOf").and_then(Value::as_array)
            {
                pending.extend(
                    (0..members.len()).map(|index| at.child("allOf").child(&index.to_string())),
                );
            }
        }
        false
    }

    /// One schema that accepts what all of `atoms` accept.
    fn merge(&mut self, root: &SchemaId, atoms: &[SchemaId]) -> Option<Merged> {
        let source = atoms.first()?.clone();
        let set = atoms.iter().cloned().collect::<BTreeSet<_>>();
        if self.merging.len() > MAX_DEPTH || self.merging.contains(&set) {
            return None;
        }
        let mut keywords = Keywords::new(self.is_old(root));
        let mut properties = Vec::<(String, Vec<SchemaId>)>::new();
        let mut has_properties = false;
        let mut items = Vec::new();
        for atom in atoms {
            let raw = self.raw(atom)?.as_object()?;
            keywords.add(raw, atom == root)?;
            if let Some(declared) = raw.get("properties") {
                has_properties = true;
                for name in declared.as_object()?.keys() {
                    let at = atom.child("properties").child(name);
                    match properties.iter_mut().find(|(known, _)| known == name) {
                        Some((_, sources)) => sources.push(at),
                        None => properties.push((name.clone(), vec![at])),
                    }
                }
            }
            if raw.contains_key("items") {
                items.push(atom.child("items"));
            }
        }
        let keywords = keywords.finish(&properties)?;
        if has_properties && self.moves_an_identity(root, atoms) {
            return None;
        }
        self.merging.push(set);
        let merged = Merged {
            source,
            keywords,
            properties: has_properties.then(|| {
                properties
                    .into_iter()
                    .map(|(name, sources)| (name, self.combine(root, &sources)))
                    .collect()
            }),
            items: (!items.is_empty()).then(|| self.combine(root, &items)),
        };
        self.merging.pop();
        Some(merged)
    }

    /// Anchors and embedded resources are found by where they are.
    fn moves_an_identity(&self, root: &SchemaId, atoms: &[SchemaId]) -> bool {
        fn has_identity(value: &Value) -> bool {
            match value {
                Value::Object(map) => map.iter().any(|(key, value)| {
                    matches!(
                        key.as_str(),
                        "$id"
                            | "$schema"
                            | "$anchor"
                            | "$dynamicAnchor"
                            | "$dynamicRef"
                            | "$recursiveAnchor"
                            | "$recursiveRef"
                            | "$defs"
                    ) || has_identity(value)
                }),
                Value::Array(items) => items.iter().any(has_identity),
                _ => false,
            }
        }
        atoms
            .iter()
            .filter(|atom| within(atom, root) || atom.document != root.document)
            .any(|atom| self.raw(atom).is_some_and(has_identity))
    }

    /// The intersection of schemas that describe the same member.
    fn combine(&mut self, root: &SchemaId, sources: &[SchemaId]) -> Part {
        let mut left = Vec::<SchemaId>::new();
        for source in sources {
            let named = self.named(source);
            if left.iter().any(|known| {
                let known_name = self.named(known);
                known_name == named
                    || self.raw(known) == self.raw(source)
                        && (known.document == source.document
                            || !self.raw(source).is_some_and(refers))
                    || self.extends(&known_name, &named)
            }) {
                continue;
            }
            left.retain(|known| !self.extends(&named, &self.named(known)));
            left.push(source.clone());
        }
        if let [only] = left.as_slice() {
            // The last declaration has the description that was written for here.
            let last = sources
                .last()
                .filter(|last| self.named(last) == self.named(only));
            return self.place(root, last.unwrap_or(only));
        }
        let mut atoms = Vec::new();
        let expanded = left
            .iter()
            .try_for_each(|source| self.expand(root, source, 0, &mut atoms));
        if expanded.is_some()
            && let Some(merged) = self.merge(root, &atoms)
        {
            return Part::Merged(merged.into());
        }
        Part::All(left.iter().map(|source| self.place(root, source)).collect())
    }

    /// Schemas under `root` move with it. Others stay, and are repeated only
    /// when that doesn't declare a type a second time.
    fn place(&self, root: &SchemaId, source: &SchemaId) -> Part {
        if within(source, root) || !self.declares_type(source) {
            Part::Move(source.clone())
        } else {
            Part::Refer(source.clone())
        }
    }

    fn declares_type(&self, id: &SchemaId) -> bool {
        let mut pending = vec![id.clone()];
        while let Some(at) = pending.pop() {
            let declares = self.contract.schema(&at).is_none_or(|schema| {
                !schema.ignores_ref_siblings()
                    && (schema.raw().get("type").and_then(Value::as_str) == Some("object")
                        || schema.raw().as_object().is_some_and(|raw| {
                            raw.keys().any(|key| {
                                matches!(
                                    key.as_str(),
                                    "properties"
                                        | "patternProperties"
                                        | "additionalProperties"
                                        | "enum"
                                        | "const"
                                        | "allOf"
                                        | "anyOf"
                                        | "oneOf"
                                        | "not"
                                        | "if"
                                        | "prefixItems"
                                )
                            })
                        }))
            });
            if declares {
                return true;
            }
            pending.extend(self.children(&at));
        }
        false
    }

    /// Puts `part` at `id` and forgets the schemas that were inside.
    fn replace(&mut self, id: &SchemaId, part: Part) {
        let own = self
            .raw(id)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let mut placed = Vec::new();
        let mut value = self.write(&part, id, &mut placed);
        if let Part::Refer(_) = part
            && !self.is_old(id)
            && let Some(value) = value.as_object_mut()
        {
            for key in ["description", "title", "deprecated"] {
                value.remove(key);
            }
            value.extend(own.into_iter().filter(|(key, _)| annotation(key)));
        }

        let spans = &self.contract.documents[&id.document].spans;
        let whole = self.contract.schemas[id].span.clone();
        let mut moved = BTreeMap::new();
        for part in &placed {
            let from = &part.from;
            // What another document declares is found at the whole schema.
            moved
                .entry(part.to.pointer.clone())
                .or_insert(whole.clone());
            if from.document == id.document {
                for (pointer, span) in spans
                    .range(from.pointer.clone()..)
                    .take_while(|(pointer, _)| pointer.starts_with(&from.pointer))
                {
                    let tail = &pointer[from.pointer.len()..];
                    if tail.is_empty() || tail.starts_with('/') {
                        moved.insert(format!("{}{tail}", part.to.pointer), span.clone());
                    }
                }
            }
        }
        let document = Arc::make_mut(
            self.contract
                .documents
                .get_mut(&id.document)
                .expect("indexed schema has a document"),
        );
        *document
            .raw
            .pointer_mut(&id.pointer)
            .expect("indexed schema has a value") = value;
        document
            .spans
            .retain(|pointer, _| !inside(pointer, &id.pointer));
        document.spans.extend(
            moved
                .into_iter()
                .filter(|(pointer, _)| document.raw.pointer(pointer).is_some()),
        );
        document.spans.insert(id.pointer.clone(), whole.clone());

        let diagnostics = placed
            .iter()
            .filter(|part| part.to != *id)
            .flat_map(|part| {
                self.contract
                    .diagnostics
                    .iter()
                    .filter(|diagnostic| diagnostic.source == part.from)
                    .map(|diagnostic| ContractDiagnostic {
                        source: part.to.clone(),
                        ..diagnostic.clone()
                    })
            })
            .collect::<Vec<_>>();
        self.contract
            .diagnostics
            .retain(|diagnostic| diagnostic.source == *id || !within(&diagnostic.source, id));
        self.contract.diagnostics.extend(diagnostics);

        let origins = placed
            .iter()
            .map(|part| {
                let origin = if part.to == *id {
                    id.clone()
                } else {
                    self.contract.origin(&part.from)
                };
                (part.to.clone(), origin)
            })
            .collect::<Vec<_>>();
        let nodes = placed
            .iter()
            .map(|part| {
                let from = self.contract.schemas.get(&part.from);
                (
                    part.to.clone(),
                    part.target.clone(),
                    from.filter(|_| part.from.document == id.document && part.to != *id)
                        .map_or_else(|| whole.clone(), |node| node.span.clone()),
                )
            })
            .collect::<Vec<_>>();
        let gone = |at: &SourceId| at != id && within(at, id);
        self.contract.schemas.retain(|at, _| !gone(at));
        self.contract.reference_targets.retain(|at, _| !gone(at));
        self.contract.source_versions.retain(|at, _| !gone(at));
        self.contract.schema_contexts.retain(|at, _| !gone(at));
        self.contract.resources.scopes.retain(|at, _| !gone(at));
        self.contract.origins.retain(|at, _| !gone(at));
        self.contract.origins.extend(origins);

        let version = self.contract.source_versions.get(id).cloned();
        let contexts = self.contract.schema_contexts.get(id).cloned();
        let scopes = self.contract.resources.scopes.get(id).cloned();
        let node = self.contract.schemas[id].clone();
        for (to, target, span) in nodes {
            let children = {
                let raw = self
                    .contract
                    .source(&to)
                    .expect("a placed schema has a value");
                shape::children(
                    &to,
                    raw,
                    Kind::Schema,
                    version.as_deref().unwrap_or_default(),
                )
                .into_iter()
                .map(|(child, _)| child)
                .collect()
            };
            self.contract.reference_targets.remove(&to);
            if let Some(target) = &target {
                self.contract
                    .reference_targets
                    .insert(to.clone(), Some(target.clone()));
            }
            if to != *id {
                if let Some(version) = &version {
                    self.contract
                        .source_versions
                        .insert(to.clone(), version.clone());
                }
                if let Some(contexts) = &contexts {
                    self.contract
                        .schema_contexts
                        .insert(to.clone(), contexts.clone());
                }
                if let Some(scopes) = &scopes {
                    self.contract.resources.scopes.insert(
                        to.clone(),
                        scopes
                            .iter()
                            .map(|scope| scope.clone().map(|scope| scope.at_source(&to)))
                            .collect(),
                    );
                }
            }
            self.contract.schemas.insert(
                to.clone(),
                SchemaNode {
                    id: to,
                    span,
                    children,
                    references: target
                        .map(|target| SchemaReference {
                            keyword: "$ref".into(),
                            target: Some(target),
                        })
                        .into_iter()
                        .collect(),
                    ..node.clone()
                },
            );
        }
    }

    /// The JSON of `part` at `to`, with every schema in it listed in `placed`.
    fn write(&self, part: &Part, to: &SchemaId, placed: &mut Vec<Placed>) -> Value {
        match part {
            Part::Move(from) => {
                let mut value = self.raw(from).cloned().unwrap_or_default();
                let mut pending = vec![from.clone()];
                while let Some(at) = pending.pop() {
                    let tail = &at.pointer[from.pointer.len()..];
                    let target = self.target(&at);
                    if from.document != to.document
                        && let Some(target) = &target
                        && let Some(reference) = value.pointer_mut(&format!("{tail}/$ref"))
                    {
                        *reference = reference_to(target, to).into();
                    }
                    placed.push(Placed {
                        to: SourceId {
                            document: to.document.clone(),
                            pointer: format!("{}{tail}", to.pointer),
                        },
                        from: at.clone(),
                        target,
                    });
                    pending.extend(self.children(&at));
                }
                value
            }
            Part::Refer(target) => {
                placed.push(Placed {
                    to: to.clone(),
                    from: target.clone(),
                    target: Some(target.clone()),
                });
                let mut value =
                    Map::from_iter([("$ref".to_owned(), Value::from(reference_to(target, to)))]);
                if !self.is_old(target)
                    && let Some(raw) = self.raw(target)
                {
                    for key in ["description", "deprecated"] {
                        if let Some(annotation) = raw.get(key) {
                            value.insert(key.into(), annotation.clone());
                        }
                    }
                }
                value.into()
            }
            Part::Merged(merged) => {
                placed.push(Placed {
                    to: to.clone(),
                    from: merged.source.clone(),
                    target: None,
                });
                let mut value = merged.keywords.clone();
                if let Some(properties) = &merged.properties {
                    let at = to.child("properties");
                    let properties = properties
                        .iter()
                        .map(|(name, part)| {
                            (name.clone(), self.write(part, &at.child(name), placed))
                        })
                        .collect::<Map<_, _>>();
                    value.insert("properties".into(), properties.into());
                }
                if let Some(items) = &merged.items {
                    value.insert(
                        "items".into(),
                        self.write(items, &to.child("items"), placed),
                    );
                }
                value.into()
            }
            Part::All(parts) => {
                placed.push(Placed {
                    to: to.clone(),
                    from: to.clone(),
                    target: None,
                });
                let at = to.child("allOf");
                let parts = parts
                    .iter()
                    .enumerate()
                    .map(|(index, part)| self.write(part, &at.child(&index.to_string()), placed))
                    .collect::<Vec<_>>();
                Map::from_iter([("allOf".to_owned(), Value::from(parts))]).into()
            }
        }
    }
}

/// Merges the keywords of one schema that hold no schema themselves.
struct Keywords {
    old: bool,
    out: Map<String, Value>,
    /// The JSON types that every schema so far accepts.
    types: Option<Vec<String>>,
    required: Vec<Value>,
}

impl Keywords {
    fn new(old: bool) -> Self {
        Self {
            old,
            out: Map::new(),
            types: None,
            required: Vec::new(),
        }
    }

    /// `None` when `raw` and the keywords so far have no exact combination.
    fn add(&mut self, raw: &Map<String, Value>, own: bool) -> Option<()> {
        if self.old && self.other_limits(raw) {
            return None;
        }
        for (key, value) in raw {
            match key.as_str() {
                "properties" | "items" | "allOf" | "$ref" | "nullable" => {}
                "type" => self.types(raw, value)?,
                "required" => {
                    for name in value.as_array()? {
                        if !self.required.contains(name) {
                            self.required.push(name.clone());
                        }
                    }
                }
                // Anything is allowed, as it is without the keyword.
                "additionalProperties" => {
                    if value != &Value::Bool(true) && !value.as_object().is_some_and(Map::is_empty)
                    {
                        return None;
                    }
                }
                "enum" => {
                    let values = value.as_array()?;
                    let kept = match self.out.get("enum").and_then(Value::as_array) {
                        Some(known) => {
                            if known.iter().chain(values).any(Value::is_number) && known != values {
                                return None;
                            }
                            known
                                .iter()
                                .filter(|value| values.contains(value))
                                .cloned()
                                .collect()
                        }
                        None => values.clone(),
                    };
                    if kept.is_empty() {
                        return None;
                    }
                    self.out.insert(key.clone(), kept.into());
                }
                "minLength" | "minItems" | "minProperties" => self.bound(key, value, u64::max)?,
                "maxLength" | "maxItems" | "maxProperties" => self.bound(key, value, u64::min)?,
                "uniqueItems" => {
                    let unique = value.as_bool()? || self.out.get(key) == Some(&true.into());
                    self.out.insert(key.clone(), unique.into());
                }
                "dependentRequired" => {
                    let known = self
                        .out
                        .entry(key.clone())
                        .or_insert_with(|| Map::new().into())
                        .as_object_mut()?;
                    for (name, needs) in value.as_object()? {
                        if known.get(name).is_some_and(|known| known != needs) {
                            return None;
                        }
                        known.insert(name.clone(), needs.clone());
                    }
                }
                "const" | "minimum" | "maximum" | "exclusiveMinimum" | "exclusiveMaximum"
                | "multipleOf" | "pattern" | "contentEncoding" | "contentMediaType" => {
                    if self.out.get(key).is_some_and(|known| known != value) {
                        return None;
                    }
                    self.out.insert(key.clone(), value.clone());
                }
                "format" | "description" | "default" | "deprecated" | "readOnly" | "writeOnly" => {
                    self.out.insert(key.clone(), value.clone());
                }
                _ if own => {
                    self.out.insert(key.clone(), value.clone());
                }
                _ => {}
            }
        }
        Some(())
    }

    /// Whether `raw` limits numbers in another way than the schemas so far.
    /// In OpenAPI 3.0 an exclusive bound is a flag on the bound beside it.
    fn other_limits(&self, raw: &Map<String, Value>) -> bool {
        [
            ["minimum", "exclusiveMinimum"],
            ["maximum", "exclusiveMaximum"],
        ]
        .iter()
        .any(|pair| {
            let known = pair.map(|key| self.out.get(key));
            let new = pair.map(|key| raw.get(key));
            known != new && known != [None, None] && new != [None, None]
        })
    }

    fn bound(&mut self, key: &str, value: &Value, tighter: fn(u64, u64) -> u64) -> Option<()> {
        let value = value.as_u64()?;
        let value = match self.out.get(key) {
            Some(known) => tighter(known.as_u64()?, value),
            None => value,
        };
        self.out.insert(key.to_owned(), value.into());
        Some(())
    }

    fn types(&mut self, raw: &Map<String, Value>, value: &Value) -> Option<()> {
        let mut types = match value {
            Value::String(name) => vec![name.clone()],
            Value::Array(names) => names
                .iter()
                .map(|name| name.as_str().map(str::to_owned))
                .collect::<Option<_>>()?,
            _ => return None,
        };
        if self.old && raw.get("nullable") == Some(&Value::Bool(true)) {
            types.push("null".into());
        }
        let has = |types: &[String], name: &str| types.iter().any(|known| known == name);
        self.types = Some(match self.types.take() {
            None => types,
            Some(known) => {
                let mut both = Vec::new();
                for name in known.iter().chain(&types) {
                    let accepted = |types: &[String]| {
                        has(types, name) || name == "integer" && has(types, "number")
                    };
                    if accepted(&known) && accepted(&types) && !both.contains(name) {
                        both.push(name.clone());
                    }
                }
                both
            }
        });
        self.types
            .as_ref()
            .is_some_and(|types| !types.is_empty())
            .then_some(())
    }

    fn finish(mut self, properties: &[(String, Vec<SchemaId>)]) -> Option<Map<String, Value>> {
        let object = !properties.is_empty()
            || !self.required.is_empty()
            || ["dependentRequired", "minProperties", "maxProperties"]
                .iter()
                .any(|key| self.out.contains_key(*key));
        let mut types = self.types.take()?;
        if object && !types.iter().any(|name| name == "object") {
            return None;
        }
        // A required name that nothing declares has no member to make required.
        if !self.required.iter().all(|name| {
            properties
                .iter()
                .any(|(known, _)| Some(known.as_str()) == name.as_str())
        }) {
            return None;
        }
        if self.old && types.len() > 1 {
            types.retain(|name| name != "null");
            self.out.insert("nullable".into(), true.into());
        }
        if self.old && types.len() != 1 {
            return None;
        }
        // An example of one part is not an example of the whole.
        if let [only] = types.as_slice() {
            self.out.insert("type".into(), only.clone().into());
        } else {
            self.out.insert("type".into(), types.into());
        }
        if !self.required.is_empty() {
            self.out.insert("required".into(), self.required.into());
        }
        Some(self.out)
    }
}

/// Keywords that say nothing about which values a schema accepts.
fn annotation(key: &str) -> bool {
    key.starts_with("x-")
        || matches!(
            key,
            "$comment"
                | "title"
                | "description"
                | "default"
                | "deprecated"
                | "readOnly"
                | "writeOnly"
                | "example"
                | "examples"
                | "xml"
                | "externalDocs"
                | "discriminator"
        )
}

fn only_annotations(value: &Value) -> bool {
    value
        .as_object()
        .is_some_and(|raw| raw.keys().all(|key| annotation(key)))
}

/// Keywords with a rule for combining them.
fn merges(key: &str) -> bool {
    matches!(
        key,
        "$ref"
            | "allOf"
            | "type"
            | "nullable"
            | "properties"
            | "required"
            | "additionalProperties"
            | "dependentRequired"
            | "minProperties"
            | "maxProperties"
            | "items"
            | "minItems"
            | "maxItems"
            | "uniqueItems"
            | "enum"
            | "const"
            | "minimum"
            | "maximum"
            | "exclusiveMinimum"
            | "exclusiveMaximum"
            | "multipleOf"
            | "minLength"
            | "maxLength"
            | "pattern"
            | "format"
            | "contentEncoding"
            | "contentMediaType"
    )
}

fn refers(value: &Value) -> bool {
    match value {
        Value::Object(map) => map.contains_key("$ref") || map.values().any(refers),
        Value::Array(items) => items.iter().any(refers),
        _ => false,
    }
}

fn inside(pointer: &str, parent: &str) -> bool {
    pointer
        .strip_prefix(parent)
        .is_some_and(|tail| tail.starts_with('/'))
}

/// Whether `source` is `parent` or something inside it.
fn within(source: &SourceId, parent: &SourceId) -> bool {
    source.document == parent.document
        && (source.pointer == parent.pointer || inside(&source.pointer, &parent.pointer))
}

fn reference_to(target: &SourceId, from: &SourceId) -> String {
    let fragment = resource_uri::encode_fragment(&target.pointer);
    if target.document == from.document {
        format!("#{fragment}")
    } else {
        format!("{}#{fragment}", target.document)
    }
}
