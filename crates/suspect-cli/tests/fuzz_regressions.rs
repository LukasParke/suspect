//! Replay recipes must reproduce the generated request without copying secrets.

use serde_json::{Value, json};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::Command;

const SPEC: &str = r#"openapi: 3.1.0
info: {title: Pets, version: '1'}
paths:
  /pets:
    post:
      operationId: addPet
      security: [{login: []}]
      requestBody:
        content:
          application/json:
            schema:
              type: object
              properties:
                name: {type: string}
                password: {type: string, example: sample-password}
      responses:
        '204': {description: created}
        '401': {description: unauthenticated}
        '403': {description: forbidden}
components:
  securitySchemes:
    login: {type: http, scheme: bearer}
"#;

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("api.yaml"), SPEC).unwrap();
    fs::write(
        dir.path().join("creds.json"),
        r#"{"auth":{"schemes":{"login":{"kind":"bearer","token":"runtime-credential"}}}}"#,
    )
    .unwrap();
    dir
}

fn run(dir: &Path, args: &[&str], expected: i32, fixed: bool) -> Vec<Value> {
    run_server(dir, args, expected, true, fixed.then_some(204))
}

fn run_server(
    dir: &Path,
    args: &[&str],
    expected: i32,
    expect_auth: bool,
    status_override: Option<u16>,
) -> Vec<Value> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let mut requests = Vec::new();
        for stream in listener.incoming() {
            let mut reader = BufReader::new(stream.unwrap());
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap() == 0 {
                break;
            }
            assert!(line.starts_with("POST /pets "));
            let mut length = 0;
            let mut authenticated = false;
            loop {
                line.clear();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
                let (name, value) = line.split_once(':').unwrap();
                if name.eq_ignore_ascii_case("content-length") {
                    length = value.trim().parse().unwrap();
                }
                if name.eq_ignore_ascii_case("authorization") {
                    authenticated = value.trim().starts_with("Bearer runtime-");
                }
            }
            assert_eq!(authenticated, expect_auth);
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let payload: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            let status = if let Some(status) = status_override {
                status
            } else if payload.get("name").is_some() {
                500
            } else {
                503
            };
            requests.push(payload);
            write!(
                reader.get_mut(),
                "HTTP/1.1 {status} X\r\nconnection: close\r\ncontent-length: 0\r\n\r\n"
            )
            .unwrap();
        }
        requests
    });
    let output = Command::new(env!("CARGO_BIN_EXE_suspect"))
        .current_dir(dir)
        .args([
            "test",
            "fuzz",
            "api.yaml",
            "--credentials",
            "creds.json",
            "--base-url",
        ])
        .arg(format!("http://{address}"))
        .args(args)
        .output()
        .unwrap();
    drop(TcpStream::connect(address).unwrap());
    let requests = server.join().unwrap();
    assert_eq!(output.status.code(), Some(expected), "{output:?}");
    requests
}

#[test]
fn saving_is_passive_and_replay_only_sends_the_minimized_case() {
    let dir = fixture();
    let root = dir.path();
    let flags = ["--regressions-out", "original.json", "--runs", "1"];
    let requests = run(root, &flags, 1, false);
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0]["password"], "sample-password");
    let original = fs::read_to_string(root.join("original.json")).unwrap();
    for forbidden in ["runtime-credential", "sample-password", "127.0.0.1"] {
        assert!(!original.contains(forbidden), "{original}");
    }
    assert!(run(root, &flags, 2, false).is_empty());
    assert_eq!(
        fs::read_to_string(root.join("original.json")).unwrap(),
        original
    );

    let reduced = ["--regressions-out", "small.json", "--runs", "1", "--shrink"];
    let attempts = run(root, &reduced, 1, false);
    assert!((2..=33).contains(&attempts.len()));
    let replay = ["--check-regressions", "small.json"];
    let minimal = vec![json!({"name": 0})];
    assert_eq!(run(root, &replay, 1, false), minimal);
    assert_eq!(run(root, &replay, 0, true), minimal);
    let conflict = [
        "--check-regressions",
        "small.json",
        "--report-file",
        "./small.json",
    ];
    assert!(run(root, &conflict, 2, true).is_empty());
    fs::write(root.join("api.yaml"), SPEC.replace("/pets:", "/renamed:")).unwrap();
    assert!(run(root, &replay, 2, false).is_empty());
}

