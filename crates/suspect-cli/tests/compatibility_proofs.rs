use std::fs::{self, File};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use suspect_cli::commands::proof::{check_regressions, prove, write_regressions};
use suspect_journal::{Body, CassetteEntry, CassetteHeader, write_cassette};

fn revision(directory: &Path, name: &str, request: Value, response: Value) -> PathBuf {
    let root = directory.join(name);
    fs::create_dir_all(&root).unwrap();
    let spec = root.join("openapi.json");
    fs::write(root.join("order.json"), request.to_string()).unwrap();
    let document = json!({
        "openapi":"3.1.0",
        "info":{"title":"Orders", "version":"1.0.0"},
        "paths":{"/orders/{id}":{"post":{
            "operationId":"createOrder",
            "parameters":[{"name":"id","in":"path","required":true,"schema":{"type":"integer"}}],
            "requestBody":{"required":true, "content":{"application/json":{"schema":{"$ref":"./order.json"}}}},
            "responses":{"201":{"description":"created","content":{"application/json":{"schema":response}}}}
        }}}
    });
    fs::write(&spec, document.to_string()).unwrap();
    spec
}

fn orders(directory: &Path) -> (PathBuf, PathBuf) {
    let mut request = json!({
        "type":"object", "required":["amount"],
        "properties":{
            "amount":{"type":"integer", "minimum":1},
            "currency":{"type":"string"},
            "note":{"type":"string"}
        }
    });
    let mut response = json!({"type":"object", "required":["state"], "properties":{"state":{"enum":["paid","pending"]}}});
    let old = revision(directory, "old", request.clone(), response.clone());
    request["required"] = json!(["amount", "currency"]);
    response["properties"]["state"]["enum"] = json!(["paid", "pending", "refunded"]);
    let new = revision(directory, "new", request, response);
    (old, new)
}

#[test]
fn verifies_both_directions_and_replays_the_minimized_examples() {
    let directory = tempfile::tempdir().unwrap();
    let (old, new) = orders(directory.path());
    let proofs = prove(&old, &new, None).unwrap();
    assert_eq!(proofs.len(), 2, "{proofs:#?}");
    assert_eq!(proofs[0].operation, "POST /orders/{id}");
    assert_eq!(proofs[0].direction, "request");
    assert!(proofs[0].reason.contains("currency"));
    assert_eq!(proofs[1].direction, "response");
    let suite = directory.path().join("cases.json");
    write_regressions(&proofs, &suite).unwrap();
    let bytes = fs::read(&suite).unwrap();
    let saved: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(saved["cases"][0]["body"], json!({"amount":1}));
    assert_eq!(saved["cases"][1]["body"], json!({"state":"refunded"}));
    assert_eq!(saved["cases"][1]["status"], 201);
    assert!(write_regressions(&proofs, &suite).is_err());
    assert_eq!(fs::read(&suite).unwrap(), bytes);
    let replay = check_regressions(&old, &new, &suite).unwrap();
    assert_eq!(replay.len(), 2);
    assert_eq!(replay[0].evidence, "regression");
    assert!(check_regressions(&old, &old, &suite).unwrap().is_empty());
    assert!(check_regressions(&new, &new, &suite).is_err());
    assert!(prove(&new, &old, None).unwrap().is_empty());
}

