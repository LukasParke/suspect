//! `suspect traffic drift` unit tests: template matching, exchange parsing, and
//! the report computation over a small hand-built spec.

use suspect_cli::commands::drift::{Exchange, drift_report, exchange_from_line, from_method_url};
use suspect_ir::{IrOperation, IrParameter, IrSpec, Method, ParamIn};

fn query_param(name: &str) -> IrParameter {
    IrParameter {
        name: name.to_owned(),
        location: ParamIn::Query,
        ..Default::default()
    }
}

fn op(method: Method, path: &str, queries: &[&str]) -> IrOperation {
    IrOperation {
        method,
        path: path.to_owned(),
        parameters: queries.iter().map(|q| query_param(q)).collect(),
        ..Default::default()
    }
}

fn mini_spec() -> IrSpec {
    let operations = vec![
        op(Method::Get, "/library/sections/", &[]),
        op(Method::Get, "/hubs/search", &["query", "sectionId"]),
        op(Method::Post, "/playlists", &["title"]),
        op(Method::Get, "/library/metadata/{ratingKey}", &[]),
        op(Method::Get, "/playlists/{playlistId}/items", &[]),
        op(Method::Get, "/transcode/universal/start.{extension}", &[]),
    ];
    let mut spec = IrSpec::default();
    for op in operations {
        let idx = spec.operations.len() as u32;
        if let Some(id) = &op.id {
            spec.by_operation_id.insert(id.clone(), idx);
        }
        spec.by_method_path
            .insert((op.method, op.path.clone()), idx);
        spec.operations.push(op);
    }
    spec
}

fn ex(method: &str, url: &str) -> Exchange {
    from_method_url(method, url)
}

#[test]
fn url_parsing_handles_absolute_and_path_only() {
    let e = ex(
        "get",
        "http://localhost:32400/hubs/search?query=test&page=2",
    );
    assert_eq!(e.method, "GET");
    assert_eq!(e.path, "/hubs/search");
    assert_eq!(
        e.query,
        ["page", "query"].into_iter().map(str::to_owned).collect()
    );

    let e = ex("POST", "/playlists?title=CI");
    assert_eq!(e.method, "POST");
    assert_eq!(e.path, "/playlists");
    assert_eq!(e.query, ["title"].into_iter().map(str::to_owned).collect());
}

#[test]
fn journal_and_cassette_lines_both_parse() {
    let journal = serde_json::json!({
        "kind": "traffic", "method": "GET",
        "url": "http://x/identity", "status": 200,
        "verdict": {"pass": []}
    });
    let e = exchange_from_line(&journal).expect("journal line parses");
    assert_eq!(e.path, "/identity");

    let cassette = serde_json::json!({
        "id": 1, "method": "GET", "url": "http://x/identity",
        "status": 200, "request_headers": [], "response_headers": []
    });
    let e = exchange_from_line(&cassette).expect("cassette line parses");
    assert_eq!(e.path, "/identity");

    let meta = serde_json::json!({"kind": "meta", "msg": "started"});
    assert!(exchange_from_line(&meta).is_none());
    let header = serde_json::json!({"format": "suspect.cassette.v1"});
    assert!(exchange_from_line(&header).is_none());
}

#[test]
fn trailing_slash_and_templates_match() {
    let exchanges = vec![
        ex("GET", "http://x/library/sections"), // spec says `/library/sections/`
        ex("GET", "http://x/library/sections/"), // ...and its exact spelling
        ex("GET", "http://x/library/metadata/12345"), // `{ratingKey}` template
        ex("GET", "http://x/transcode/universal/start.m4s"), // embedded capture
        ex("POST", "http://x/playlists?title=CI"),
    ];
    let report = drift_report(&mini_spec(), &exchanges);
    assert!(
        report.missing_endpoints.is_empty(),
        "every documented spelling matches: {:?}",
        report.missing_endpoints
    );
}

#[test]
fn concrete_route_wins_over_earlier_template_even_when_the_method_is_missing() {
    let spec = IrSpec {
        operations: vec![
            op(Method::Get, "/orders/{id}", &[]),
            op(Method::Get, "/orders/recent", &["count"]),
            op(Method::Post, "/orders/batch", &[]),
        ],
        ..Default::default()
    };
    let report = drift_report(
        &spec,
        &[
            ex("GET", "/orders/recent?count=3"),
            ex("GET", "/orders/batch"),
        ],
    );
    assert!(report.query_param_gaps.is_empty());
    assert_eq!(report.missing_endpoints.len(), 1);
    assert_eq!(report.missing_endpoints[0].path, "/orders/batch");
}

#[test]
fn off_spec_paths_and_methods_report_as_missing() {
    let exchanges = vec![
        ex("GET", "http://x/not/in/spec"),
        ex("DELETE", "http://x/hubs/search"), // path known, method undeclared
    ];
    let report = drift_report(&mini_spec(), &exchanges);
    let missing: Vec<String> = report
        .missing_endpoints
        .iter()
        .map(|m| format!("{} {}", m.method, m.path))
        .collect();
    assert!(
        missing.contains(&"GET /not/in/spec".to_owned()),
        "{missing:?}"
    );
    assert!(
        missing.contains(&"DELETE /hubs/search".to_owned()),
        "an undeclared method on a known path is a gap: {missing:?}"
    );
}

