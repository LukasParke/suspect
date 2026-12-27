//! Walks recorded response bodies alongside their schemas and counts what
//! each field did.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::rc::Rc;

use serde_json::Value;

use super::schema::{Additional, Facet, LocId, Schemas, Shape, Type};

/// How many distinct values one signal, or one enum, is tracked for. Past
/// that it is not a small closed set.
const MAX_DISTINCT: usize = 32;
/// How many distinct values are checked against the value rules of one schema.
const MAX_RULE_CHECKS: usize = 2_000;
/// How deep a body is walked.
const MAX_DEPTH: usize = 256;

/// Where something was seen: the operation and a path inside the body.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Example {
    /// `GET /library/sections`
    pub operation: String,
    /// `MediaContainer.Directory[0].key`
    pub at: String,
}

/// Counts of present and total objects.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Presence {
    /// Objects that carried the field.
    pub present: u64,
    /// Objects that could have.
    pub total: u64,
}

/// What traffic showed about one declared field.
#[derive(Debug, Clone, Default)]
pub struct Field {
    /// How often it was present.
    pub presence: Presence,
    /// Whether the spec requires it where it was looked for.
    pub required: bool,
    /// The first object it was missing from, when required.
    pub missing: Option<Example>,
    /// Presence by the value of something else about the object.
    signals: BTreeMap<Signal, Option<BTreeMap<String, Presence>>>,
}

/// Something that may explain why a field is present on some objects only.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Signal {
    /// The value of another field of the same object.
    Sibling(String),
    /// The field that holds the object.
    UsedAs,
    /// The operation that returned it.
    Operation,
    /// Whether the object carries another optional field.
    Carries(String),
}

/// How a signal's values sort the objects that should carry a field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Split {
    /// What the values belong to.
    pub signal: Signal,
    /// Values with which the field was always present.
    pub with: Vec<String>,
    /// Values with which it was never present.
    pub without: Vec<String>,
    /// Values with which it was present sometimes, and how often. Empty when
    /// the signal explains every object.
    pub mixed: Vec<(String, Presence)>,
}

impl Field {
    /// The signal that explains when the field is present: fully if one does,
    /// else the one that leaves the fewest objects open, if that is under half.
    ///
    /// Both sides need more than one object, so a single odd response is not
    /// mistaken for a rule.
    #[must_use]
    pub fn split(&self) -> Option<Split> {
        let splits: Vec<(u64, Split)> = self.splits().collect();
        // `min_by_key` keeps the first of equals, and signals are ordered
        // from the most telling to the least.
        let (open, split) = splits.into_iter().min_by_key(|(open, _)| *open)?;
        (open * 2 < self.presence.total).then_some(split)
    }

    fn splits(&self) -> impl Iterator<Item = (u64, Split)> + '_ {
        self.signals.iter().filter_map(|(signal, values)| {
            let values = values.as_ref()?;
            // Objects without the signal would be left unexplained.
            let covered: u64 = values.values().map(|presence| presence.total).sum();
            if covered != self.presence.total {
                return None;
            }
            let mut split = Split {
                signal: signal.clone(),
                with: Vec::new(),
                without: Vec::new(),
                mixed: Vec::new(),
            };
            let (mut with, mut without, mut open) = (0, 0, 0);
            for (value, presence) in values {
                if presence.present == presence.total {
                    split.with.push(value.clone());
                    with += presence.total;
                } else if presence.present == 0 {
                    split.without.push(value.clone());
                    without += presence.total;
                } else {
                    open += presence.total;
                    split.mixed.push((value.clone(), *presence));
                }
            }
            let explains = if split.mixed.is_empty() {
                with > 1 && without > 1
            } else {
                with > 1 || without > 1
            };
            explains.then_some((open, split))
        })
    }
}

/// What traffic showed about the values at one schema location.
#[derive(Debug, Clone, Default)]
pub struct Site {
    /// Values by type.
    pub types: BTreeMap<Type, u64>,
    /// The first value of each type the schema does not admit.
    pub wrong_types: BTreeMap<Type, Example>,
    /// Values of a wrong type, and all values, by operation.
    pub by_operation: BTreeMap<String, (u64, u64)>,
    /// Values the `enum` does not list; `None` once there are too many.
    pub unlisted: Option<BTreeMap<String, u64>>,
    /// The first unlisted value's location.
    pub unlisted_example: Option<Example>,
    /// Broken value rules, with how often and where first.
    pub broken_rules: BTreeMap<String, (u64, Example)>,
}

/// The structure of values the spec does not describe. Holds names and types,
/// never values.
#[derive(Debug, Clone, Default)]
pub struct Inferred {
    /// Values by type.
    pub types: BTreeMap<Type, u64>,
    /// Properties of the objects among them.
    pub properties: BTreeMap<String, Inferred>,
    /// Items of the arrays among them.
    pub items: Option<Box<Inferred>>,
}