#[test]
fn only_labels_observations_that_survive_anonymization() {
    let directory = tempfile::tempdir().unwrap();
    let (old, new) = orders(directory.path());
    let cassette = directory.path().join("orders.scj");
    let header = CassetteHeader {
        format: "suspect-cassette".to_owned(),
        version: 1,
        recorded_at_ms: 0,
        source: "private.example".to_owned(),
    };
    let mut entry = CassetteEntry {
        id: 1,
        method: "POST".to_owned(),
        url: "https://private.example/orders/123456?access_token=private-token".to_owned(),
        status: 201,
        request_headers: vec![
            ("content-type".to_owned(), "application/json".to_owned()),
            (
                "Authorization".to_owned(),
                "Bearer private-value".to_owned(),
            ),
        ],
        request_body: Body::from_bytes(br#"{"amount":874327,"note":"private-note"}"#),
        response_headers: vec![("content-type".to_owned(), "application/json".to_owned())],
        response_body: Body::from_bytes(br#"{"state":"paid"}"#),
        duration_ms: 10.0,
    };
    let record = |entry: CassetteEntry| {
        write_cassette(&mut File::create(&cassette).unwrap(), &header, &[entry]).unwrap()
    };
    record(entry.clone());
    let proofs = prove(&old, &new, Some(&cassette)).unwrap();
    assert_eq!(proofs[0].evidence, "observed");
    assert_eq!(proofs[0].recording_id, Some(1));
    let printed = serde_json::to_string(&proofs).unwrap();
    for secret in [
        "private",
        "123456",
        "874327",
        "Authorization",
        "access_token",
    ] {
        assert!(!printed.contains(secret), "{printed}");
    }
    entry.request_body = Body::from_bytes(br#"{"amount":0}"#);
    record(entry.clone());
    assert_eq!(
        prove(&old, &new, Some(&cassette)).unwrap()[0].evidence,
        "synthesized"
    );
    entry.request_body = Body::from_bytes(br#"{"amount":1,"password":"private-secret"}"#);
    record(entry);
    assert_eq!(
        prove(&old, &new, Some(&cassette)).unwrap()[0].evidence,
        "synthesized"
    );
}

#[test]
fn null_and_no_body_are_distinct_and_invalid_inputs_never_pass() {
    let directory = tempfile::tempdir().unwrap();
    let old = revision(
        directory.path(),
        "old",
        json!({"type":["null","string"]}),
        json!({}),
    );
    let new = revision(directory.path(), "new", json!({"type":"string"}), json!({}));
    let proofs = prove(&old, &new, None).unwrap();
    let suite = directory.path().join("cases.json");
    write_regressions(&proofs, &suite).unwrap();
    assert_eq!(check_regressions(&old, &new, &suite).unwrap().len(), 1);
    assert!(check_regressions(&old, &old, &suite).unwrap().is_empty());
    assert!(write_regressions(&[], &directory.path().join("empty")).is_err());
    for format in ["suspect.regressions.v1", "bogus"] {
        fs::write(&suite, json!({"format":format, "cases":[]}).to_string()).unwrap();
        assert!(check_regressions(&old, &new, &suite).is_err());
    }
}

#[test]
fn finds_a_tightened_bound_but_never_treats_missing_refs_as_proofs() {
    let directory = tempfile::tempdir().unwrap();
    let old = revision(
        directory.path(),
        "old",
        json!({"type":"integer","maximum":100}),
        json!({}),
    );
    let new = revision(
        directory.path(),
        "new",
        json!({"type":"integer","maximum":85}),
        json!({}),
    );
    let proofs = prove(&old, &new, None).unwrap();
    assert_eq!(proofs.len(), 1, "{proofs:?}");
    assert_eq!(
        serde_json::to_value(&proofs[0].example).unwrap()["body"],
        86
    );
    let suite = directory.path().join("cases.json");
    write_regressions(&proofs, &suite).unwrap();
    fs::remove_file(new.parent().unwrap().join("order.json")).unwrap();
    assert!(prove(&old, &new, None).unwrap().is_empty());
    assert!(check_regressions(&old, &new, &suite).is_err());
}

#[test]
fn an_optional_query_boundary_is_a_request_witness() {
    let directory = tempfile::tempdir().unwrap();
    let spec = |maximum: u16| {
        let input = directory.path().join(format!("{maximum}.json"));
        let document = json!({
            "openapi":"3.1.0", "info":{"title":"Orders", "version":"1"},
            "paths":{"/orders":{"get":{
                "operationId":"listOrders",
                "parameters":[{"name":"limit","in":"query","schema":{"type":"integer","maximum":maximum}}],
                "responses":{"200":{"description":"ok"}}
            }}}
        });
        fs::write(&input, document.to_string()).unwrap();
        input
    };
    let old = spec(100);
    let new = spec(20);
    let proofs = prove(&old, &new, None).unwrap();
    assert_eq!(proofs.len(), 1);
    assert_eq!(
        serde_json::to_value(&proofs[0].example).unwrap()["query"],
        "limit=21"
    );
}
