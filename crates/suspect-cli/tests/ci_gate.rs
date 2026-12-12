//! A green gate means the requested checks actually ran.

use std::path::Path;
use std::process::{Command, Output};

use serde_json::{Value, json};

const SPEC: &str = "openapi: 3.1.0\ninfo: { title: Orders, version: '1' }\npaths:\n  /orders:\n    get:\n      operationId: listOrders\n      responses:\n        '200': { description: OK }\n";

fn project(root: &Path, options: Value) {
    std::fs::create_dir_all(root).unwrap();
    let mut manifest = json!({"version": 1, "entry": "api.yaml"});
    manifest
        .as_object_mut()
        .unwrap()
        .extend(options.as_object().unwrap().clone());
    std::fs::write(root.join("suspect.project.json"), manifest.to_string()).unwrap();
    std::fs::write(root.join("api.yaml"), SPEC).unwrap();
}

fn run(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_suspect"))
        .current_dir(root)
        .env_remove("SUSPECT_GIT_BASE")
        .env_remove("SUSPECT_BASE_URL")
        .env("NO_PROXY", "127.0.0.1")
        .arg("ci")
        .args(args)
        .args(["--format", "json"])
        .output()
        .unwrap()
}

fn report(root: &Path, args: &[&str], exit: i32) -> Value {
    let output = run(root, args);
    assert_eq!(output.status.code(), Some(exit), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}: {output:?}"))
}

#[test]
fn invalid_selections_fail_before_building() {
    let dir = tempfile::tempdir().unwrap();
    project(dir.path(), json!({}));
    for args in [
        &["--build", "--stage", "breking"][..],
        &["--build", "--stage", "check", "--stage", "breking"],
        &["--build", "--stage", "test", "--skip-tests"],
    ] {
        let output = run(dir.path(), args);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(!dir.path().join("build").exists());
    }
}

#[test]
fn optional_stages_cannot_pass_without_inputs() {
    let dir = tempfile::tempdir().unwrap();
    project(dir.path(), json!({"tests":{"arazzo":[]}, "codegen":[]}));
    let result = report(dir.path(), &[], 0);
    let stages = result["projects"][0]["stages"].as_array().unwrap();
    assert_eq!(stages[0]["status"], "passed");
    assert_eq!(stages.len(), 5);
    for stage in &stages[1..] {
        assert_eq!(stage["status"], "skipped", "{stage}");
        assert_eq!(stage["passed"], false);
        let name = stage["stage"].as_str().unwrap();
        let explicit = report(dir.path(), &["--stage", "check", "--stage", name], 1);
        assert_eq!(explicit["projects"][0]["stages"][1]["status"], "unknown");
    }
}

#[test]
fn failed_build_blocks_stale_artifacts_but_not_other_projects() {
    let dir = tempfile::tempdir().unwrap();
    let bad = dir.path().join("bad");
    project(&bad, json!({"overlays":["missing.yaml"]}));
    project(&dir.path().join("good"), json!({}));
    std::fs::create_dir(bad.join("build")).unwrap();
    std::fs::write(bad.join("build/spec.yaml"), SPEC).unwrap();
    let result = report(dir.path(), &["--build"], 1);
    assert_eq!(result["passed"], 1);
    assert_eq!(result["failed"], 1);
    let stages = &result["projects"][0]["stages"];
    assert_eq!(stages[0]["stage"], "build");
    assert_eq!(stages[0]["status"], "failed");
    assert_eq!(stages[1]["status"], "skipped");
    assert_eq!(result["projects"][1]["stages"][0]["status"], "passed");
}

#[test]
fn failing_build_status_propagates_even_when_validation_is_not_selected() {
    let dir = tempfile::tempdir().unwrap();
    project(dir.path(), json!({}));
    std::fs::write(
        dir.path().join("api.yaml"),
        SPEC.replace("/orders:", "/orders/{id}:"),
    )
    .unwrap();
    let result = report(dir.path(), &["--build", "--stage", "lint"], 1);
    assert_eq!(result["projects"][0]["stages"][0]["status"], "failed");
}

#[test]
fn missing_spec_or_malformed_suite_list_cannot_be_treated_as_empty() {
    let dir = tempfile::tempdir().unwrap();
    project(dir.path(), json!({}));
    std::fs::remove_file(dir.path().join("api.yaml")).unwrap();
    let missing = report(dir.path(), &["--stage", "check"], 1);
    assert_eq!(missing["projects"][0]["stages"][0]["status"], "unknown");
    for tests in [
        json!({"arazzo":[false]}),
        json!({"cassette":false}),
        json!({"credentials":123}),
        json!({"casette":"offline.json"}),
    ] {
        project(dir.path(), json!({"tests":tests}));
        let malformed = report(dir.path(), &[], 1);
        assert_eq!(malformed["projects"][0]["stages"][0]["status"], "unknown");
    }
}

