//! Mutation checks must exercise the same workflows, not merely count schema changes.

use std::fs;
use std::process::Command;

use serde_json::Value;
use suspect_journal::{
    Body, CASSETTE_FORMAT, CASSETTE_VERSION, CassetteEntry, CassetteHeader, read_cassette,
    write_cassette,
};

const SPEC: &str = r#"openapi: 3.1.0
info: {title: Reports, version: "1"}
paths:
  /summary:
    get:
      operationId: readSummary
      parameters:
        - {name: page, in: query, schema: {type: integer}}
      responses:
        '200':
          description: ok
          content:
            application/json:
              schema:
                type: object
                required: [ready]
                properties:
                  ready: {type: boolean}
                  notes: {type: string}
  /details/{name}:
    get:
      operationId: details
      parameters:
        - {name: name, in: path, required: true, schema: {type: string}}
      responses:
        '204': {description: done}
"#;

const SUITE: &str = r#"arazzo: 1.0.1
info: {title: Reports, version: "1"}
sourceDescriptions:
  - {name: api, url: api.yaml, type: openapi}
workflows:
  - workflowId: reports
    steps:
      - stepId: fetch
        operationId: readSummary
"#;

const BODY: &str = r#"{"ready": true, "notes": "sensitive-value"}"#;

fn fixture(steps: &str, body: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("api.yaml"), SPEC).unwrap();
    fs::write(
        dir.path().join("suite.arazzo.yaml"),
        format!("{SUITE}{steps}"),
    )
    .unwrap();
    let first = CassetteEntry {
        id: 1,
        method: "GET".to_owned(),
        url: "http://example.test/summary".to_owned(),
        request_headers: vec![],
        request_body: Body::from_bytes(b""),
        status: 200,
        response_headers: vec![("Content-Type".into(), "application/json".into())],
        response_body: Body::from_bytes(body.as_bytes()),
        duration_ms: 1.0,
    };
    let second = CassetteEntry {
        id: 2,
        url: "http://example.test/details/sensitive-value".into(),
        status: 204,
        response_headers: vec![],
        response_body: Body::from_bytes(b""),
        ..first.clone()
    };
    write_cassette(
        &mut fs::File::create(dir.path().join("run.scj")).unwrap(),
        &CassetteHeader {
            format: CASSETTE_FORMAT.into(),
            version: CASSETTE_VERSION,
            recorded_at_ms: 0,
            source: "test".into(),
        },
        &[first, second],
    )
    .unwrap();
    dir
}

fn run(dir: &tempfile::TempDir, flags: &[&str], expected: i32) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_suspect"))
        .current_dir(dir.path())
        .args([
            "test",
            "mutate",
            "suite.arazzo.yaml",
            "--cassette",
            "run.scj",
            "--format",
            "json",
        ])
        .args(flags)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(expected), "{output:?}");
    assert!(!String::from_utf8_lossy(&output.stdout).contains("sensitive-value"));
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn only_reached_exchanges_are_mutated_and_criteria_change_the_verdict() {
    let weak = fixture("", BODY);
    let snapshot = fs::read(weak.path().join("run.scj")).unwrap();
    let report = run(&weak, &[], 0);
    assert_eq!(report["baseline_passed"], true);
    assert_eq!(report["exercised"], 1);
    assert_eq!(report["unused"], 1);
    assert_eq!(report["detected"], 3);
    assert_eq!(report["survived"], 3);
    assert_eq!(report["cases"][3]["mutation"], "set #/ready to false");
    assert_eq!(report["cases"][3]["verdict"], "survived");
    assert_eq!(report, run(&weak, &["--check"], 1));
    assert_eq!(snapshot, fs::read(weak.path().join("run.scj")).unwrap());
    let strong = fixture(
        "        successCriteria:\n          - condition: $statusCode == 200 && $response.body#/ready == true\n",
        BODY,
    );
    let report = run(&strong, &[], 0);
    assert_eq!(report["cases"][3]["verdict"], "detected");
    assert_eq!(report["detected"], 4);
    assert_eq!(run(&weak, &["--conformance", "off"], 0)["detected"], 1);
}

#[test]
fn invalid_baseline_is_not_mutation_credit() {
    let dir = fixture("", r#"{"ready":"sensitive-value"}"#);
    let report = run(&dir, &[], 1);
    assert_eq!(report["baseline_passed"], false);
    assert_eq!(report["detected"], 0);
    assert_eq!(report["cases"], serde_json::json!([]));
}

#[test]
fn unrelated_query_cannot_establish_the_baseline() {
    let dir = fixture(
        "        parameters:\n          - {name: page, in: query, value: 2}\n",
        BODY,
    );
    let path = dir.path().join("run.scj");
    let (header, mut entries) = read_cassette(fs::File::open(&path).unwrap()).unwrap();
    entries[0].url.push_str("?page=1");
    write_cassette(&mut fs::File::create(&path).unwrap(), &header, &entries).unwrap();
    let report = run(&dir, &[], 1);
    assert_eq!(report["baseline_passed"], false);
    assert_eq!(report["exercised"], 0);
    assert_eq!(report["cases"], serde_json::json!([]));
    entries[0].url = "http://example.test/summary?page=2&token=[redacted]".into();
    write_cassette(&mut fs::File::create(path).unwrap(), &header, &entries).unwrap();
    assert_eq!(run(&dir, &[], 0)["baseline_passed"], true);
}

#[test]
fn downstream_replay_miss_is_not_an_assertion() {
    let dir = fixture(
        r#"        outputs:
          name: $response.body#/notes
      - stepId: read
        operationId: details
        parameters:
          - {name: name, in: path, value: $steps.fetch.outputs.name}
"#,
        BODY,
    );
    let report = run(&dir, &[], 1);
    assert_eq!(report["exercised"], 2);
    assert_eq!(report["cases"][5]["mutation"], "set #/notes to \"mutated\"");
    assert_eq!(report["cases"][5]["verdict"], "inconclusive");
    assert_eq!(report["cases"][6]["exchange"], 2);
}

#[test]
fn truncated_budget_is_explicit_and_never_a_clean_gate() {
    let dir = fixture("", BODY);
    let report = run(&dir, &["--max-mutants", "1"], 0);
    assert_eq!(report["limited"], true);
    assert_eq!(report["detected"], 1);
    assert_eq!(report["cases"].as_array().unwrap().len(), 1);
    assert_eq!(report, run(&dir, &["--max-mutants", "1", "--check"], 1));
    let passing = fixture(
        "        successCriteria:\n          - condition: $statusCode == 200 && $response.body#/ready == true\n",
        r#"{"ready":true}"#,
    );
    let clean = run(&passing, &["--check", "--max-mutants", "4"], 0);
    assert_eq!(clean["detected"], 4);
    assert_eq!(clean["limited"], false);
}