impl Inferred {
    fn observe(&mut self, value: &Value, depth: usize) {
        *self.types.entry(Type::of(value)).or_default() += 1;
        if depth > MAX_DEPTH {
            return;
        }
        match value {
            Value::Object(entries) => {
                for (name, value) in entries {
                    self.properties
                        .entry(name.clone())
                        .or_default()
                        .observe(value, depth + 1);
                }
            }
            Value::Array(items) => {
                let inferred = self.items.get_or_insert_default();
                for item in items {
                    inferred.observe(item, depth + 1);
                }
            }
            _ => {}
        }
    }
}

/// A field the server sends and the spec does not describe.
#[derive(Debug, Clone)]
pub struct Extra {
    /// How often it was present.
    pub present: u64,
    /// Whether the schema rules out fields it does not list.
    pub forbidden: bool,
    /// What its values look like.
    pub inferred: Inferred,
    /// Where it was first seen.
    pub example: Example,
}

/// Everything the traffic showed.
#[derive(Debug, Default)]
pub struct Evidence {
    /// Declared fields, by the schema that declares them and name.
    pub fields: HashMap<(LocId, String), Field>,
    /// Values, by the schema they were held to.
    pub sites: HashMap<LocId, Site>,
    /// Undescribed fields, by the schema they belong to and name.
    pub extras: BTreeMap<(LocId, String), Extra>,
    /// Objects seen, by the schema that declares their properties.
    pub objects: HashMap<LocId, u64>,
    checked_rules: HashMap<LocId, HashMap<String, Vec<String>>>,
}

/// The object field names whose value usually names a kind of thing, even
/// when the spec types them as plain strings.
fn names_a_kind(name: &str) -> bool {
    name == "type" || name == "kind" || name.ends_with("Type") || name.ends_with("_type")
}

/// One step into a body.
enum Step<'v> {
    Key(&'v str),
    Index(usize),
}

/// Walks the bodies of one operation's responses.
pub struct Walker<'a> {
    schemas: &'a mut Schemas,
    evidence: &'a mut Evidence,
    rules: suspect_runtime::Schemas,
    operation: String,
}

impl<'a> Walker<'a> {
    /// A walker for responses of `operation` (`GET /pets`).
    pub fn new(
        schemas: &'a mut Schemas,
        evidence: &'a mut Evidence,
        dialect: suspect_runtime::Dialect,
        operation: String,
    ) -> Self {
        let rules = suspect_runtime::Schemas::from_any_map(std::iter::empty::<(
            &String,
            &serde_json::Value,
        )>())
        .with_dialect(dialect);
        Self {
            schemas,
            evidence,
            rules,
            operation,
        }
    }

    /// Records `body`, described by the schema at `schema`.
    pub fn body(&mut self, body: &Value, schema: LocId) {
        self.value(body, schema, &mut Vec::new());
    }

    fn example(&self, path: &[Step<'_>]) -> Example {
        let mut at = String::new();
        for step in path {
            match step {
                Step::Key(name) if at.is_empty() => at.push_str(name),
                Step::Key(name) => {
                    at.push('.');
                    at.push_str(name);
                }
                Step::Index(index) => {
                    let _ = write!(at, "[{index}]");
                }
            }
        }
        Example {
            operation: self.operation.clone(),
            at,
        }
    }

    fn value<'v>(&mut self, value: &'v Value, at: LocId, path: &mut Vec<Step<'v>>) {
        // The recorder replaced this value: its type says nothing.
        if value.as_str() == Some(suspect_journal::REDACTED) || path.len() > MAX_DEPTH {
            return;
        }
        let ty = Type::of(value);
        let admitted = self.schemas.admits(at, ty);
        let example = (!admitted).then(|| self.example(path));
        let site = self.evidence.sites.entry(at).or_default();
        *site.types.entry(ty).or_default() += 1;
        if !site.by_operation.contains_key(&self.operation) {
            site.by_operation.insert(self.operation.clone(), (0, 0));
        }
        if let Some((wrong, total)) = site.by_operation.get_mut(&self.operation) {
            *wrong += u64::from(!admitted);
            *total += 1;
        }
        if let Some(example) = example {
            site.wrong_types.entry(ty).or_insert(example);
            return;
        }
        let shape = self.schemas.shape(at);
        let (facets, certain) = self.applicable(value, &shape);
        self.scalar_rules(value, at, &facets, path);
        match value {
            Value::Object(entries) => {
                self.object(entries, at, &facets, certain, path);
            }
            Value::Array(items) => {
                for schema in facets.iter().filter_map(|facet| facet.items) {
                    for (index, item) in items.iter().enumerate() {
                        path.push(Step::Index(index));
                        self.value(item, schema, path);
                        path.pop();
                    }
                }
            }
            _ => {}
        }
    }

