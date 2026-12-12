use std::fs::{self, File};
use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;
use suspect_journal::{
    Body, CASSETTE_FORMAT, CASSETTE_VERSION, CassetteEntry, CassetteHeader, write_cassette,
};

const SPEC: &str = r#"
openapi: 3.1.0
info: {title: Orders, version: '1'}
paths:
  /orders:
    post:
      operationId: createOrder
      security: [{client: []}]
      parameters:
        - {in: query, name: mode, schema: {type: string, enum: [live, preview]}}
      requestBody:
        required: true
        content:
          application/json:
            schema: {$ref: './order.yaml'}
      responses:
        '201': {description: created}
        '4XX': {description: rejected}
        default: {description: fallback}
  /orders/{id}:
    get:
      operationId: showOrder
      parameters:
        - {in: path, name: id, required: true, schema: {type: integer}}
      responses:
        '200': {description: ok}
components:
  securitySchemes:
    client: {type: apiKey, in: header, name: X-Api-Key}
"#;

fn spec(root: &Path, maximum: u32) {
    fs::create_dir_all(root).unwrap();
    fs::write(root.join("api.yaml"), SPEC).unwrap();
    fs::write(root.join("order.yaml"), format!(
        "type: object\nrequired: [amount]\nproperties:\n  amount: {{type: integer, minimum: 1, maximum: {maximum}}}\n"
    )).unwrap();
}

fn order(status: u16, amount: u32, authenticated: bool) -> CassetteEntry {
    let mut headers = vec![("Content-Type".into(), "application/json".into())];
    if authenticated {
        headers.push(("X-Api-Key".into(), "do-not-emit".into()));
    }
    CassetteEntry {
        id: 0,
        method: "POST".into(),
        url: "http://example.test/orders?mode=live".into(),
        status,
        request_headers: headers,
        request_body: Body::from_bytes(format!(r#"{{"amount":{amount}}}"#).as_bytes()),
        response_headers: vec![],
        response_body: Body::from_bytes(b""),
        duration_ms: 1.0,
    }
}

fn record(root: &Path, entries: &[CassetteEntry]) {
    let mut entries = entries.to_vec();
    for (index, entry) in entries.iter_mut().enumerate() {
        entry.id = index as u64 + 1;
    }
    write_cassette(
        &mut File::create(root.join("traffic.scj")).unwrap(),
        &CassetteHeader {
            format: CASSETTE_FORMAT.into(),
            version: CASSETTE_VERSION,
            recorded_at_ms: 0,
            source: "orders".to_owned(),
        },
        &entries,
    )
    .unwrap();
}

fn run(root: &Path, args: &[&str], code: i32) -> Output {
    let output = Command::new(env!("CARGO_BIN_EXE_suspect"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(code), "{args:?}: {output:?}");
    output
}

fn report(root: &Path, extra: &[&str], code: i32) -> Value {
    let mut args = vec![
        "test",
        "gaps",
        "api.yaml",
        "--cassette",
        "traffic.scj",
        "--format",
        "json",
    ];
    args.extend(extra);
    let output = run(root, &args, code);
    assert!(!String::from_utf8_lossy(&output.stdout).contains("do-not-emit"));
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn measures_contract_evidence_and_prioritizes_external_schema_changes() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    spec(root, 10);
    spec(&root.join("old"), 20);
    record(
        root,
        &[
            order(201, 1, true),
            order(403, 3, false),
            order(201, 30, true),
        ],
    );
    let result = report(root, &["--old", "old/api.yaml", "--check-changed"], 1);
    assert_eq!(result["operations"]["covered"], 1);
    assert_eq!(result["operations"]["total"], 2);
    assert_eq!(result["response_variants"]["covered"], 2);
    assert_eq!(result["response_variants"]["total"], 4);
    assert_eq!(result["authentication"]["covered"], 2);
    assert_eq!(result["authentication"]["total"], 2);
    assert_eq!(result["nonconforming_requests"], 1);
    assert_eq!(result["request_constraints"]["covered"], 5);
    assert_eq!(result["request_constraints"]["total"], 8);
    assert_eq!(result["changed_behavior"]["covered"], 10);
    assert_eq!(result["changed_behavior"]["total"], 13);
    assert_eq!(result["gaps"][0]["changed"], true);
    assert!(
        result["gaps"]
            .as_array()
            .unwrap()
            .iter()
            .any(|gap| gap["scenario"] == "Accept application/json body field amount at maximum")
    );
    let clean = report(root, &["--old", "api.yaml", "--check-changed"], 0);
    assert_eq!(clean["changed_behavior"]["total"], 0);
    assert_eq!(clean["changed_behavior"]["percent"], Value::Null);
    report(root, &["--check"], 1);
    run(root, &["test", "gaps", "api.yaml", "--check-changed"], 2);
}

#[test]
fn emits_only_targeted_steps_without_importing_recorded_inputs_or_overwriting() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    spec(root, 10);
    record(root, &[order(201, 1, true)]);
    let result = report(root, &["-o", "tests/gaps.arazzo.json"], 0);
    let file = root.join("tests/gaps.arazzo.json");
    let content = fs::read_to_string(&file).unwrap();
    assert!(!content.contains("do-not-emit"));
    let suite: Value = serde_json::from_str(&content).unwrap();
    let workflows = suite["workflows"].as_array().unwrap();
    assert_eq!(result["generated_workflows"], workflows.len());
    assert!(
        workflows
            .iter()
            .any(|workflow| workflow["steps"][0]["parameters"][0]["value"] == "preview"),
        "{content}"
    );
    assert!(
        workflows
            .iter()
            .any(|workflow| workflow["steps"][0]["requestBody"]["payload"]["amount"] == 10),
        "{content}"
    );
    assert!(
        workflows
            .iter()
            .any(|workflow| workflow["steps"][0]["operationId"] == "showOrder")
    );
    run(root, &["validate", "tests/gaps.arazzo.json"], 0);
    run(
        root,
        &["test", "gaps", "api.yaml", "-o", "tests/gaps.arazzo.json"],
        2,
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), content);
}

#[test]
fn ambiguous_credentials_are_not_proof_and_uncovered_rejections_get_a_test() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    spec(root, 10);
    let alternatives = SPEC
        .replace(
            "security: [{client: []}]",
            "security: [{basic: []}, {token: []}]",
        )
        .replace(
            "    client: {type: apiKey, in: header, name: X-Api-Key}",
            "    basic: {type: http, scheme: basic}\n    token: {type: http, scheme: bearer}",
        )
        .replace("'4XX':", "'422':");
    fs::write(root.join("api.yaml"), alternatives).unwrap();
    let mut exchange = order(201, 1, false);
    exchange
        .request_headers
        .push(("Authorization".into(), "Bearer do-not-emit".into()));
    record(root, &[exchange]);
    let result = report(root, &["-o", "gaps.arazzo.json"], 0);
    assert_eq!(result["authentication"]["covered"], 0);
    let suite: Value =
        serde_json::from_slice(&fs::read(root.join("gaps.arazzo.json")).unwrap()).unwrap();
    assert!(
        suite["workflows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|workflow| {
                let step = &workflow["steps"][0];
                step["successCriteria"][0]["condition"] == "$statusCode == 422"
                    && step.get("requestBody").is_none()
            })
    );
}

