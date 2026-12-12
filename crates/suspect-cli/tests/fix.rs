//! End-to-end source preservation and safety checks for `suspect fix`.

use std::fs;
use std::path::Path;
use std::process::Command;

const SPEC: &str = "openapi: 3.1.0
info: {title: 'Pets', version: '1'}
paths:
    /pets:
        get: # café 🐈
            # responses are kept
            responses:
                '200':
                    content: {}
";

fn run(root: &Path, arguments: &[&str], expected: i32) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_suspect"))
        .current_dir(root)
        .args(arguments)
        .env_remove("SUSPECT_LINT_MIN_SEVERITY")
        .env_remove("SUSPECT_LINT_RULESET")
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        output.status.code(),
        Some(expected),
        "{arguments:?}: {text}"
    );
    text
}

#[test]
fn preview_then_explicit_write_preserves_original_bytes_and_is_idempotent() {
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path();
    let input = root.join("api.yaml");
    let original = format!("\u{feff}{}", SPEC.trim_end().replace('\n', "\r\n"));
    fs::write(&input, &original).unwrap();
    let preview = run(root, &["fix", "api.yaml"], 1);
    assert!(preview.contains("operationId: getPets"), "{preview}");
    assert!(preview.contains("description: 200 response"), "{preview}");
    assert!(preview.contains("--write"));
    assert_eq!(fs::read_to_string(&input).unwrap(), original);
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);

    run(root, &["fix", "api.yaml", "--write"], 0);
    let expected = original
        .replace(
            "            #",
            "            operationId: getPets\r\n            #",
        )
        .replace(
            "                    content",
            "                    description: 200 response\r\n                    content",
        );
    assert_eq!(fs::read_to_string(&input).unwrap(), expected);
    run(root, &["check", "api.yaml"], 0);
    let clean = run(root, &["fix", "api.yaml", "--write"], 0);
    assert!(clean.contains("no automatic fixes"), "{clean}");
    assert_eq!(fs::read_to_string(&input).unwrap(), expected);
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
}