    /// The facets that apply to `value`: the shape's own, and those of the
    /// union branches it matches. The flag is `false` when a branch could not
    /// be told, so absences and unknown names prove nothing.
    fn applicable(&mut self, value: &Value, shape: &Rc<Shape>) -> (Vec<Rc<Facet>>, bool) {
        let mut facets = shape.facets.clone();
        let mut certain = true;
        let mut unions = shape.unions.clone();
        let mut chosen = HashSet::new();
        while let Some(union) = unions.pop() {
            let selected = union
                .discriminator
                .as_ref()
                .and_then(|(property, values)| values.get(value.get(property)?.as_str()?).copied());
            let Some(branch) = selected.or_else(|| self.choose(value, &union.branches)) else {
                certain = false;
                continue;
            };
            if chosen.insert(branch) {
                let branch = self.schemas.shape(branch);
                facets.extend(branch.facets.iter().cloned());
                unions.extend(branch.unions.iter().cloned());
            }
        }
        (facets, certain)
    }

    /// The branch `value` was most likely written for.
    fn choose(&mut self, value: &Value, branches: &[LocId]) -> Option<LocId> {
        let ty = Type::of(value);
        let admitted: Vec<LocId> = branches
            .iter()
            .copied()
            .filter(|branch| self.schemas.admits(*branch, ty))
            .collect();
        if let [only] = admitted.as_slice() {
            return Some(*only);
        }
        // Rank by unmet requirements first, then by names left unexplained.
        let mut ranked: Vec<((usize, usize), LocId)> = admitted
            .iter()
            .map(|branch| (self.misfit(value, *branch), *branch))
            .collect();
        ranked.sort_unstable();
        match ranked.as_slice() {
            [(best, branch), (next, _), ..] if best < next => Some(*branch),
            _ => None,
        }
    }

    fn misfit(&mut self, value: &Value, branch: LocId) -> (usize, usize) {
        let shape = self.schemas.shape(branch);
        let mut unmet = 0;
        let mut names: BTreeSet<&str> = BTreeSet::new();
        for facet in &shape.facets {
            if let Some(allowed) = &facet.allowed {
                unmet += usize::from(!allowed.contains(value));
            }
            for name in &facet.required {
                unmet += usize::from(value.get(name).is_none());
            }
            for (name, schema) in &facet.properties {
                names.insert(name);
                let Some(property) = value.get(name) else {
                    continue;
                };
                let shape = self.schemas.shape(*schema);
                let listed = shape.facets.iter().all(|facet| {
                    facet
                        .allowed
                        .as_ref()
                        .is_none_or(|allowed| allowed.contains(property))
                });
                unmet += usize::from(!listed || !self.schemas.admits(*schema, Type::of(property)));
            }
        }
        let unknown = value.as_object().map_or(0, |entries| {
            entries
                .keys()
                .filter(|name| !names.contains(name.as_str()))
                .count()
        });
        (unmet, unknown)
    }

