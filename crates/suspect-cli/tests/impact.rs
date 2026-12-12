//! Traffic-backed compatibility across independently loaded revisions.

use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::Value;
use suspect_journal::{Body, CASSETTE_FORMAT, CASSETTE_VERSION, CassetteEntry, CassetteHeader};

const API: &str = r#"
openapi: 3.1.0
info: {title: Orders, version: '1.0.0'}
paths:
  /orders:
    post:
      operationId: createOrder
      parameters:
        - {in: query, name: count, required: true, schema: {type: integer, minimum: 1}}
      requestBody:
        required: true
        content:
          application/json:
            schema: {$ref: './order.json'}
      responses:
        '201':
          description: Created
          content:
            application/json:
              schema: {type: object, required: [state]}
"#;

fn order(id: u64, url: &str, body: &str) -> CassetteEntry {
    let headers = vec![("content-type".to_owned(), "application/json".to_owned())];
    CassetteEntry {
        id,
        method: "POST".into(),
        url: url.into(),
        status: 201,
        request_headers: headers.clone(),
        request_body: Body::from_bytes(body.as_bytes()),
        response_headers: headers,
        response_body: Body::from_bytes(br#"{"state":"paid"}"#),
        duration_ms: 1.0,
    }
}

fn revision(root: &Path, name: &str, spec: &str, required: &[&str]) {
    let dir = root.join(name);
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("api.yaml"), spec).unwrap();
    let schema = serde_json::json!({
        "type": "object",
        "required": required,
        "properties": {"amount": {"type": "integer"}, "currency": {"type": "string"}}
    });
    fs::write(dir.join("order.json"), schema.to_string()).unwrap();
}

fn run(spec: &str, required: &[&str], entries: &[CassetteEntry], exit: i32) -> Value {
    let root = tempfile::tempdir().unwrap();
    revision(root.path(), "old", API, &["amount"]);
    revision(root.path(), "new", spec, required);
    let mut file = fs::File::create(root.path().join("traffic.scj")).unwrap();
    let header = CassetteHeader {
        format: CASSETTE_FORMAT.into(),
        version: CASSETTE_VERSION,
        recorded_at_ms: 0,
        source: "test".into(),
    };
    suspect_journal::write_cassette(&mut file, &header, entries).unwrap();
    drop(file);
    let output = Command::new(env!("CARGO_BIN_EXE_suspect"))
        .current_dir(root.path())
        .args([
            "diff",
            "impact",
            "old/api.yaml",
            "new/api.yaml",
            "traffic.scj",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(exit), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn detects_request_only_regressions_behind_unchanged_references() {
    let entries = [
        order(1, "https://service/orders?count=2", r#"{"amount":10}"#),
        order(2, "/orders?count=1", r#"{"amount":10,"currency":"USD"}"#),
        order(3, "/orders?count=2", "{}"),
    ];
    let report = run(API, &["amount", "currency"], &entries, 1);
    assert_eq!(report["broken"], 1, "{report}");
    assert_eq!(report["request_breaks"], 1);
    assert_eq!(report["response_mismatches"], 0);
    assert_eq!(report["unaffected"], 1);
    assert_eq!(report["already_failing"], 1);
    let broken = &report["exchanges"][0];
    assert_eq!(broken["request"]["old"]["outcome"], "passed");
    assert_eq!(broken["request"]["new"]["outcome"], "failed");
    assert_eq!(broken["response"]["new"]["outcome"], "passed");
    assert!(broken["reason"].as_str().unwrap().contains("currency"));
}

#[test]
fn preexisting_response_drift_does_not_hide_new_parameter_failures() {
    let mut entry = order(1, "/orders?count=1", r#"{"amount":10}"#);
    entry.status = 404;
    let report = run(
        &API.replace("minimum: 1", "minimum: 2"),
        &["amount"],
        &[entry],
        1,
    );
    assert_eq!(report["request_breaks"], 1, "{report}");
    assert_eq!(report["response_mismatches"], 0);
    assert_eq!(report["already_failing"], 0);
    assert_eq!(
        report["exchanges"][0]["response"]["old"]["outcome"],
        "failed"
    );
}

#[test]
fn counts_two_regressions_in_one_exchange_only_once() {
    let entry = order(1, "/orders?count=2", r#"{"amount":10}"#);
    let report = run(
        &API.replace("required: [state]", "required: [state, id]"),
        &["currency"],
        &[entry],
        1,
    );
    assert_eq!(report["broken"], 1, "{report}");
    assert_eq!(report["response_mismatches"], 1);
    assert_eq!(report["request_breaks"], 1);
}

#[test]
fn incomplete_evidence_is_not_an_unaffected_exchange_or_a_proven_break() {
    let entry = order(1, "/orders?count=2", r#"{"amount":10}"#);
    let report = run(
        &API.replace("./order.json", "./missing.json"),
        &["amount"],
        &[entry],
        1,
    );
    assert_eq!(report["unknown"], 1, "{report}");
    assert_eq!(report["broken"], 0);
    assert_eq!(
        report["exchanges"][0]["request"]["new"]["outcome"],
        "unknown"
    );
    let redacted = order(
        1,
        "/orders?count=2",
        r#"{"amount":10,"password":"private"}"#,
    );
    let report = run(API, &["amount"], &[redacted], 1);
    assert_eq!(report["unknown"], 1);
    assert!(!report.to_string().contains("private"));
    assert_eq!(run(API, &["amount"], &[], 1)["evaluated"], 0);
}

#[test]
fn routes_prefer_literals_and_extract_embedded_parameters() {
    let operation = |path: &str| suspect_ir::IrOperation {
        path: path.into(),
        ..Default::default()
    };
    let operations = [
        operation("/orders/{id}"),
        operation("/orders/recent"),
        operation("/orders/{id}.json"),
    ];
    let matched = |path| {
        suspect_ir::resolve_request(&operations, "get", path)
            .unwrap()
            .unwrap()
    };
    assert_eq!(matched("/orders/recent/").path, "/orders/recent");
    assert_eq!(matched("/orders/2.json").path, "/orders/{id}.json");
    assert_eq!(
        suspect_runtime::request::segment_for("/orders/{id}.json", "/orders/2.json", "id")
            .as_deref(),
        Some("2")
    );
    let ambiguous = [operation("/orders/{id}"), operation("/orders/{name}")];
    assert!(suspect_ir::resolve_request(&ambiguous, "GET", "/orders/1").is_err());
}
