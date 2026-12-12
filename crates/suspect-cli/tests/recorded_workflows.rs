use std::fs::File;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;
use suspect_journal::{Body, CASSETTE_FORMAT, CASSETTE_VERSION, CassetteEntry, CassetteHeader};

const API: &str = r#"openapi: 3.1.0
info: {title: Tasks, version: "1.0"}
paths:
  /tasks:
    post:
      operationId: createTask
      parameters:
        - {name: X-Trace, in: header, required: true, schema: {type: string}}
      requestBody:
        required: true
        content:
          application/json:
            schema:
              type: object
              required: [title]
              properties:
                title: {type: string}
      responses:
        "201":
          description: Created
          content:
            application/json:
              schema: {type: object}
  /tasks/{taskId}:
    get:
      operationId: getTask
      parameters:
        - {name: taskId, in: path, required: true, schema: {type: string}}
        - {name: search, in: query, required: true, schema: {type: string}}
      responses:
        "200": {description: Success}
        "404": {description: Missing}
"#;

fn run(dir: &Path, args: &[&str], expected: i32) -> Output {
    let output = Command::new(env!("CARGO_BIN_EXE_suspect"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(expected),
        "{args:?}: {}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn recording(dir: &Path, entries: &[CassetteEntry]) {
    std::fs::write(dir.join("api.yaml"), API).unwrap();
    suspect_journal::write_cassette(
        &mut File::create(dir.join("test.scj")).unwrap(),
        &CassetteHeader {
            format: CASSETTE_FORMAT.into(),
            version: CASSETTE_VERSION,
            recorded_at_ms: 0,
            source: "private-origin".into(),
        },
        entries,
    )
    .unwrap();
}

fn exchanges() -> Vec<CassetteEntry> {
    let create = CassetteEntry {
        id: 1,
        method: "POST".into(),
        url: "https://example.test/tasks".into(),
        request_headers: vec![
            ("Content-Type".into(), "application/json".into()),
            ("X-Trace".into(), "private-trace".into()),
            ("Authorization".into(), "Bearer private-key".into()),
        ],
        request_body: Body::from_bytes(br#"{"password":"private-pass","title":"private-title"}"#),
        response_headers: vec![("Content-Type".into(), "application/json".into())],
        response_body: Body::from_bytes(br#"{"id":"private-id"}"#),
        status: 201,
        duration_ms: 1.0,
    };
    let read = CassetteEntry {
        id: 2,
        method: "GET".into(),
        url: "https://example.test/tasks/private-id?search=private%20search&token=private-key"
            .into(),
        request_headers: vec![],
        request_body: Body::from_bytes(&[]),
        response_headers: vec![],
        response_body: Body::from_bytes(&[]),
        status: 200,
        duration_ms: 1.0,
    };
    let missing = CassetteEntry {
        id: 3,
        status: 404,
        url: "https://example.test/tasks/unknown?search=private%20search".into(),
        ..read.clone()
    };
    vec![create, read, missing]
}

const GENERATE: &[&str] = &[
    "gen",
    "arazzo",
    "api.yaml",
    "--cassette",
    "test.scj",
    "-o",
    "tests/suite.arazzo.yaml",
];
const REPLAY: &[&str] = &[
    "test",
    "run",
    "tests/suite.arazzo.yaml",
    "--cassette",
    "test.scj",
    "--check-requests",
];

#[test]
fn imports_and_replays_a_sequence_without_persisting_values() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let mut entries = exchanges();
    recording(dir, &entries);
    run(dir, GENERATE, 0);
    let suite = std::fs::read_to_string(dir.join("tests/suite.arazzo.yaml")).unwrap();
    for confidential in [
        "private",
        "unknown",
        "example.test",
        "Authorization",
        "password",
        "token",
    ] {
        assert!(!suite.contains(confidential), "{suite}");
    }
    assert!(suite.contains("$steps.createTask_1.outputs.id"), "{suite}");
    assert!(suite.contains("$inputs.createTask_1_body"), "{suite}");
    assert!(suite.contains("$statusCode == 404"), "{suite}");
    run(dir, &["check", "tests/suite.arazzo.yaml"], 0);
    let mut check = GENERATE.to_vec();
    check.push("--check");
    run(dir, &check, 0);
    let success = run(dir, REPLAY, 0);
    assert!(String::from_utf8_lossy(&success.stdout).contains("3 passed"));
    let missing = run(dir, &["test", "run", "tests/suite.arazzo.yaml"], 2);
    assert!(String::from_utf8_lossy(&missing.stderr).contains("--input"));
    entries[2].status = 200;
    recording(dir, &entries);
    run(dir, &check, 1);
    run(dir, REPLAY, 1);
    entries.swap(0, 1);
    entries[0].id = 1;
    entries[1].id = 2;
    recording(dir, &entries);
    let mismatched = run(dir, REPLAY, 2);
    assert!(String::from_utf8_lossy(&mismatched.stderr).contains("no longer matches"));
}

#[test]
fn generated_workflows_cannot_fall_back_to_another_query() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    recording(dir, &exchanges());
    run(dir, GENERATE, 0);
    let mut changed = REPLAY.to_vec();
    changed.extend(["--input", "getTask_2_search_2=other"]);
    let result = run(dir, &changed, 1);
    assert!(String::from_utf8_lossy(&result.stdout).contains("no recorded exchange"));
    std::fs::write(
        dir.join("handwritten.arazzo.yaml"),
        r#"arazzo: 1.0.1
info: {title: Example, version: "1"}
sourceDescriptions:
  - {name: api, type: openapi, url: api.yaml}
workflows:
  - workflowId: manual
    steps:
      - stepId: lookup
        operationId: getTask
        parameters:
          - {name: taskId, in: path, value: private-id}
          - {name: search, in: query, value: other}
"#,
    )
    .unwrap();
    run(
        dir,
        &[
            "test",
            "run",
            "handwritten.arazzo.yaml",
            "--cassette",
            "test.scj",
        ],
        0,
    );
}

#[test]
fn neither_source_can_be_the_destination() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    recording(dir, &exchanges());
    for source in ["test.scj", "api.yaml"] {
        let original = std::fs::read(dir.join(source)).unwrap();
        let assert_refused = |output: &str| {
            run(
                dir,
                &[
                    "gen",
                    "arazzo",
                    "api.yaml",
                    "--cassette",
                    "test.scj",
                    "-o",
                    output,
                ],
                2,
            );
            assert_eq!(std::fs::read(dir.join(source)).unwrap(), original);
        };
        assert_refused(source);
        assert_refused(&format!("./{source}"));
        #[cfg(unix)]
        {
            let link = format!("link-{source}");
            std::os::unix::fs::symlink(source, dir.join(&link)).unwrap();
            assert_refused(&link);
            let hardlink = format!("hardlink-{source}");
            std::fs::hard_link(dir.join(source), dir.join(&hardlink)).unwrap();
            assert_refused(&hardlink);
        }
    }
}

#[test]
fn json_output_preserves_source_and_title_overrides() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    recording(dir, &exchanges());
    let output = run(
        dir,
        &[
            "gen",
            "arazzo",
            "api.yaml",
            "--cassette",
            "test.scj",
            "--to",
            "json",
            "--source-url",
            "../api.yaml",
            "--source-name",
            "tasks",
            "--title",
            "task suite",
        ],
        0,
    );
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["info"]["title"], "task suite");
    assert_eq!(value["sourceDescriptions"][0]["url"], "../api.yaml");
    assert_eq!(value["sourceDescriptions"][0]["name"], "tasks");
    assert_eq!(value["workflows"][0]["steps"].as_array().unwrap().len(), 3);
}

#[test]
fn rejects_unknown_and_opaque_requests_without_disclosing_or_writing() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    recording(dir, &[]);
    run(dir, GENERATE, 2);
    let mut entries = exchanges();
    entries[1].url.push_str("&extra-private=private-value");
    recording(dir, &entries);
    let rejected = run(dir, GENERATE, 2);
    let diagnostic = String::from_utf8_lossy(&rejected.stderr);
    assert!(
        diagnostic.contains("undeclared query parameter"),
        "{diagnostic}"
    );
    assert!(!diagnostic.contains("private"), "{diagnostic}");
    entries = exchanges();
    entries[0].request_headers[0].1 = "text/plain".into();
    recording(dir, &entries);
    run(dir, GENERATE, 2);
    entries[0].url = "https://example.test/private-token".into();
    recording(dir, &entries);
    let response = run(dir, GENERATE, 2);
    let error = String::from_utf8_lossy(&response.stderr);
    assert!(!error.contains("private-token"), "{error}");
    assert!(error.contains("exchange 1"), "{error}");
    assert!(!dir.join("tests/suite.arazzo.yaml").exists());
}