#[test]
fn shrinking_requires_explicit_opt_in_and_a_bounded_budget() {
    let dir = fixture();
    let root = dir.path();
    assert!(run(root, &["--runs", "1", "--shrink"], 2, false).is_empty());
    for invalid in ["0", "129"] {
        assert!(
            run(
                root,
                &[
                    "--regressions-out",
                    "bad.json",
                    "--shrink",
                    "--shrink-limit",
                    invalid
                ],
                2,
                false
            )
            .is_empty()
        );
    }
    let flags = [
        "--runs",
        "1",
        "--regressions-out",
        "case.json",
        "--shrink",
        "--shrink-limit",
        "1",
    ];
    assert_eq!(run(root, &flags, 1, false).len(), 2);
    let replay = ["--check-regressions", "case.json", "--runs", "5"];
    assert!(run(root, &replay, 2, false).is_empty());
}

#[test]
fn evolved_cases_replay_without_another_random_campaign() {
    let dir = fixture();
    let args = [
        "--evolved",
        "--rounds",
        "1",
        "--per-round",
        "1",
        "--regressions-out",
        "seed.json",
    ];
    let requests = run(dir.path(), &args, 1, false);
    assert_eq!(requests.len(), 1);
    let replay = ["--check-regressions", "seed.json"];
    assert_eq!(run(dir.path(), &replay, 1, false), requests);
}

#[test]
fn authenticated_regressions_cannot_pass_by_losing_credentials() {
    let dir = fixture();
    let root = dir.path();
    let capture = ["--runs", "1", "--regressions-out", "case.json"];
    let replay = ["--check-regressions", "case.json"];
    assert_eq!(run(root, &capture, 1, false).len(), 1);
    let archive: Value =
        serde_json::from_slice(&fs::read(root.join("case.json")).unwrap()).unwrap();
    assert_eq!(archive["cases"][0]["auth"][0]["scheme"], "login");
    for status in [401, 403] {
        assert_eq!(run_server(root, &replay, 1, true, Some(status)).len(), 1);
    }
    for schemes in [
        json!({}),
        json!({"login":{"kind":"bearer","token":""}}),
        json!({"login":{"kind":"bearer","token":"runtime-credential","header":"Other"}}),
        json!({"login":{"kind":"clientCredentials","token_url":"http://127.0.0.1:0","client_id":"id","client_secret":"secret"}}),
    ] {
        fs::write(
            root.join("creds.json"),
            json!({"auth":{"schemes":schemes}}).to_string(),
        )
        .unwrap();
        assert!(run(root, &replay, 2, true).is_empty());
    }
    fs::write(
        root.join("creds.json"),
        r#"{"auth":{"schemes":{"login":{"kind":"bearer","token":"runtime-rotated"}}}}"#,
    )
    .unwrap();
    assert_eq!(run(root, &replay, 0, true).len(), 1);
}

#[test]
fn negative_auth_replays_without_credentials() {
    let dir = fixture();
    let capture = [
        "--runs",
        "0",
        "--negative-auth",
        "--regressions-out",
        "case.json",
    ];
    assert_eq!(
        run_server(dir.path(), &capture, 1, false, Some(204)).len(),
        1
    );
    let replay = ["--check-regressions", "case.json"];
    assert_eq!(
        run_server(dir.path(), &replay, 0, false, Some(401)).len(),
        1
    );
}

#[test]
fn transport_failures_do_not_copy_query_values_into_reports() {
    let dir = fixture();
    fs::write(
        dir.path().join("api.yaml"),
        SPEC.replace(
            "      requestBody:",
            r#"      parameters:
        - {name: q, in: query, schema: {type: string}}
        - {name: api_key, in: query, schema: {type: string, example: query-credential}}
      requestBody:"#,
        ),
    )
    .unwrap();
    for flags in [
        &[
            "--runs",
            "1",
            "--regressions-out",
            "case.json",
            "--shrink",
            "--shrink-limit",
            "1",
        ][..],
        &["--check-regressions", "case.json"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_suspect"))
            .current_dir(dir.path())
            .args([
                "test",
                "fuzz",
                "api.yaml",
                "--base-url",
                "http://127.0.0.1:0",
                "--credentials",
                "creds.json",
                "--report-file",
                "report.json",
                "--junit",
                "report.xml",
            ])
            .args(flags)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stdout).contains("transport failure:"));
        for bytes in [
            output.stdout,
            output.stderr,
            fs::read(dir.path().join("case.json")).unwrap(),
            fs::read(dir.path().join("report.json")).unwrap(),
            fs::read(dir.path().join("report.xml")).unwrap(),
        ] {
            let text = String::from_utf8_lossy(&bytes);
            assert!(
                !text.contains("query-credential") && !text.contains("runtime-credential"),
                "{text}"
            );
        }
    }
}
