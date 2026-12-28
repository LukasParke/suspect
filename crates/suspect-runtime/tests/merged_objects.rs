//! A merged `allOf` accepts what the declared one accepts, and the merged
//! contract is the one that its own documents describe.

use std::sync::Arc;

use serde_json::{Map, Value, json};
use suspect_ir::contract::{Contract, SourceId};
use suspect_low::Pointer;
use suspect_ref::{DocumentProvider, ProvidedDocument, WorkspaceBuilder};
use suspect_runtime::{Schemas, dialect::Dialect};
use suspect_source::Uri;

const ENTRY: &str = "https://example.test/spec/api.json";
const OTHER: &str = "https://example.test/spec/other.json";

fn load(documents: &[(&str, &Value)]) -> Contract {
    let provider = Arc::new(
        DocumentProvider::new(documents.iter().map(|(uri, value)| {
            let uri = Uri::parse(uri).unwrap();
            ProvidedDocument::new(uri.clone(), uri, serde_json::to_vec(value).unwrap()).unwrap()
        }))
        .unwrap(),
    );
    let workspace = Arc::new(
        WorkspaceBuilder::new()
            .allowed_documents(provider.logical_uris())
            .document_provider(provider)
            .build()
            .unwrap(),
    );
    Contract::from_workspace(&workspace, &Uri::parse(documents[0].0).unwrap()).unwrap()
}

fn document(version: &str, schemas: Value) -> Value {
    json!({"openapi": version, "info": {"title": "Merge", "version": "1"}, "paths": {},
        "components": {"schemas": schemas}})
}

fn at(uri: &str, pointer: &str) -> SourceId {
    SourceId::new(Uri::parse(uri).unwrap(), Pointer::parse(pointer).unwrap())
}

struct Case {
    declared: Contract,
    merged: Contract,
    version: String,
}

impl Case {
    fn new(version: &str, schemas: Value) -> Self {
        let declared = load(&[(ENTRY, &document(version, schemas))]);
        let merged = declared.with_merged_objects();
        assert_recompiles(&merged);
        let case = Self {
            declared,
            merged,
            version: version.into(),
        };
        case.assert_same_values();
        case
    }

    fn schema(&self, name: &str) -> &Value {
        self.merged
            .source(&at(ENTRY, &format!("/components/schemas/{name}")))
            .unwrap()
    }

    fn assert_kept(&self, name: &str) {
        let id = at(ENTRY, &format!("/components/schemas/{name}"));
        assert_eq!(self.merged.source(&id), self.declared.source(&id), "{name}");
    }

    /// Both contracts judge every candidate value alike.
    fn assert_same_values(&self) {
        let schemas = |contract: &Contract| {
            let map = contract
                .source(&at(ENTRY, "/components/schemas"))
                .and_then(Value::as_object)
                .unwrap()
                .clone();
            Schemas::from_any_map(&map).with_dialect(Dialect::of_openapi(&self.version))
        };
        let (declared, merged) = (schemas(&self.declared), schemas(&self.merged));
        let names = self
            .declared
            .source(&at(ENTRY, "/components/schemas"))
            .and_then(Value::as_object)
            .unwrap()
            .keys();
        for name in names {
            let schema = json!({"$ref": format!("#/components/schemas/{name}")});
            for value in candidates() {
                assert_eq!(
                    declared.validate(&schema, &value).is_empty(),
                    merged.validate(&schema, &value).is_empty(),
                    "{name} disagrees about {value}\n{:#}",
                    self.schema(name)
                );
            }
        }
    }
}

/// Values of every type, and objects with each combination of members.
fn candidates() -> Vec<Value> {
    let scalars = [
        json!(null),
        json!(true),
        json!(1),
        json!(1.5),
        json!(7),
        json!("a"),
        json!("long text"),
        json!([]),
        json!([1]),
        json!(["a", "a"]),
        json!({}),
        json!({"id": 1}),
        json!({"id": "a", "name": "a"}),
    ];
    let mut values = scalars.to_vec();
    for id in [None, Some(0), Some(2), Some(4), Some(5), Some(11)] {
        for name in [None, Some(0), Some(2), Some(5), Some(6), Some(9)] {
            for child in [
                None,
                Some(0),
                Some(5),
                Some(8),
                Some(10),
                Some(11),
                Some(12),
            ] {
                let mut object = Map::new();
                for (key, value) in [("id", id), ("name", name), ("child", child)] {
                    if let Some(value) = value {
                        object.insert(key.into(), scalars[value].clone());
                    }
                }
                values.push(object.into());
            }
        }
    }
    values
}

