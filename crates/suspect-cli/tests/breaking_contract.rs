//! Public change gates agree about resolved, directional HTTP contracts.

use std::{fs, path::Path, process::Command, sync::Arc};

use serde_json::{Value, json};
use suspect_cli::commands::breaking;
use suspect_codegen::compatibility::Impact;
use suspect_lsp::commands;
use suspect_ref::WorkspaceBuilder;
use suspect_source::Uri;

fn revisions(request: bool, previous: &str, current: &str) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let content = json!({"application/json":{"schema":{"$ref":"./binding.yaml"}}});
    let mut operation =
        json!({"operationId":"placeOrder","responses":{"201":{"description":"OK"}}});
    if request {
        operation["requestBody"] = json!({"required":true,"content":content});
    } else {
        operation["responses"]["201"]["content"] = content;
    }
    let spec = json!({"openapi":"3.1.0","info":{"title":"Orders","version":"1"},
        "paths":{"/orders":{"post":operation}}});
    for (side, schema) in [("before", previous), ("after", current)] {
        let directory = root.path().join(side);
        fs::create_dir(&directory).unwrap();
        fs::write(directory.join("api.json"), spec.to_string()).unwrap();
        fs::write(directory.join("binding.yaml"), "$ref: './order.yaml'\n").unwrap();
        fs::write(directory.join("order.yaml"), schema).unwrap();
        fs::write(
            directory.join("sdk.json"),
            r#"{"spec":"api.json","targets":[]}"#,
        )
        .unwrap();
    }
    root
}

fn run(root: &Path, args: &[&str], expected: i32) -> Value {
    let result = Command::new(env!("CARGO_BIN_EXE_suspect"))
        .current_dir(root)
        .args(args)
        .args(["--format", "json"])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(expected), "{result:?}");
    serde_json::from_slice(&result.stdout).unwrap()
}

#[test]
fn external_only_request_tightening_has_the_same_location_and_impact_across_surfaces() {
    let before = "type: object\nproperties: {amount: {type: number}, currency: {type: string}}\nrequired: [amount]\n";
    let after = before.replace("[amount]", "[amount, currency]");
    let root = revisions(true, before, &after);
    let root = root.path();
    let gates = run(
        root,
        &["diff", "breaking", "before/api.json", "after/api.json"],
        1,
    );
    let sdk = run(
        root,
        &["diff", "sdk", "before/sdk.json", "after/sdk.json"],
        1,
    );
    let release = run(
        root,
        &["release", "plan", "before/api.json", "after/api.json"],
        0,
    );
    let live = Arc::new(WorkspaceBuilder::new().build().unwrap());
    let entry = Uri::from_path(&root.join("after/api.json")).unwrap();
    let editor = commands::compare_revisions(&root.join("before/api.json"), &live, &entry).unwrap();
    assert_eq!(editor.len(), 1, "{editor:?}");
    assert_eq!(gates.as_array().unwrap().len(), 1);
    assert_eq!(editor[0].range.start.line, 2);
    assert!(editor[0].uri.ends_with("/after/order.yaml"));
    assert_eq!(gates[0]["line"], 3);
    assert!(Path::new(gates[0]["file"].as_str().unwrap()).ends_with("after/order.yaml"));
    assert!(gates[0]["message"].as_str().unwrap().contains("currency"));
    assert_eq!(gates[0]["impact"], sdk["wire"][0]["impact"]);
    assert_eq!(gates[0]["message"], editor[0].message);
    assert_eq!(release["breaks"], gates);
    assert_eq!(release["semver"], "major");
}

#[test]
fn old_requests_must_fit_new_inputs_but_new_responses_must_fit_old_outputs() {
    let narrow = "type: string\nenum: [created]\n";
    let wide = "type: string\nenum: [created, accepted]\n";
    for (request, before, after, breaks) in [
        (true, narrow, wide, false),
        (true, wide, narrow, true),
        (false, narrow, wide, true),
        (false, wide, narrow, false),
    ] {
        let root = revisions(request, before, after);
        let findings = breaking::break_findings(
            &root.path().join("before/api.json"),
            &root.path().join("after/api.json"),
        )
        .unwrap();
        assert_eq!(!findings.is_empty(), breaks, "{findings:?}");
        if breaks {
            assert!(findings[0].message.contains("accepted"));
            assert_eq!(findings[0].impact, Impact::PotentiallyBreaking);
        }
    }
}

#[test]
fn split_sdk_fixture_uses_the_referenced_request_declaration() {
    let fixtures =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../suspect-codegen/tests/fixtures/m2");
    let entry = fixtures.join("split.openapi.yaml");
    let root = tempfile::tempdir().unwrap();
    let baseline = root.path().join("split.openapi.yaml");
    fs::copy(&entry, &baseline).unwrap();
    let resource = fs::read_to_string(fixtures.join("split-resources.yaml")).unwrap();
    fs::write(
        root.path().join("split-resources.yaml"),
        resource.replace("required: true", "required: false"),
    )
    .unwrap();
    let (findings, wire) = breaking::compare_revisions(&baseline, &entry).unwrap();
    assert_eq!(wire.len(), 1, "{wire:?}");
    assert_eq!(wire[0].code, "wire-requiredness-changed");
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].impact, Impact::Breaking);
    assert!(findings[0].file.ends_with("split-resources.yaml"));
    assert!(
        breaking::break_findings(&entry, &baseline)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn unresolved_references_and_incomplete_proofs_are_not_clean() {
    let root = revisions(
        true,
        "type: string\npattern: a\n",
        "type: string\npattern: b\n",
    );
    let old = root.path().join("before/api.json");
    let new = root.path().join("after/api.json");
    let findings = breaking::break_findings(&old, &new).unwrap();
    assert!(
        findings
            .iter()
            .any(|finding| finding.impact == Impact::Unknown),
        "{findings:?}"
    );
    fs::remove_file(root.path().join("before/order.yaml")).unwrap();
    let findings = breaking::break_findings(&old, &new).unwrap();
    assert!(
        findings
            .iter()
            .any(|finding| finding.impact == Impact::Unknown),
        "{findings:?}"
    );
}

#[test]
fn component_use_not_storage_location_determines_direction() {
    let root = tempfile::tempdir().unwrap();
    let old = root.path().join("old.json");
    let new = root.path().join("new.json");
    let spec = json!({"openapi":"3.1.0","info":{"title":"Orders","version":"1"},
      "paths":{"/orders":{"get":{"operationId":"getOrder","responses":{"200":{
        "description":"OK", "content":{"application/json":{"schema":{"$ref":"#/components/schemas/Order"}}}
      }}}}},
      "components":{"schemas":{"Order":{"type":"integer","minimum":0}}}});
    fs::write(&old, spec.to_string()).unwrap();
    let mut narrowed = spec;
    narrowed["components"]["schemas"]["Order"]["minimum"] = json!(5);
    fs::write(&new, narrowed.to_string()).unwrap();
    assert!(breaking::break_findings(&old, &new).unwrap().is_empty());
    assert!(!breaking::break_findings(&new, &old).unwrap().is_empty());
}
