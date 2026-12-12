//! Tests for change-impact awareness.

use super::*;
use crate::meaning::Model;
use suspect_low::LowDoc;
use suspect_source::Source;

fn doc(text: &str) -> LowDoc {
    LowDoc::parse(
        "mem://impact.yaml".into(),
        Source::from_vec(text.as_bytes().to_vec()),
    )
}

const SPEC: &str = r#"
openapi: 3.1.0
info: {title: Impact, version: '1'}
paths:
  /pets:
    get:
      operationId: listPets
      responses:
        '200':
          description: ok
          content:
            application/json:
              schema: {$ref: '#/components/schemas/Pet'}
  /owners:
    get:
      operationId: listOwners
      responses:
        '200':
          description: ok
          content:
            application/json:
              schema: {$ref: '#/components/schemas/Owner'}
components:
  schemas:
    Pet:
      type: object
      properties:
        name: {type: string}
    Owner:
      type: object
      properties:
        pet: {$ref: '#/components/schemas/Pet'}
"#;

fn report(low: &LowDoc, index: &Index, text: &str, evidence: Option<&Evidence>) -> ImpactReport {
    let source = std::str::from_utf8(low.inner().bytes()).unwrap();
    let meaning = Model::new(low).at(source.find(text).unwrap() + 1).unwrap();
    impact_of(index, low.uri().as_str(), &meaning, evidence)
}

#[test]
fn operations_reached_by_transitive_references_are_ordered_by_distance() {
    let low = doc(SPEC);
    let mut index = Index::default();
    index.index_document(low.uri().as_str(), &low);
    let result = report(&low, &index, "name: {type", None);
    assert!(result.origin.contains("/components/schemas/Pet"));
    assert_eq!(result.operations, 2);
    assert_eq!(result.impacts[0].subject, "GET /pets");
    assert_eq!(result.impacts[0].distance, 1);
    assert_eq!(result.impacts[1].subject, "GET /owners");
    assert_eq!(result.impacts[1].distance, 2);
    assert!(result.summary().contains("consumers not scanned"));
    assert!(!result.traffic_scanned);
    assert_eq!(report(&low, &index, "title", None).operations, 0);
    assert_eq!(report(&low, &index, "listPets", None).operations, 1);
}

#[test]
fn external_references_and_unsaved_operation_edits_are_indexed_together() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let source = SPEC.replace("#/components/schemas/Pet", "./pet.yaml");
    let schema = "type: object\nproperties:\n  name: {type: string}\n";
    std::fs::write(root.join("openapi.yaml"), &source).unwrap();
    std::fs::write(root.join("pet.yaml"), schema).unwrap();
    let workspace = suspect_ref::WorkspaceBuilder::new()
        .root(root)
        .build()
        .unwrap();
    workspace.load_all("openapi.yaml").unwrap();
    let uri = Uri::from_path(&root.join("openapi.yaml")).unwrap();
    let mut state = crate::state::State::default();
    state.open_doc(uri.clone(), source.replace("/pets:", "/animals:"));
    let index = Index::build_live(&workspace, &state.docs);
    let schema_uri = Uri::from_path(&root.join("pet.yaml")).unwrap();
    let low = workspace.get(&schema_uri).unwrap().doc();
    let result = report(low, &index, "name:", None);
    assert_eq!(result.operations, 2);
    assert_eq!(result.impacts[0].subject, "GET /animals");
    assert_eq!(result.impacts[0].source, uri.as_str());
    assert_eq!(result.impacts[1].subject, "GET /owners");
}

