//! A release recommendation uses the same resolved contracts as diff and SDK generation.

use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

const SDK_FLAGS: &[&str] = &["--old-sdk", "old/sdk.json", "--new-sdk", "new/sdk.json"];

fn orders() -> Value {
    json!({
        "openapi": "3.1.0",
        "info": {"title": "Orders", "version": "1"},
        "servers": [{"url": "https://example.test"}],
        "paths": {"/orders": {"post": {
            "operationId": "createOrder",
            "requestBody": {"required": true, "content": {"application/json": {
                "schema": {"$ref": "./order.json"}
            }}},
            "responses": {"201": {"description": "Created"}}
        }}}
    })
}

fn write(root: &Path, name: &str, value: &Value) {
    fs::write(root.join(name), value.to_string()).unwrap();
}

fn prepare(candidate: &Value) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    for (side, spec) in [("old", &orders()), ("new", candidate)] {
        let dir = root.path().join(side);
        fs::create_dir(&dir).unwrap();
        write(&dir, "api.json", spec);
        write(
            &dir,
            "order.json",
            &json!({
                "type": "object",
                "required": ["amount"],
                "properties": {"amount": {"type":"integer"}, "currency":{"type":"string"}}
            }),
        );
        write(
            &dir,
            "sdk.json",
            &json!({
                "spec":"api.json",
                "targets":[{"backend":"typescript-http", "package_name":"orders-sdk", "package_version":"1.0.0"}]
            }),
        );
    }
    root
}

fn release(root: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_suspect"))
        .current_dir(root)
        .args([
            "release",
            "plan",
            "old/api.json",
            "new/api.json",
            "--format",
            "json",
        ])
        .args(args)
        .output()
        .unwrap()
}

fn plan(root: &Path, args: &[&str]) -> Value {
    let result = release(root, args);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_slice(&result.stdout).unwrap()
}

#[test]
fn changed_prose_is_not_an_api_removal() {
    let mut candidate = orders();
    candidate["paths"]["/orders"]["post"]["responses"]["201"]["description"] =
        json!("Order created.");
    let root = prepare(&candidate);
    let report = plan(root.path(), &[]);
    assert_eq!(report["semver"], "patch", "{report}");
    assert_eq!(report["changes"], json!([]));
    assert_eq!(report["review_required"], false);
    assert!(report["sdk_recommendations"].is_null());
}

#[test]
fn newly_required_external_property_needs_a_major_version() {
    let root = prepare(&orders());
    write(
        root.path(),
        "new/order.json",
        &json!({
            "type": "object",
            "required": ["amount","currency"],
            "properties": {"amount": {"type":"integer"}, "currency":{"type":"string"}}
        }),
    );
    let report = plan(root.path(), &[]);
    assert_eq!(report["semver"], "major", "{report}");
    assert_ne!(report["breaks"], json!([]));
    assert!(
        report["changelog"].as_str().unwrap().contains("/orders"),
        "{report}"
    );
}

#[test]
fn new_response_enum_value_is_a_verified_major_break() {
    let root = prepare(&orders());
    for (side, states) in [
        ("old", json!(["paid"])),
        ("new", json!(["paid", "refunded"])),
    ] {
        let mut document = orders();
        document["paths"]["/orders"]["post"]["responses"]["201"]["content"] =
            json!({"application/json": {"schema": {"type":"string","enum":states}}});
        write(root.path(), &format!("{side}/api.json"), &document);
    }
    let report = plan(root.path(), &[]);
    assert_eq!(report["semver"], "major", "{report}");
    assert!(
        report["verified_breaks"][0]
            .as_str()
            .unwrap()
            .contains("response"),
        "{report}"
    );
}

#[test]
fn a_new_endpoint_is_an_addition() {
    let mut candidate = orders();
    candidate["paths"]["/users"] = json!({"get":{
        "operationId":"getUsers","responses":{"200":{"description":"OK"}}
    }});
    let root = prepare(&candidate);
    let report = plan(root.path(), SDK_FLAGS);
    assert_eq!(report["semver"], "minor", "{report}");
    assert_eq!(report["changes"][0]["kind"], "added");
    assert_eq!(
        report["sdk_recommendations"][0]["semver"], "minor",
        "{report}"
    );
}

#[test]
fn native_rename_is_reported_separately_from_the_wire_bump() {
    let mut candidate = orders();
    candidate["paths"]["/orders"]["post"]["operationId"] = json!("placeOrder");
    let root = prepare(&candidate);
    let report = plan(root.path(), SDK_FLAGS);
    assert_eq!(report["semver"], "patch", "{report}");
    let sdk = &report["sdk_recommendations"][0];
    assert_eq!(sdk["backend"], "typescript-http");
    assert_eq!(sdk["semver"], "major");
    let migrations = sdk["migrations"].to_string();
    assert!(
        migrations.contains("createOrder") && migrations.contains("placeOrder"),
        "{migrations}"
    );
    assert!(!root.path().join("typescript").exists());
}

#[test]
fn no_safe_bump_when_the_wire_comparison_is_unknown() {
    let mut candidate = orders();
    candidate["paths"]["/orders"]["post"]["x-custom-protocol"] = json!("changed");
    let root = prepare(&candidate);
    let report = plan(root.path(), &[]);
    assert_eq!(report["semver"], "review", "{report}");
    assert_eq!(report["review_required"], true);
}

#[test]
fn unverified_credential_requirements_need_review() {
    let mut candidate = orders();
    candidate["components"] = json!({
        "securitySchemes": {"key": {"type": "apiKey", "in": "header", "name": "X-API-Key"}}
    });
    candidate["paths"]["/orders"]["post"]["security"] = json!([{"key":[]}]);
    let root = prepare(&candidate);
    let report = plan(root.path(), &[]);
    assert_eq!(report["semver"], "review", "{report}");
    assert_eq!(report["review_required"], true);
    assert_eq!(report["verified_breaks"], json!([]));
}

#[test]
fn an_unavailable_native_plan_is_not_a_patch() {
    let root = prepare(&orders());
    for side in ["old", "new"] {
        write(
            root.path(),
            &format!("{side}/sdk.json"),
            &json!({
                "spec":"api.json", "targets": [{
                    "backend":"typescript-http", "package_name":"Not A Package", "package_version":"1.0.0"
                }]
            }),
        );
    }
    let report = plan(root.path(), SDK_FLAGS);
    let sdk = &report["sdk_recommendations"][0];
    assert_eq!(sdk["semver"], "review", "{report}");
    assert_eq!(sdk["review_required"], true);
    assert!(!sdk["migrations"].as_array().unwrap().is_empty());
}

#[test]
fn sdk_sessions_must_be_paired_and_match_the_spec_revisions() {
    let mut candidate = orders();
    candidate["paths"]["/orders"]["post"]["operationId"] = json!("placeOrder");
    let root = prepare(&candidate);
    for flags in [
        &["--old-sdk", "old/sdk.json"][..],
        &["--old-sdk", "new/sdk.json", "--new-sdk", "new/sdk.json"],
    ] {
        let result = release(root.path(), flags);
        assert_eq!(result.status.code(), Some(2));
        assert!(result.stdout.is_empty());
    }
}