#[test]
fn build_never_runs_an_unselected_suite() {
    let dir = tempfile::tempdir().unwrap();
    project(dir.path(), json!({"tests":{"arazzo":["not-here.yaml"]}}));
    let check = report(dir.path(), &["--build", "--stage", "check"], 0);
    assert_eq!(check["projects"][0]["stages"].as_array().unwrap().len(), 2);
    let skipped = report(dir.path(), &["--build", "--skip-tests"], 0);
    let tests = skipped["projects"][0]["stages"]
        .as_array()
        .unwrap()
        .last()
        .unwrap();
    assert_eq!(tests["stage"], "test");
    assert_eq!(tests["status"], "skipped");
    let required = report(dir.path(), &["--build", "--stage", "test"], 1);
    assert_eq!(required["projects"][0]["stages"][1]["status"], "unknown");
}

#[test]
fn git_gate_follows_published_references_and_blocks_warnings() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let service = root.join("service");
    project(
        &service,
        json!({"publish":{"output":"dist/v1/api.yaml","profiles":{"public":[]}}}),
    );
    let entry = service.join("api.yaml");
    let fields = root.join("order fields.yaml");
    std::fs::write(
        &entry,
        r#"openapi: 3.1.0
info: { title: Orders, version: '1' }
paths:
  /orders:
    post:
      operationId: createOrder
      requestBody:
        required: true
        content:
          application/json:
            schema: { $ref: '#/components/schemas/Order' }
            example: { $ref: 'not-a-file.yaml', amount: 10 }
      responses:
        '201': { description: Created }
components:
  schemas:
    Order: { $ref: '../order%20fields.yaml#/Order' }
"#,
    )
    .unwrap();
    let before = "Order: { type: object, properties: { amount: { type: integer, minimum: 1 } } }\n";
    std::fs::write(&fields, before).unwrap();
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .args(args)
            .current_dir(root)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    };
    git(&["init", "-q"]);
    git(&["add", "--force", "."]);
    let tree = git(&["write-tree"]);
    let args = ["--build", "--stage", "breaking", "--baseline", &tree];
    let clean = report(root, &args, 0);
    assert_eq!(clean["projects"][0]["stages"][1]["status"], "passed");
    for name in ["api.yaml", "spec.public.yaml"] {
        let published = std::fs::read_to_string(service.join("dist/v1").join(name)).unwrap();
        assert!(
            published.contains("../../../order%20fields.yaml#/Order"),
            "{published}"
        );
        assert!(published.contains("#/components/schemas/Order"));
        assert!(!published.contains("../not-a-file.yaml"));
    }
    std::fs::write(fields, before.replace("minimum: 1", "minimum: 10")).unwrap();
    let changed = report(root, &args, 1);
    let stage = &changed["projects"][0]["stages"][1];
    assert_eq!(stage["status"], "failed", "{stage}");
    assert_eq!(stage["errors"], 0, "{stage}");
    assert_eq!(stage["warnings"], 1, "{stage}");
}

#[cfg(feature = "live-http")]
#[test]
fn build_runs_the_selected_suite_exactly_once() {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    let dir = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    project(
        dir.path(),
        json!({"tests":{"arazzo":["flow.arazzo.yaml"],"base_url":base}}),
    );
    std::fs::write(
        dir.path().join("flow.arazzo.yaml"),
        "arazzo: 1.0.0\ninfo: { title: List, version: '1' }\nsourceDescriptions:\n  - { name: api, url: api.yaml, type: openapi }\nworkflows:\n  - workflowId: list\n    steps:\n      - { stepId: list, operationId: listOrders }\n",
    ).unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        drop(listener);
        let mut reader = BufReader::new(&stream);
        let mut head = String::new();
        while !head.ends_with("\r\n\r\n") {
            assert_ne!(reader.read_line(&mut head).unwrap(), 0);
        }
        assert!(head.starts_with("GET /orders "), "{head}");
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .unwrap();
    });
    let result = report(
        dir.path(),
        &["--build", "--stage", "test", "--stage", "test"],
        0,
    );
    let stages = result["projects"][0]["stages"].as_array().unwrap();
    assert_eq!(stages.len(), 2);
    assert_eq!(stages[1]["stage"], "test");
    assert_eq!(stages[1]["status"], "passed");
    server.join().unwrap();
}