    fn scalar_rules(&mut self, value: &Value, at: LocId, facets: &[Rc<Facet>], path: &[Step<'_>]) {
        let unlisted = facets.iter().any(|facet| {
            facet
                .allowed
                .as_ref()
                .is_some_and(|allowed| !allowed.contains(value))
        });
        if unlisted {
            let example = self.example(path);
            let site = self.evidence.sites.entry(at).or_default();
            // `None` before the first value too; the example tells them apart.
            if site.unlisted_example.is_none() {
                site.unlisted_example = Some(example);
                site.unlisted = Some(BTreeMap::new());
            }
            if let Some(values) = &mut site.unlisted {
                *values.entry(value.to_string()).or_default() += 1;
                if values.len() > MAX_DISTINCT {
                    site.unlisted = None;
                }
            }
        }
        for facet in facets {
            let Some(rules) = &facet.rules else { continue };
            if value.is_object() || value.is_array() || value.is_null() {
                continue;
            }
            let checked = self.evidence.checked_rules.entry(facet.at).or_default();
            let key = value.to_string();
            let broken = if let Some(broken) = checked.get(&key) {
                broken.clone()
            } else if checked.len() < MAX_RULE_CHECKS {
                let broken: Vec<String> = rules
                    .as_object()
                    .into_iter()
                    .flatten()
                    .filter(|(name, rule)| {
                        let single = serde_json::json!({ name.as_str(): rule });
                        !self.rules.validate(&single, value).is_empty()
                    })
                    .map(|(name, rule)| format!("{name} {rule}"))
                    .collect();
                checked.insert(key, broken.clone());
                broken
            } else {
                Vec::new()
            };
            for rule in broken {
                let example = self.example(path);
                let site = self.evidence.sites.entry(at).or_default();
                site.broken_rules.entry(rule).or_insert((0, example)).0 += 1;
            }
        }
    }

    fn object<'v>(
        &mut self,
        entries: &'v serde_json::Map<String, Value>,
        at: LocId,
        facets: &[Rc<Facet>],
        certain: bool,
        path: &mut Vec<Step<'v>>,
    ) {
        for facet in facets {
            if !facet.properties.is_empty() {
                *self.evidence.objects.entry(facet.at).or_default() += 1;
            }
        }
        // Each field is counted once per declaration, required if any facet
        // that applies says so.
        let required: BTreeSet<&str> = facets
            .iter()
            .flat_map(|facet| facet.required.iter().map(String::as_str))
            .collect();
        let declared: BTreeSet<&str> = facets
            .iter()
            .flat_map(|facet| facet.properties.iter().map(|(name, _)| name.as_str()))
            .collect();
        let signals = if required.is_empty() {
            Vec::new()
        } else {
            self.signals(entries, at, facets)
        };
        let mut count = |owner: LocId, name: &str| {
            let required = required.contains(name);
            let present = entries.contains_key(name);
            let missing = (required && !present).then(|| self.example(path));
            let field = self
                .evidence
                .fields
                .entry((owner, name.to_owned()))
                .or_default();
            field.presence.total += 1;
            field.presence.present += u64::from(present);
            if required {
                field.required = true;
                if field.missing.is_none() {
                    field.missing = missing;
                }
                for (signal, value) in &signals {
                    if *signal == Signal::Sibling(name.to_owned()) {
                        continue;
                    }
                    let slot = field
                        .signals
                        .entry(signal.clone())
                        .or_insert_with(|| Some(BTreeMap::new()));
                    if let Some(values) = slot {
                        let presence = values.entry(value.clone()).or_default();
                        presence.total += 1;
                        presence.present += u64::from(present);
                        if values.len() > MAX_DISTINCT {
                            *slot = None;
                        }
                    }
                }
            }
        };
        for facet in facets {
            for (name, _) in &facet.properties {
                count(facet.at, name);
            }
            for name in &facet.required {
                if !declared.contains(name.as_str()) {
                    count(facet.at, name);
                }
            }
        }

        for (name, value) in entries {
            path.push(Step::Key(name));
            let mut described = false;
            for facet in facets {
                if let Some((_, schema)) = facet.properties.iter().find(|(key, _)| key == name) {
                    described = true;
                    self.value(value, *schema, path);
                } else if let Additional::Schema(schema) = facet.additional {
                    described = true;
                    self.value(value, schema, path);
                } else if facet.has_name_patterns || facet.required.contains(name) {
                    described = true;
                }
            }
            if !described && certain {
                self.extra(name, value, facets, path);
            }
            path.pop();
        }
    }

    fn extra(&mut self, name: &str, value: &Value, facets: &[Rc<Facet>], path: &[Step<'_>]) {
        // The field belongs with the others. A schema without any describes
        // a free-form object, where names are data.
        let Some(owner) = facets.iter().find(|facet| !facet.properties.is_empty()) else {
            return;
        };
        let example = self.example(path);
        let forbidden = facets
            .iter()
            .any(|facet| facet.additional == Additional::Closed);
        let extra = self
            .evidence
            .extras
            .entry((owner.at, name.to_owned()))
            .or_insert_with(|| Extra {
                present: 0,
                forbidden,
                inferred: Inferred::default(),
                example,
            });
        extra.present += 1;
        extra.inferred.observe(value, 0);
    }

    fn signals(
        &mut self,
        entries: &serde_json::Map<String, Value>,
        at: LocId,
        facets: &[Rc<Facet>],
    ) -> Vec<(Signal, String)> {
        let mut signals = Vec::new();
        for facet in facets {
            for (name, schema) in &facet.properties {
                let Some(value) = entries.get(name) else {
                    continue;
                };
                if value.is_array() || value.is_object() || value.is_null() {
                    continue;
                }
                let closed = value.is_boolean()
                    || names_a_kind(name)
                    || self
                        .schemas
                        .shape(*schema)
                        .facets
                        .iter()
                        .any(|facet| facet.allowed.is_some());
                if closed {
                    let text = value
                        .as_str()
                        .map_or_else(|| value.to_string(), str::to_owned);
                    signals.push((Signal::Sibling(name.clone()), text));
                }
            }
        }
        signals.push((Signal::UsedAs, self.schemas.name(at)));
        signals.push((Signal::Operation, self.operation.clone()));
        for facet in facets {
            for (name, _) in &facet.properties {
                if !facet.required.contains(name) {
                    let carried = entries.contains_key(name);
                    signals.push((Signal::Carries(name.clone()), carried.to_string()));
                }
            }
        }
        signals
    }
}