/// The tables of a merged contract are those of its documents read afresh.
fn assert_recompiles(merged: &Contract) {
    let documents = merged
        .documents()
        .map(|(uri, value)| (uri.as_str(), value))
        .collect::<Vec<_>>();
    let fresh = load(&documents);
    // A schema that only an `allOf` named is still there, but not read again.
    let mut left = merged
        .schemas()
        .map(|schema| schema.id().clone())
        .collect::<Vec<_>>();
    left.retain(|id| fresh.schema(id).is_none());
    assert!(
        left.iter().all(|id| id.document().as_str() != ENTRY),
        "{left:?}"
    );
    for other in fresh.schemas() {
        let schema = merged.schema(other.id()).expect("a described schema");
        assert_eq!(schema.raw(), other.raw());
        assert_eq!(schema.children(), other.children(), "{:?}", schema.id());
        assert_eq!(schema.references(), other.references(), "{:?}", schema.id());
        assert_eq!(schema.dialect(), other.dialect(), "{:?}", schema.id());
        assert_eq!(
            merged.resource_scope(schema.id()),
            fresh.resource_scope(schema.id()),
            "{:?}",
            schema.id()
        );
        assert!(
            merged.source_span(schema.id()).is_some(),
            "{:?}",
            schema.id()
        );
    }
    let codes = |contract: &Contract| {
        let mut codes = contract
            .diagnostics()
            .iter()
            .map(|diagnostic| (diagnostic.source.clone(), diagnostic.code))
            .collect::<Vec<_>>();
        codes.sort();
        codes
    };
    assert_eq!(codes(merged), codes(&fresh));
}

fn base() -> Value {
    json!({"type": "object", "description": "A base.", "title": "Base",
        "required": ["id"], "properties": {"id": {"type": "integer"}}})
}

#[test]
fn an_extended_schema_is_one_object() {
    let case = Case::new(
        "3.1.1",
        json!({
            "Base": base(),
            "Item": {"description": "An item.", "allOf": [
                {"$ref": "#/components/schemas/Base"},
                {"type": "object", "required": ["name"], "properties": {
                    "name": {"type": "string", "description": "What it is called."},
                    "child": {"$ref": "#/components/schemas/Item"}}}]},
            "Named": {"type": "object", "properties": {
                "child": {"allOf": [{"$ref": "#/components/schemas/Item"}], "description": "Mine."}}},
        }),
    );
    assert_eq!(
        case.schema("Item"),
        &json!({"type": "object", "description": "An item.", "required": ["id", "name"],
            "properties": {
                "id": {"type": "integer"},
                "name": {"type": "string", "description": "What it is called."},
                "child": {"$ref": "#/components/schemas/Item"}}})
    );
    assert_eq!(
        case.schema("Named")["properties"]["child"],
        json!({"$ref": "#/components/schemas/Item", "description": "Mine."})
    );
    let item = at(ENTRY, "/components/schemas/Item");
    assert!(case.merged.is_merged(&item));
    assert_eq!(case.merged.origin(&item), item);
    for (moved, origin) in [
        ("Item/properties/id", "Base/properties/id"),
        ("Item/properties/name", "Item/allOf/1/properties/name"),
        (
            "Item/properties/name/description",
            "Item/allOf/1/properties/name/description",
        ),
        ("Base/properties/id", "Base/properties/id"),
    ] {
        assert_eq!(
            case.merged
                .origin(&at(ENTRY, &format!("/components/schemas/{moved}"))),
            at(ENTRY, &format!("/components/schemas/{origin}"))
        );
    }
}

#[test]
fn members_that_declare_a_type_stay_shared() {
    let case = Case::new(
        "3.1.1",
        json!({
            "Base": {"type": "object", "properties": {
                "child": {"type": "object", "properties": {"id": {"type": "integer"}}},
                "name": {"type": "string", "enum": ["a", "long text"]}}},
            "Item": {"allOf": [{"$ref": "#/components/schemas/Base"},
                {"properties": {"id": {"type": "integer"}}}]},
        }),
    );
    assert_eq!(
        case.schema("Item")["properties"],
        json!({
            "child": {"$ref": "#/components/schemas/Base/properties/child"},
            "name": {"$ref": "#/components/schemas/Base/properties/name"},
            "id": {"type": "integer"}})
    );
}