#[test]
fn compact_json_and_flow_mappings_are_not_reserialized() {
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path();
    let input = root.join("api.json");
    let original = r#"{"openapi":"3.1.0","info":{"title":"T","version":"1"},"paths":{"/pets":{"get":{"responses":{"200":{}}}}}}"#;
    fs::write(&input, original).unwrap();
    run(root, &["fix", "api.json", "--write"], 0);
    assert_eq!(
        fs::read_to_string(input).unwrap(),
        original
            .replace(r#""responses""#, r#""operationId": "getPets","responses""#)
            .replace("{}", r#"{"description": "200 response"}"#)
    );

    let input = root.join("flow.yaml");
    let flow = "openapi: 3.1.0\ninfo: {title: T, version: '1'}\npaths:\n  /pets:\n    get: { responses: { '200': {} } } # keep\n";
    fs::write(&input, flow).unwrap();
    run(root, &["fix", "flow.yaml", "--write"], 0);
    assert_eq!(
        fs::read_to_string(input).unwrap(),
        flow.replace("responses:", r#""operationId": "getPets", responses:"#)
            .replace("{}", r#"{"description": "200 response"}"#)
    );
}

#[test]
fn collisions_refuse_the_entire_batch_even_when_the_error_is_disabled() {
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path();
    let input = root.join("api.yaml");
    let original = format!(
        "{SPEC}    /another:\n        get:\n            operationId: getPets\n            responses: {{'200': {{ description: ok }} }}\n"
    );
    fs::write(&input, &original).unwrap();
    fs::write(
        root.join(".suspect.yaml"),
        "lint:\n  rules:\n    oas-duplicate-operation-id: off\n",
    )
    .unwrap();
    let refused = run(root, &["fix", "api.yaml", "--write"], 2);
    assert!(refused.contains("duplicate operationId"), "{refused}");
    assert_eq!(fs::read_to_string(input).unwrap(), original);
}

#[test]
fn respects_baseline_and_inline_suppressions_without_fabricating_metadata() {
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path();
    let input = root.join("api.yaml");
    let original = format!("# suspect-disable-file oas-operation-missing-operationId\n{SPEC}");
    fs::write(&input, &original).unwrap();
    run(
        root,
        &["check", "api.yaml", "--write-baseline", "base.json"],
        0,
    );
    let config = root.join(".suspect.yaml");
    fs::write(&config, "check:\n  baseline: base.json\n").unwrap();
    run(root, &["fix", "api.yaml", "--write"], 0);
    assert_eq!(fs::read_to_string(&input).unwrap(), original);
    fs::remove_file(config).unwrap();
    run(root, &["fix", "api.yaml", "--write"], 0);
    assert_eq!(
        fs::read_to_string(input).unwrap(),
        original.replace(
            "content: {}",
            "description: 200 response\n                    content: {}"
        )
    );
}

#[test]
fn validates_the_reference_snapshot_but_never_writes_other_documents() {
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path();
    let input = root.join("api.yaml");
    let original = SPEC.replace("content: {}", "$ref: './reply.yaml'");
    let external = root.join("reply.yaml");
    fs::write(&input, &original).unwrap();
    fs::write(&external, "content: {}\n").unwrap();
    let report = run(root, &["fix", "api.yaml", "--write"], 1);
    assert!(report.contains("suspect check"), "{report}");
    assert_eq!(fs::read_to_string(external).unwrap(), "content: {}\n");
    assert_eq!(
        fs::read_to_string(input).unwrap(),
        original.replace(
            "            #",
            "            operationId: getPets\n            #"
        )
    );
}

#[test]
fn leaves_shared_yaml_anchors_untouched() {
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path();
    let input = root.join("api.yaml");
    let original = format!(
        "{}x-shared: *operation\n",
        SPEC.replace("get: #", "get: &operation #")
    );
    fs::write(&input, &original).unwrap();
    run(root, &["fix", "api.yaml", "--write"], 1);
    assert_eq!(fs::read_to_string(input).unwrap(), original);
}

#[test]
fn refuses_new_findings_from_the_project_ruleset() {
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path();
    let input = root.join("api.yaml");
    fs::write(&input, SPEC).unwrap();
    fs::write(root.join(".suspect.yaml"), "lint:\n  ruleset: rules.yaml\n").unwrap();
    fs::write(
        root.join("rules.yaml"),
        r#"rules:
  org-id-prefix:
    severity: error
    given: "$.paths[*][*].operationId"
    then:
      function: pattern
      functionOptions:
        match: "^org"
"#,
    )
    .unwrap();
    let report = run(root, &["fix", "api.yaml", "--write"], 2);
    assert!(report.contains("org-id-prefix"), "{report}");
    assert_eq!(fs::read_to_string(input).unwrap(), SPEC);
}

#[test]
fn refuses_malformed_input_without_writing_anything() {
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path();
    let input = root.join("api.yaml");
    let original = format!("{SPEC}bad: [1, 2\n  bad: : :\n");
    fs::write(&input, &original).unwrap();
    let report = run(root, &["fix", "api.yaml", "--write"], 2);
    assert!(report.contains("syntax"), "{report}");
    assert_eq!(fs::read_to_string(input).unwrap(), original);
}

#[cfg(unix)]
#[test]
fn does_not_replace_a_symlink_or_write_to_its_target() {
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path();
    let target = root.join("real.yaml");
    let link = root.join("link.yaml");
    fs::write(&target, SPEC).unwrap();
    std::os::unix::fs::symlink(&target, &link).unwrap();
    run(root, &["fix", "link.yaml", "--write"], 2);
    assert!(link.is_symlink());
    assert_eq!(fs::read_to_string(target).unwrap(), SPEC);
}