#[test]
fn local_evidence_is_operation_scoped_and_never_returns_recorded_payloads() {
    use suspect_journal::{Body, CassetteEntry, CassetteHeader, write_cassette};

    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let entry = root.join("api.yaml");
    let uri = Uri::from_path(&entry).unwrap();
    std::fs::write(entry, SPEC).unwrap();
    std::fs::write(root.join("suspect.project.json"), r#"{
        "release":{"targets":[{"backend":"typescript","package":"pets"}]},
        "entry":"api.yaml", "codegen":[
          {"profile":"typescript-http","package_name":"pets","package_version":"2.0.0"},
          {"profile":"go-http","package_name":"other","package_version":"2.0.0","operation_id":["deletePet"]}
        ]
    }"#).unwrap();
    std::fs::write(
        root.join(".release-state.json"),
        r#"{"typescript":"1.7.0"}"#,
    )
    .unwrap();
    std::fs::write(
        root.join("package.json"),
        r#"{"dependencies":{"pets":"^1.0.0"}}"#,
    )
    .unwrap();
    std::fs::write(root.join("app.ts"), "import { createClient } from 'pets'; const client = createClient({}); client.listPets({});").unwrap();
    std::fs::write(
        root.join("flows.yaml"),
        r#"
arazzo: 1.1.0
info: {title: Impact, version: '1'}
sourceDescriptions:
  - {name: api, type: openapi, url: api.yaml}
  - {name: other, type: openapi, url: another.yaml}
workflows:
  - workflowId: check
    steps:
      - {stepId: pets, operationId: '$sourceDescriptions.api.listPets'}
      - {stepId: other, operationId: '$sourceDescriptions.other.listPets'}
      - {stepId: owners, operationPath: '{$sourceDescriptions.api.url}#/paths/~1owners/get'}
"#,
    )
    .unwrap();
    let low = LowDoc::parse(uri.clone(), Source::from_vec(SPEC.as_bytes().to_vec()));
    let mut index = Index::default();
    index.index_document(uri.as_str(), &low);
    let recording = root.join("traffic.scj");
    let header = CassetteHeader {
        format: suspect_journal::CASSETTE_FORMAT.to_owned(),
        version: suspect_journal::CASSETTE_VERSION,
        recorded_at_ms: 0,
        source: "test".into(),
    };
    let entries: Vec<_> = (1..=3)
        .map(|id| CassetteEntry {
            id,
            method: "GET".into(),
            url: "https://test.invalid/pets?page=private-query".into(),
            request_headers: Vec::new(),
            response_headers: Vec::new(),
            status: 200,
            duration_ms: 1.0,
            response_body: Body::from_bytes(b"private-payload"),
            request_body: Body::from_bytes(b""),
        })
        .collect();
    write_cassette(
        &mut std::fs::File::create(&recording).unwrap(),
        &header,
        &entries,
    )
    .unwrap();
    let unselected = Evidence::scan(root, None, &index, &uri);
    let without_traffic = report(&low, &index, "name:", Some(&unselected));
    assert!(!without_traffic.traffic_scanned);
    assert_eq!(without_traffic.traffic, 0);
    let evidence = Evidence::scan(root, Some(&recording), &index, &uri);
    let result = report(&low, &index, "name:", Some(&evidence));
    let rendered = serde_json::to_string(&result).unwrap();
    assert!(
        result.consumers_scanned && result.traffic_scanned,
        "{rendered}"
    );
    assert_eq!(result.workflows, 2, "{rendered}");
    assert_eq!(result.artifacts, 1, "{rendered}");
    assert_eq!(result.call_sites, 1, "{rendered}");
    assert_eq!(result.dependencies, 1, "{rendered}");
    assert_eq!(result.traffic, 3, "{rendered}");
    assert!(rendered.contains("pets@2.0.0") && rendered.contains("pets@^1.0.0"));
    assert!(rendered.contains("last recorded publish 1.7.0"));
    assert!(rendered.contains("check.owners") && !rendered.contains("check.other"));
    assert!(!rendered.contains("private-"));
    let hover =
        crate::hover_meaning(&low, SPEC.find("name:").unwrap(), &index, Some(&evidence)).unwrap();
    assert!(hover.contains("3 recorded exchange(s)") && hover.contains("TypeScript call"));
    let out_of_scope = tempfile::tempdir().unwrap();
    let outside = out_of_scope.path().join("traffic.scj");
    std::fs::copy(recording, &outside).unwrap();
    let refused = Evidence::scan(root, Some(&outside), &index, &uri);
    assert!(refused.traffic.is_none() && !refused.warnings.is_empty());
}