#[test]
fn undeclared_query_params_report_per_operation() {
    let exchanges = vec![
        ex("GET", "http://x/hubs/search?query=test&count=10"),
        ex("POST", "http://x/playlists?title=CI&titleSort=zz"),
    ];
    let report = drift_report(&mini_spec(), &exchanges);
    let gaps: Vec<String> = report
        .query_param_gaps
        .iter()
        .map(|g| {
            format!(
                "{} {} {}",
                g.method,
                g.path,
                g.missing_query_params.join(",")
            )
        })
        .collect();
    assert!(
        gaps.contains(&"GET /hubs/search count".to_owned()),
        "undeclared params are named: {gaps:?}"
    );
    assert!(
        gaps.contains(&"POST /playlists titleSort".to_owned()),
        "declared params are not flagged: {gaps:?}"
    );
    assert_eq!(report.query_param_gaps.len(), 2);
}

#[test]
fn untested_operations_are_coverage_not_gaps() {
    let exchanges = vec![ex("GET", "http://x/identity")];
    let report = drift_report(&mini_spec(), &exchanges);
    // 6 declared ops, none matched: all untested, one missing (identity).
    assert_eq!(report.summary.untested_in_spec, 6);
    assert_eq!(report.summary.missing_from_spec, 1);
    assert_eq!(report.summary.endpoints_captured, 1);
    assert_eq!(report.summary.endpoints_in_spec, 6);
}

// ------------------------------------------------------------ binary contract

const CLI_SPEC: &str = "openapi: 3.1.0\ninfo: {title: Drift, version: '1'}\npaths:\n  /pets:\n    get:\n      parameters:\n        - {name: limit, in: query, schema: {type: integer}}\n      responses:\n        '200': {description: ok}\n";

/// Runs `suspect traffic drift` over a spec and a one-line-per-record traffic file.
fn run_drift(traffic: &str, extra: &[&str]) -> std::process::Output {
    let dir = tempfile::tempdir().unwrap();
    let spec = dir.path().join("openapi.yaml");
    let cassette = dir.path().join("traffic.jsonl");
    std::fs::write(&spec, CLI_SPEC).unwrap();
    std::fs::write(&cassette, traffic).unwrap();
    std::process::Command::new(env!("CARGO_BIN_EXE_suspect"))
        .args(["traffic", "drift"])
        .arg(&spec)
        .arg(&cassette)
        .args(extra)
        .output()
        .unwrap()
}

const GAPPY_TRAFFIC: &str = "{\"id\":\"1\",\"method\":\"GET\",\"url\":\"http://x/pets?limit=1&debug=1\",\"status\":200}\n{\"id\":\"2\",\"method\":\"DELETE\",\"url\":\"http://x/pets\",\"status\":204}\n";

#[test]
fn check_reports_gaps_as_exit_1() {
    let output = run_drift(GAPPY_TRAFFIC, &["--check"]);
    assert_eq!(output.status.code(), Some(1));
    let clean = run_drift(
        "{\"id\":\"1\",\"method\":\"GET\",\"url\":\"http://x/pets?limit=1\",\"status\":200}\n",
        &["--check"],
    );
    assert_eq!(clean.status.code(), Some(0));
}

#[test]
fn sarif_reports_each_gap_as_a_result() {
    let output = run_drift(GAPPY_TRAFFIC, &["--format", "sarif"]);
    assert_eq!(output.status.code(), Some(0), "gaps alone do not fail");
    let log: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(log["version"], "2.1.0");
    let results = log["runs"][0]["results"].as_array().unwrap();
    let rules: Vec<&str> = results
        .iter()
        .map(|r| r["ruleId"].as_str().unwrap())
        .collect();
    assert_eq!(rules, ["drift-missing-endpoint", "drift-query-param-gap"]);

    // An empty traffic file is a valid, empty log.
    let empty = run_drift("", &["--format", "sarif"]);
    assert!(empty.status.success());
    let log: serde_json::Value = serde_json::from_slice(&empty.stdout).unwrap();
    assert!(log["runs"][0]["results"].as_array().unwrap().is_empty());
}

#[test]
fn cassette_response_schema_and_status_violations_report_as_drift() {
    let dir = tempfile::tempdir().unwrap();
    let spec = dir.path().join("openapi.yaml");
    let cassette = dir.path().join("rec.scj");
    std::fs::write(
        &spec,
        r##"
openapi: 3.1.0
info: { title: DriftSchema, version: "1" }
paths:
  /pets:
    get:
      responses:
        '200':
          description: ok
          content:
            application/json:
              schema:
                type: object
                required: [items]
                properties:
                  items: { type: array }
"##,
    )
    .unwrap();
    // Write real Suspect Cassette entries: one 200 missing required `items`,
    // and one undeclared 418 status.
    let e1 = serde_json::json!({
        "id": 1,
        "method": "GET",
        "url": "http://x/pets",
        "status": 200,
        "response_headers": [["content-type", "application/json"]],
        "response_body": suspect_journal::Body::from_bytes(b"{}")
    });
    let e2 = serde_json::json!({
        "id": 2,
        "method": "GET",
        "url": "http://x/pets",
        "status": 418,
        "response_headers": [],
        "response_body": suspect_journal::Body::from_bytes(b"")
    });
    std::fs::write(&cassette, format!("{e1}\n{e2}\n")).unwrap();

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_suspect"))
        .args(["traffic", "drift"])
        .arg(&spec)
        .arg(&cassette)
        .args(["--check", "--format", "json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["summary"]["response_violations"], 2, "{report:#}");

    // With --conformance off, response violations are skipped and --check exits 0.
    let off = std::process::Command::new(env!("CARGO_BIN_EXE_suspect"))
        .args(["traffic", "drift"])
        .arg(&spec)
        .arg(&cassette)
        .args(["--check", "--conformance", "off"])
        .output()
        .unwrap();
    assert_eq!(off.status.code(), Some(0));
}