#[test]
fn destructive_steps_use_an_id_created_in_the_same_workflow() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    fs::write(
        root.join("api.yaml"),
        include_str!("../../../examples/contract-testing/petstore.openapi.yaml"),
    )
    .unwrap();
    run(
        root,
        &["test", "gaps", "api.yaml", "-o", "gaps.arazzo.json"],
        0,
    );
    let suite: Value =
        serde_json::from_slice(&fs::read(root.join("gaps.arazzo.json")).unwrap()).unwrap();
    let steps = suite["workflows"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|workflow| workflow["steps"].as_array())
        .find(|steps| {
            steps
                .last()
                .is_some_and(|step| step["operationId"] == "deletePet")
        })
        .unwrap();
    assert_eq!(steps[0]["operationId"], "createPet");
    assert_eq!(steps[0]["outputs"]["id"], "$response.body#/id");
    assert_eq!(
        steps[1]["parameters"][0]["value"],
        "$steps.setup.outputs.id"
    );
}

#[test]
fn incomplete_inputs_and_unverified_replies_are_not_hits() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    spec(root, 10);
    record(root, &[]);
    let empty = report(root, &[], 0);
    assert_eq!(empty["operations"]["covered"], 0);
    assert_eq!(empty["changed_behavior"], Value::Null);
    let mut unmatched = order(201, 1, true);
    unmatched.url = "/other".into();
    let mut unknown = order(201, 2, true);
    unknown.request_body = Body::from_bytes(br#"{"amount":2,"password":"sensitive"}"#);
    record(root, &[unmatched, unknown]);
    let result = report(root, &["--check"], 1);
    assert_eq!(result["operations"]["covered"], 0);
    assert_eq!(result["unknown"], 1);
    assert_eq!(result["unmatched"], 1);
    fs::write(root.join("traffic.scj"), "broken").unwrap();
    run(
        root,
        &["test", "gaps", "api.yaml", "--cassette", "traffic.scj"],
        2,
    );
}