#[test]
fn members_declared_twice_accept_what_both_accept() {
    let case = Case::new(
        "3.1.1",
        json!({
            "Base": {"type": "object", "properties": {
                "id": {"type": ["number", "string"], "maximum": 5},
                "name": {"type": "string", "maxLength": 5},
                "child": {"$ref": "#/components/schemas/Child"}}},
            "Child": {"type": "object", "properties": {"id": {"type": "integer"}}},
            "Special": {"allOf": [{"$ref": "#/components/schemas/Child"}, {"required": ["id"]}]},
            "Item": {"allOf": [{"$ref": "#/components/schemas/Base"}, {"type": "object",
                "properties": {
                    "id": {"type": ["integer", "null"]},
                    "name": {"type": "string", "minLength": 2},
                    "child": {"$ref": "#/components/schemas/Special"}}}]},
            "Unlike": {"allOf": [{"$ref": "#/components/schemas/Base"}, {"type": "object",
                "properties": {"name": {"type": "integer"}, "child": {"oneOf": [{"type": "object"}]}}}]},
        }),
    );
    assert_eq!(
        case.schema("Item")["properties"],
        json!({
            "id": {"type": "integer", "maximum": 5},
            "name": {"type": "string", "minLength": 2, "maxLength": 5},
            "child": {"$ref": "#/components/schemas/Special"}})
    );
    // These stay an intersection, and only these.
    assert_eq!(
        case.schema("Unlike")["properties"]["child"],
        json!({"allOf": [{"$ref": "#/components/schemas/Child"}, {"oneOf": [{"type": "object"}]}]})
    );
}

#[test]
fn a_schema_that_would_mean_something_else_stays() {
    let case = Case::new(
        "3.1.1",
        json!({
            "Base": base(),
            "Closed": {"type": "object", "additionalProperties": false,
                "properties": {"id": {"type": "integer"}}},
            "OfClosed": {"allOf": [{"$ref": "#/components/schemas/Closed"},
                {"properties": {"name": {"type": "string"}}}]},
            "Either": {"allOf": [{"$ref": "#/components/schemas/Base"},
                {"oneOf": [{"required": ["name"]}, {"required": ["child"]}]}]},
            "Untyped": {"allOf": [{"properties": {"id": {"type": "integer"}}},
                {"required": ["id"]}]},
            "Never": {"allOf": [{"type": "string"}, {"type": "object"}]},
            "Loose": {"allOf": [{"$ref": "#/components/schemas/Base"}, {"required": ["name"]}]},
            "Patterns": {"allOf": [{"type": "string", "pattern": "a"}, {"pattern": "t"}]},
            "Pointed": {"allOf": [{"$ref": "#/components/schemas/Base"},
                {"properties": {"name": {"type": "string"}}}]},
            "Pointer": {"$ref": "#/components/schemas/Pointed/allOf/1"},
        }),
    );
    for name in [
        "OfClosed", "Either", "Untyped", "Never", "Loose", "Patterns", "Pointed",
    ] {
        case.assert_kept(name);
    }
}

#[test]
fn recursive_schemas_end() {
    let case = Case::new(
        "3.1.1",
        json!({
            "Tree": {"allOf": [{"$ref": "#/components/schemas/Leaf"},
                {"type": "object", "properties": {"child": {"$ref": "#/components/schemas/Tree"}}}]},
            "Leaf": {"type": "object", "properties": {"id": {"type": "integer"},
                "child": {"$ref": "#/components/schemas/Leaf"}}},
            "A": {"type": "object", "properties": {"child": {"$ref": "#/components/schemas/A"}}},
            "B": {"type": "object", "properties": {"child": {"$ref": "#/components/schemas/B"},
                "id": {"type": "integer"}}},
            "Both": {"allOf": [{"$ref": "#/components/schemas/A"}, {"$ref": "#/components/schemas/B"}]},
        }),
    );
    assert_eq!(
        case.schema("Tree")["properties"]["child"],
        json!({"$ref": "#/components/schemas/Tree"})
    );
    assert_eq!(case.schema("Both")["type"], "object");

    // A schema that contains itself has no values to compare.
    let schemas = json!({"Loop": {"allOf": [{"$ref": "#/components/schemas/Loop"}, base()]}});
    let declared = load(&[(ENTRY, &document("3.1.1", schemas))]);
    let id = at(ENTRY, "/components/schemas/Loop");
    assert_eq!(
        declared.with_merged_objects().source(&id),
        declared.source(&id)
    );
}

