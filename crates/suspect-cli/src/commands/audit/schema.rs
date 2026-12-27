//! The response schemas of a description, indexed by where they are written.
//!
//! Evidence belongs to a place in the source, not to a resolved copy: a field
//! of a component is one field however many operations return it. Every schema
//! is therefore addressed by document and JSON pointer, and compiled into a
//! [`Shape`] once.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::rc::Rc;

use serde_json::Value;
use suspect_low::Pointer;
use suspect_ref::{ParsedRef, Workspace, WorkspaceBuilder, parse_ref};
use suspect_source::Uri;

/// How many `$ref` hops one location may take.
const MAX_REF_HOPS: usize = 32;

/// An interned `(document, pointer)` source location.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LocId(u32);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Loc {
    doc: usize,
    pointer: String,
}

/// A JSON type, with integers told apart from other numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Type {
    /// `null`
    Null,
    /// `true` or `false`
    Boolean,
    /// A number without a fractional part.
    Integer,
    /// Any other number.
    Number,
    /// A string.
    String,
    /// An array.
    Array,
    /// An object.
    Object,
}

impl Type {
    /// The type of `value`.
    #[must_use]
    pub fn of(value: &Value) -> Self {
        match value {
            Value::Null => Self::Null,
            Value::Bool(_) => Self::Boolean,
            Value::Number(n) if n.is_i64() || n.is_u64() => Self::Integer,
            Value::Number(n) => match n.as_f64() {
                Some(f) if f.fract() == 0.0 => Self::Integer,
                _ => Self::Number,
            },
            Value::String(_) => Self::String,
            Value::Array(_) => Self::Array,
            Value::Object(_) => Self::Object,
        }
    }

    /// The JSON Schema name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::Boolean => "boolean",
            Self::Integer => "integer",
            Self::Number => "number",
            Self::String => "string",
            Self::Array => "array",
            Self::Object => "object",
        }
    }

    fn parse(name: &str) -> Option<Self> {
        [
            Self::Null,
            Self::Boolean,
            Self::Integer,
            Self::Number,
            Self::String,
            Self::Array,
            Self::Object,
        ]
        .into_iter()
        .find(|ty| ty.name() == name)
    }

    /// Whether a schema of type `self` admits a value of type `value`.
    fn admits(self, value: Self) -> bool {
        self == value || (self == Self::Number && value == Self::Integer)
    }
}

/// What a facet says about properties it does not list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Additional {
    /// Nothing, or `additionalProperties: true`.
    Open,
    /// `additionalProperties: false`.
    Closed,
    /// They have this schema.
    Schema(LocId),
}

/// The keywords of one schema object.
#[derive(Debug)]
pub struct Facet {
    /// Where the schema object is written.
    pub at: LocId,
    /// Declared types; `None` when any type is allowed.
    pub types: Option<Vec<Type>>,
    /// Declared `enum` or `const` values.
    pub allowed: Option<Vec<Value>>,
    /// Value rules (`pattern`, `minimum`, …) as a schema of their own.
    pub rules: Option<Value>,
    /// Declared properties.
    pub properties: Vec<(String, LocId)>,
    /// Names every object must carry in a response.
    pub required: BTreeSet<String>,
    /// What the facet says about other properties.
    pub additional: Additional,
    /// Whether `patternProperties` describe names not listed here.
    pub has_name_patterns: bool,
    /// Schema of array items.
    pub items: Option<LocId>,
    /// Whether the schema has a description.
    pub described: bool,
}

/// A `oneOf` or `anyOf`.
#[derive(Debug)]
pub struct Union {
    /// The branch schemas.
    pub branches: Vec<LocId>,
    /// The discriminating property, and the branch each value selects.
    pub discriminator: Option<(String, HashMap<String, LocId>)>,
}

/// Everything that applies at one schema location: its own keywords and
/// those `$ref` and `allOf` add.
#[derive(Debug, Default)]
pub struct Shape {
    /// The schema objects that all apply.
    pub facets: Vec<Rc<Facet>>,
    /// Alternatives, of which one applies.
    pub unions: Vec<Rc<Union>>,
}

/// One response body schema of one operation.
#[derive(Debug, Clone)]
pub struct Body {
    /// Media type as declared.
    pub media_type: String,
    /// Its schema.
    pub schema: LocId,
}

struct Document {
    uri: Uri,
    json: Value,
}

