use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::{Value, json};

fn run(root: &Path, args: &[&str], status: i32) -> Output {
    let result = Command::new(env!("CARGO_BIN_EXE_suspect"))
        .current_dir(root)
        .env_remove("SUSPECT_GIT_BASE")
        .args(["review", "--format", "json"])
        .args(args)
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(status), "{result:?}");
    result
}

fn report(root: &Path, args: &[&str], status: i32) -> Value {
    let result = run(root, args, status);
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["format"], "suspect.review.v1");
    report
}

fn put(root: &Path, name: &str, data: Value) {
    fs::write(root.join(name), data.to_string()).unwrap();
}

fn revision(root: &Path, id: &str, required: &[&str]) {
    fs::create_dir_all(root).unwrap();
    put(
        root,
        "orders.json",
        json!({
            "openapi": "3.1.0", "info": {"title":"Orders","version":"1.0.0"},
            "paths": {"/orders":{"post":{
                "operationId": id,
                "requestBody": {"required":true,"content":{"application/json":{"schema":{"$ref":"order.json"}}}},
                "responses": {"201":{"description":"Created"}}
            }}}
        }),
    );
    put(
        root,
        "order.json",
        json!({
            "type":"object","required":required,
            "properties":{"amount":{"type":"integer"},"currency":{"type":"string"}}
        }),
    );
    put(
        root,
        "sdk.json",
        json!({
            "spec":"orders.json","targets":[{"backend":"typescript-http","package_name":"orders-sdk","package_version":"1.0.0"}]
        }),
    );
}

fn project(root: &Path) {
    put(
        root,
        "suspect.project.json",
        json!({
            "version":1, "entry":"orders.json",
            "codegen":[{"name":"ts","profile":"typescript-http","package_name":"orders-sdk","package_version":"1.0.0","out":"sdk"}]
        }),
    );
}

#[test]
fn a_verified_case_can_be_saved_replayed_and_fixed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    revision(&root.join("old"), "createOrder", &["amount"]);
    revision(&root.join("new"), "createOrder", &["amount", "currency"]);
    let args = [
        "old/orders.json",
        "new/orders.json",
        "--old-sdk",
        "old/sdk.json",
        "--new-sdk",
        "new/sdk.json",
        "--regressions-out",
        "failure.json",
    ];
    let review = report(root, &args, 1);
    assert_eq!(review["verdict"], "breaking");
    assert_eq!(review["proofs"][0]["direction"], "request");
    assert_eq!(review["proofs"][0]["evidence"], "synthesized");
    assert!(
        review["proofs"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("currency")
    );
    assert_eq!(review["sdk"][0]["backend"], "typescript-http");
    assert!(review["consumers"].is_null() && review["traffic"].is_null());
    let suite = fs::read(root.join("failure.json")).unwrap();
    run(root, &args, 2);
    assert_eq!(fs::read(root.join("failure.json")).unwrap(), suite);
    let check = [
        "old/orders.json",
        "new/orders.json",
        "--check-regressions",
        "failure.json",
    ];
    assert_eq!(
        report(root, &check, 1)["proofs"][0]["evidence"],
        "regression"
    );
    revision(&root.join("new"), "createOrder", &["amount"]);
    assert_eq!(report(root, &check, 0)["verdict"], "passed");
}

#[test]
fn a_different_external_target_cannot_stand_in_for_the_reviewed_sdk_input() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    revision(&root.join("old"), "createOrder", &["amount"]);
    revision(&root.join("new"), "createOrder", &["amount", "currency"]);
    let output = run(
        root,
        &[
            "old/orders.json",
            "new/orders.json",
            "--old-sdk",
            "new/sdk.json",
            "--new-sdk",
            "new/sdk.json",
            "--regressions-out",
            "failure.json",
        ],
        2,
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains("does not match"));
    assert!(!root.join("failure.json").exists());
}

#[test]
fn renamed_sdk_call_gets_a_reviewable_patch_without_writing_the_consumer() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    revision(&root.join("old"), "createOrder", &["amount"]);
    revision(root, "placeOrder", &["amount"]);
    project(root);
    let source = "import { createClient } from 'orders-sdk';\nconst client = createClient({});\nclient.createOrder({});\n";
    fs::write(root.join("shop.ts"), source).unwrap();
    let args = [
        "old/orders.json",
        "orders.json",
        "--consumers",
        ".",
        "--patch-out",
        "shop.patch",
    ];
    let review = report(root, &args, 1);
    assert_eq!(review["verdict"], "review-required");
    assert_eq!(
        review["consumers"]["operations"][0]["call_sites"][0]["path"],
        "shop.ts"
    );
    let patch = fs::read_to_string(root.join("shop.patch")).unwrap();
    assert!(patch.contains("+client.placeOrder({});"), "{patch}");
    assert_eq!(fs::read_to_string(root.join("shop.ts")).unwrap(), source);
    run(root, &args, 2);
    assert_eq!(fs::read_to_string(root.join("shop.patch")).unwrap(), patch);
    let sdk = report(
        root,
        &[
            "old/orders.json",
            "orders.json",
            "--old-sdk",
            "old/sdk.json",
            "--new-sdk",
            "sdk.json",
        ],
        1,
    );
    assert_eq!(sdk["verdict"], "breaking");
    assert_eq!(sdk["sdk"][0]["semver"], "major");
}

#[test]
fn project_review_uses_git_closure_and_stable_source_addresses() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    revision(root, "createOrder", &["amount"]);
    project(root);
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .current_dir(root)
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    };
    git(&["init", "-q"]);
    git(&["add", "--force", "."]);
    let tree = git(&["write-tree"]);
    revision(root, "createOrder", &["amount", "currency"]);
    let args = ["--base", &tree];
    let review = report(root, &args, 1);
    assert_eq!(review["verdict"], "breaking");
    assert_eq!(review["sdk"][0]["backend"], "typescript-http");
    assert_eq!(
        review["wire"][0]["source_before"]["document"],
        format!("{tree}:orders.json")
    );
    assert_eq!(review, report(root, &args, 1));
    revision(root, "createOrder", &["amount"]);
    let manifest = root.join("suspect.project.json");
    let mut modified: Value = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    modified["codegen"][0]["package_name"] = json!("renamed-sdk");
    modified["codegen"][0]["package_version"] = json!("2.0.0");
    put(root, "suspect.project.json", modified.clone());
    let renamed = report(root, &args, 1);
    assert_eq!(renamed["sdk"][0]["previous_version"], "1.0.0");
    assert_eq!(renamed["sdk"][0]["candidate_version"], "2.0.0");
    assert_eq!(renamed["sdk"][0]["semver"], "major");
    modified["codegen"] = json!([]);
    put(root, "suspect.project.json", modified.clone());
    let removed = report(root, &args, 1);
    assert_eq!(removed["sdk"][0]["semver"], "major");
    assert!(removed["sdk"][0]["candidate_version"].is_null());
    modified["overlays"] = json!(["public.overlay.yaml"]);
    put(root, "suspect.project.json", modified);
    let unassessed = report(root, &args, 1);
    assert_eq!(unassessed["verdict"], "review-required");
    assert!(
        unassessed["limitations"][0]
            .as_str()
            .unwrap()
            .contains("overlays")
    );
}