#[test]
fn openapi_30_keeps_what_it_can_only_say_with_all_of() {
    let case = Case::new(
        "3.0.3",
        json!({
            "Base": base(),
            "Item": {"allOf": [{"$ref": "#/components/schemas/Base"}, {"type": "object",
                "properties": {
                    "name": {"type": "string", "nullable": true},
                    "child": {"description": "Mine.", "nullable": true,
                        "allOf": [{"$ref": "#/components/schemas/Base"}]}}}]},
            "Described": {"type": "object", "properties": {"child": {"description": "Mine.",
                "allOf": [{"$ref": "#/components/schemas/Base"}]}}},
            "Limited": {"type": "object", "properties": {"id": {"allOf": [
                {"type": "integer", "minimum": 1, "exclusiveMinimum": true},
                {"type": "integer", "minimum": 1}]}}},
        }),
    );
    let item = &case.schema("Item")["properties"];
    assert_eq!(item["name"], json!({"type": "string", "nullable": true}));
    assert!(item["child"].get("allOf").is_some());
    case.assert_kept("Described");
    case.assert_kept("Limited");
}

#[test]
fn schemas_from_other_documents_keep_their_references() {
    let entry = document(
        "3.1.1",
        json!({"Item": {"allOf": [{"$ref": "other.json#/components/schemas/Base"},
            {"properties": {"name": {"type": "string"}}}]}}),
    );
    let other = document(
        "3.1.1",
        json!({"Base": {"type": "object", "properties": {
                "id": {"type": "integer"},
                "child": {"$ref": "#/components/schemas/Child"},
                "children": {"type": "array", "items": {"$ref": "#/components/schemas/Child"}}}},
            "Child": {"type": "object", "properties": {"id": {"type": "integer"}}}}),
    );
    let merged = load(&[(ENTRY, &entry), (OTHER, &other)]).with_merged_objects();
    assert_recompiles(&merged);
    let child = format!("{OTHER}#/components/schemas/Child");
    assert_eq!(
        merged
            .source(&at(ENTRY, "/components/schemas/Item/properties"))
            .unwrap(),
        &json!({
            "id": {"type": "integer"},
            "child": {"$ref": child},
            "children": {"type": "array", "items": {"$ref": child}},
            "name": {"type": "string"}})
    );
    assert_eq!(
        merged.origin(&at(
            ENTRY,
            "/components/schemas/Item/properties/children/items"
        )),
        at(OTHER, "/components/schemas/Base/properties/children/items")
    );
}

#[test]
fn merging_again_changes_nothing() {
    let schemas = json!({
        "Base": base(),
        "Item": {"allOf": [{"$ref": "#/components/schemas/Base"},
            {"type": "object", "properties": {"id": {"oneOf": [{"type": "integer"}]}}}]},
    });
    let once = load(&[(ENTRY, &document("3.1.1", schemas))]).with_merged_objects();
    let twice = once.with_merged_objects();
    assert!(once.documents().eq(twice.documents()));
}

/// `SUSPECT_MERGE_SPEC=<file> cargo test -p suspect-runtime --test merged_objects -- --ignored`
#[test]
#[ignore = "reads a description from this machine"]
fn a_real_description_merges_consistently() {
    let path = std::env::var("SUSPECT_MERGE_SPEC").unwrap();
    let path = std::path::Path::new(&path).canonicalize().unwrap();
    let workspace = Arc::new(WorkspaceBuilder::new().build().unwrap());
    let declared = Contract::from_workspace(&workspace, &Uri::from_path(&path).unwrap()).unwrap();
    let start = std::time::Instant::now();
    let merged = declared.with_merged_objects();
    let count = |contract: &Contract| {
        contract
            .schemas()
            .filter(|schema| schema.raw().get("allOf").is_some())
            .count()
    };
    println!(
        "{} of {} allOf left, {} schemas, {:?}",
        count(&merged),
        count(&declared),
        merged.schemas().count(),
        start.elapsed()
    );
    for schema in merged.schemas() {
        if schema.raw().get("allOf").is_some() {
            println!("{}", schema.id().pointer());
        }
    }
    let documents = merged
        .documents()
        .map(|(_, value)| (ENTRY, value))
        .collect::<Vec<_>>();
    if let [one] = documents.as_slice() {
        assert_eq!(load(&[*one]).schemas().count(), merged.schemas().count());
    }
}