/// The documents of a description and the schemas compiled so far.
pub struct Schemas {
    workspace: Workspace,
    /// The entry document's path as given.
    entry: String,
    documents: Vec<Document>,
    locs: Vec<Loc>,
    ids: HashMap<Loc, LocId>,
    shapes: HashMap<LocId, Rc<Shape>>,
    /// References that could not be followed.
    pub unresolved: BTreeSet<String>,
}

impl Schemas {
    /// Opens the description at `path`.
    ///
    /// # Errors
    /// The document cannot be read or parsed.
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        let workspace = WorkspaceBuilder::new().build()?;
        let uri = Uri::from_path(path)?;
        workspace.open(uri.as_str())?;
        let mut schemas = Self {
            workspace,
            entry: path.display().to_string(),
            documents: Vec::new(),
            locs: Vec::new(),
            ids: HashMap::new(),
            shapes: HashMap::new(),
            unresolved: BTreeSet::new(),
        };
        schemas
            .document(&uri)
            .ok_or_else(|| anyhow::anyhow!("cannot read {}", path.display()))?;
        Ok(schemas)
    }

    /// The `openapi` version of the entry document.
    #[must_use]
    pub fn openapi(&self) -> &str {
        self.documents[0]
            .json
            .get("openapi")
            .and_then(Value::as_str)
            .unwrap_or_default()
    }

    fn document(&mut self, uri: &Uri) -> Option<usize> {
        if let Some(index) = self.documents.iter().position(|doc| doc.uri == *uri) {
            return Some(index);
        }
        if self.workspace.get(uri).is_none() {
            self.workspace.open(uri.as_str()).ok()?;
        }
        let root = self.workspace.get(uri)?.doc().root();
        let text = suspect_overlay::Value::from_node(root).to_json();
        let json = serde_json::from_str(&text).ok()?;
        self.documents.push(Document {
            uri: uri.clone(),
            json,
        });
        Some(self.documents.len() - 1)
    }

    fn intern(&mut self, doc: usize, pointer: String) -> LocId {
        let loc = Loc { doc, pointer };
        if let Some(id) = self.ids.get(&loc) {
            return *id;
        }
        let id = LocId(u32::try_from(self.locs.len()).expect("fewer than 2^32 locations"));
        self.locs.push(loc.clone());
        self.ids.insert(loc, id);
        id
    }

    fn child(&mut self, at: LocId, tokens: &[&str]) -> LocId {
        let loc = self.loc(at);
        let (doc, mut pointer) = (loc.doc, loc.pointer.clone());
        for token in tokens {
            pointer.push('/');
            pointer.push_str(&token.replace('~', "~0").replace('/', "~1"));
        }
        self.intern(doc, pointer)
    }

    fn loc(&self, at: LocId) -> &Loc {
        &self.locs[at.0 as usize]
    }

    /// The JSON value written at `at`.
    #[must_use]
    pub fn value(&self, at: LocId) -> Option<&Value> {
        let loc = self.loc(at);
        self.documents[loc.doc].json.pointer(&loc.pointer)
    }

    /// The JSON pointer of `at` inside its document.
    #[must_use]
    pub fn pointer(&self, at: LocId) -> &str {
        &self.loc(at).pointer
    }

    /// The file path or URI of the document `at` is in.
    #[must_use]
    pub fn file(&self, at: LocId) -> String {
        if self.in_entry(at) {
            return self.entry.clone();
        }
        let uri = &self.documents[self.loc(at).doc].uri;
        uri.as_path().map_or_else(
            || uri.as_str().to_owned(),
            |path| path.display().to_string(),
        )
    }

    /// Whether `at` is in the entry document.
    #[must_use]
    pub fn in_entry(&self, at: LocId) -> bool {
        self.loc(at).doc == 0
    }

    /// 1-based line and column of `at`, or of `at/child` when that exists.
    #[must_use]
    pub fn position(&self, at: LocId, child: &str) -> (u32, u32) {
        let loc = self.loc(at);
        let locate = |pointer: &str| {
            let pointer = Pointer::parse(pointer).ok()?;
            let root = self
                .workspace
                .get(&self.documents[loc.doc].uri)?
                .doc()
                .root();
            let (line, col) = root.pointer(&pointer)?.line_col();
            Some((line + 1, col + 1))
        };
        locate(&format!("{}{child}", loc.pointer))
            .or_else(|| locate(&loc.pointer))
            .unwrap_or((1, 1))
    }

    /// Follows the `$ref` at `at`, if there is one.
    fn follow(&mut self, at: LocId) -> Option<LocId> {
        let raw = self.value(at)?.get("$ref")?.as_str()?.to_owned();
        let doc = self.loc(at).doc;
        let target = match parse_ref(&self.documents[doc].uri, &raw) {
            Ok(ParsedRef::Local(pointer)) => Some((doc, pointer)),
            Ok(ParsedRef::External { uri, pointer }) => {
                self.document(&uri).map(|doc| (doc, pointer))
            }
            _ => None,
        };
        let target = target.map(|(doc, pointer)| self.intern(doc, pointer.to_string()));
        match target {
            Some(target) if self.value(target).is_some() => Some(target),
            _ => {
                self.unresolved.insert(raw);
                None
            }
        }
    }

    /// `at` with any chain of references followed.
    fn deref(&mut self, mut at: LocId) -> LocId {
        for _ in 0..MAX_REF_HOPS {
            match self.follow(at) {
                Some(next) => at = next,
                None => break,
            }
        }
        at
    }

    /// The response bodies declared under `key` (`200`, `4XX`, `default`) of
    /// an operation.
    pub fn bodies(&mut self, method: &str, path: &str, key: &str) -> Vec<Body> {
        let paths = self.intern(0, "/paths".to_owned());
        let item = self.child(paths, &[path]);
        let item = self.deref(item);
        let responses = self.child(item, &[&method.to_ascii_lowercase(), "responses"]);
        let Some(key) = self.value(responses).and_then(|value| {
            let keys = value.as_object()?.keys();
            keys.into_iter()
                .find(|name| name.eq_ignore_ascii_case(key))
                .cloned()
        }) else {
            return Vec::new();
        };
        let response = self.child(responses, &[&key]);
        let response = self.deref(response);
        let content = self.child(response, &["content"]);
        let media_types: Vec<String> = self
            .value(content)
            .and_then(Value::as_object)
            .map(|content| content.keys().cloned().collect())
            .unwrap_or_default();
        media_types
            .into_iter()
            .filter_map(|media_type| {
                let schema = self.child(content, &[&media_type, "schema"]);
                self.value(schema)?;
                Some(Body { media_type, schema })
            })
            .collect()
    }

    /// Everything that applies at `at`.
    pub fn shape(&mut self, at: LocId) -> Rc<Shape> {
        if let Some(shape) = self.shapes.get(&at) {
            return Rc::clone(shape);
        }
        let mut shape = Shape::default();
        let mut visited = BTreeSet::new();
        self.collect(at, &mut shape, &mut visited);
        let shape = Rc::new(shape);
        self.shapes.insert(at, Rc::clone(&shape));
        shape
    }

    fn collect(&mut self, at: LocId, shape: &mut Shape, visited: &mut BTreeSet<LocId>) {
        if !visited.insert(at) {
            return;
        }
        let Some(schema) = self.value(at).and_then(Value::as_object).cloned() else {
            return;
        };
        if let Some(target) = self.follow(at) {
            self.collect(target, shape, visited);
        }
        let facet = self.facet(at, &schema);
        shape.facets.push(Rc::new(facet));
        if let Some(parts) = schema.get("allOf").and_then(Value::as_array) {
            for index in 0..parts.len() {
                let part = self.child(at, &["allOf", &index.to_string()]);
                self.collect(part, shape, visited);
            }
        }
        for keyword in ["oneOf", "anyOf"] {
            if let Some(parts) = schema.get(keyword).and_then(Value::as_array) {
                let branches: Vec<LocId> = (0..parts.len())
                    .map(|index| self.child(at, &[keyword, &index.to_string()]))
                    .collect();
                let discriminator = self.discriminator(at, &schema, &branches);
                shape.unions.push(Rc::new(Union {
                    branches,
                    discriminator,
                }));
            }
        }
    }

    fn discriminator(
        &mut self,
        at: LocId,
        schema: &serde_json::Map<String, Value>,
        branches: &[LocId],
    ) -> Option<(String, HashMap<String, LocId>)> {
        let discriminator = schema.get("discriminator")?;
        let property = discriminator.get("propertyName")?.as_str()?.to_owned();
        let mut values = HashMap::new();
        // Without a mapping entry, a branch goes by its component name.
        let targets: Vec<(LocId, Option<LocId>)> = branches
            .iter()
            .map(|branch| (*branch, self.follow(*branch)))
            .collect();
        for (branch, target) in &targets {
            if let Some(target) = target
                && let Some(name) = self.pointer(*target).strip_prefix("/components/schemas/")
            {
                values.insert(name.replace("~1", "/").replace("~0", "~"), *branch);
            }
        }
        let mapping = discriminator.get("mapping").and_then(Value::as_object);
        for (value, reference) in mapping.into_iter().flatten() {
            let Some(reference) = reference.as_str() else {
                continue;
            };
            if let Some(branch) = values.get(reference).copied() {
                values.insert(value.clone(), branch);
                continue;
            }
            let doc = self.loc(at).doc;
            let Ok(parsed) = parse_ref(&self.documents[doc].uri, reference) else {
                continue;
            };
            let target = match parsed {
                ParsedRef::Local(pointer) => Some(self.intern(doc, pointer.to_string())),
                ParsedRef::External { uri, pointer } => self
                    .document(&uri)
                    .map(|doc| self.intern(doc, pointer.to_string())),
                _ => None,
            };
            if let Some((branch, _)) = targets
                .iter()
                .find(|(_, resolved)| resolved.is_some() && *resolved == target)
            {
                values.insert(value.clone(), *branch);
            }
        }
        Some((property, values))
    }

    fn facet(&mut self, at: LocId, schema: &serde_json::Map<String, Value>) -> Facet {
        let mut types = match schema.get("type") {
            Some(Value::String(name)) => Type::parse(name).map(|ty| vec![ty]),
            Some(Value::Array(names)) => Some(
                names
                    .iter()
                    .filter_map(|name| Type::parse(name.as_str()?))
                    .collect(),
            ),
            _ => None,
        };
        if schema.get("nullable") == Some(&Value::Bool(true))
            && let Some(types) = &mut types
        {
            types.push(Type::Null);
        }
        let nullable = types
            .as_ref()
            .is_some_and(|types| types.contains(&Type::Null));
        let allowed = match (schema.get("enum"), schema.get("const")) {
            (Some(Value::Array(values)), _) => {
                let mut values = values.clone();
                if nullable && !values.contains(&Value::Null) {
                    values.push(Value::Null);
                }
                Some(values)
            }
            (_, Some(value)) => Some(vec![value.clone()]),
            _ => None,
        };
        const RULES: [&str; 8] = [
            "pattern",
            "minLength",
            "maxLength",
            "minimum",
            "maximum",
            "exclusiveMinimum",
            "exclusiveMaximum",
            "multipleOf",
        ];
        let rules: serde_json::Map<String, Value> = schema
            .iter()
            .filter(|(name, _)| RULES.contains(&name.as_str()))
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect();

        let properties: Vec<(String, LocId)> = schema
            .get("properties")
            .and_then(Value::as_object)
            .map(|properties| {
                properties
                    .keys()
                    .map(|name| (name.clone(), self.child(at, &["properties", name])))
                    .collect()
            })
            .unwrap_or_default();
        let write_only = |name: &str| {
            schema
                .get("properties")
                .and_then(|properties| properties.get(name)?.get("writeOnly"))
                == Some(&Value::Bool(true))
        };
        let required = schema
            .get("required")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|name| !write_only(name))
            .map(str::to_owned)
            .collect();
        let additional = match schema.get("additionalProperties") {
            Some(Value::Bool(false)) => Additional::Closed,
            Some(Value::Object(_)) => Additional::Schema(self.child(at, &["additionalProperties"])),
            _ => Additional::Open,
        };
        let items = schema
            .get("items")
            .filter(|items| items.is_object())
            .map(|_| self.child(at, &["items"]));
        Facet {
            at,
            types,
            allowed,
            rules: (!rules.is_empty()).then_some(Value::Object(rules)),
            properties,
            required,
            additional,
            has_name_patterns: schema.contains_key("patternProperties"),
            items,
            described: schema
                .get("description")
                .and_then(Value::as_str)
                .is_some_and(|text| !text.trim().is_empty()),
        }
    }

    /// Whether the schema at `at` admits a value of type `ty`.
    pub fn admits(&mut self, at: LocId, ty: Type) -> bool {
        self.admits_within(at, ty, 0)
    }

    fn admits_within(&mut self, at: LocId, ty: Type, depth: usize) -> bool {
        if depth > MAX_REF_HOPS {
            return true;
        }
        let shape = self.shape(at);
        shape.facets.iter().all(|facet| {
            facet
                .types
                .as_ref()
                .is_none_or(|types| types.iter().any(|declared| declared.admits(ty)))
        }) && shape.unions.iter().all(|union| {
            union
                .branches
                .iter()
                .any(|branch| self.admits_within(*branch, ty, depth + 1))
        })
    }

    /// The types the schema at `at` names, for messages.
    pub fn declared_types(&mut self, at: LocId) -> BTreeSet<Type> {
        let shape = self.shape(at);
        let mut types: BTreeSet<Type> = shape
            .facets
            .iter()
            .filter_map(|facet| facet.types.as_ref())
            .flatten()
            .copied()
            .collect();
        if types.is_empty() {
            for union in &shape.unions {
                for branch in &union.branches {
                    let branch = self.shape(*branch);
                    types.extend(
                        branch
                            .facets
                            .iter()
                            .filter_map(|facet| facet.types.as_ref())
                            .flatten(),
                    );
                }
            }
        }
        types
    }

    /// Whether the schema at `at` carries a description, directly or through
    /// a reference.
    pub fn described(&mut self, at: LocId) -> bool {
        self.shape(at).facets.iter().any(|facet| facet.described)
    }

    /// A short name for the value at `at`: `Stream.key`, `Metadata.Media[]`,
    /// or `GET /library: MediaContainer` for schemas written inline.
    #[must_use]
    pub fn name(&self, at: LocId) -> String {
        let pointer = self.pointer(at);
        let tokens: Vec<String> = pointer
            .split('/')
            .skip(1)
            .map(|token| token.replace("~1", "/").replace("~0", "~"))
            .collect();
        let tokens: Vec<&str> = tokens.iter().map(String::as_str).collect();
        let (mut name, rest) = match tokens.as_slice() {
            ["components", "schemas", name, rest @ ..] => ((*name).to_owned(), rest),
            [
                "components",
                "responses",
                name,
                "content",
                _,
                "schema",
                rest @ ..,
            ] => (format!("response {name}:"), rest),
            [
                "paths",
                path,
                method,
                "responses",
                status,
                "content",
                _,
                "schema",
                rest @ ..,
            ] => {
                let method = method.to_ascii_uppercase();
                let status = if *status == "200" {
                    String::new()
                } else {
                    format!(" {status}")
                };
                (format!("{method} {path}{status}:"), rest)
            }
            _ => return format!("#{pointer}"),
        };
        let mut rest = rest.iter();
        while let Some(token) = rest.next() {
            match *token {
                "properties" => {
                    if let Some(property) = rest.next() {
                        name.push(if name.ends_with(':') { ' ' } else { '.' });
                        name.push_str(property);
                    }
                }
                "items" => name.push_str("[]"),
                "additionalProperties" => name.push_str("{}"),
                "allOf" => {
                    rest.next();
                }
                "oneOf" | "anyOf" => {
                    if let Some(index) = rest.next() {
                        name.push('|');
                        name.push_str(index);
                    }
                }
                other => {
                    name.push('/');
                    name.push_str(other);
                }
            }
        }
        name
    }

    /// Every field reachable from the schemas at `roots`, as the facet that
    /// declares it, its name and its schema.
    pub fn fields(&mut self, roots: &[LocId]) -> BTreeMap<(LocId, String), LocId> {
        let mut fields = BTreeMap::new();
        let mut seen: BTreeSet<LocId> = roots.iter().copied().collect();
        let mut pending: Vec<LocId> = roots.to_vec();
        while let Some(at) = pending.pop() {
            let shape = self.shape(at);
            let mut next = Vec::new();
            for facet in &shape.facets {
                for (name, schema) in &facet.properties {
                    fields.insert((facet.at, name.clone()), *schema);
                    next.push(*schema);
                }
                next.extend(facet.items);
                if let Additional::Schema(schema) = facet.additional {
                    next.push(schema);
                }
            }
            next.extend(shape.unions.iter().flat_map(|union| &union.branches));
            pending.extend(next.into_iter().filter(|at| seen.insert(*at)));
        }
        fields
    }
}
