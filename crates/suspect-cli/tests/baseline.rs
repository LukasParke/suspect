//! Git comparison snapshots and findings baselines: `check --write-baseline`, `--baseline` and
//! `check.baseline`. A baselined finding is keyed by code, document and
//! JSON pointer, so moving it keeps it baselined and renaming its path
//! does not.

use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

const SPEC: &str = "openapi: 3.1.0
info: {title: T, version: '1'}
paths:
  /pets:
    get:
      responses: {'200': {description: ok}}
  /pets/{petId}:
    get:
      responses: {'200': {description: ok}}
";

fn suspect(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_suspect"))
        .current_dir(cwd)
        .args(args)
        .env_remove("SUSPECT_LINT_MIN_SEVERITY")
        .env_remove("SUSPECT_GIT_BASE")
        .output()
        .expect("run suspect")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(root)
        .args(["-c", "core.autocrlf=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr(&output));
    stdout(&output).trim().to_owned()
}

fn git_tree(root: &Path) -> String {
    git(root, &["init", "-q"]);
    git(root, &["add", "--force", "."]);
    git(root, &["write-tree"])
}

const ORDERS: &str = r#"openapi: 3.1.0
info: {title: Orders, version: '1'}
paths:
  /orders:
    post:
      operationId: createOrder
      requestBody:
        required: true
        content:
          application/json:
            schema: {$ref: '../models/order.yaml'}
            example: {$ref: 'not-a-dependency.yaml'}
      responses:
        '201': {description: Created}
"#;

#[test]
fn git_baselines_are_isolated_recursive_and_cleaned_on_drop() {
    use suspect_cli::baseline::materialize;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir(root.join("api")).unwrap();
    std::fs::create_dir(root.join("models")).unwrap();
    let entry = root.join("api/openapi.yaml");
    let flow = root.join("flows.yaml");
    let model = root.join("models/order.yaml");
    let fields = root.join("models/order fields.json");
    let original = r#"{"type":"object","properties":{"amount":{"type":"integer"},"currency":{"type":"string"},"previous":{"$ref":"order.yaml"}},"required":["amount"]}"#;
    std::fs::write(&entry, ORDERS).unwrap();
    std::fs::write(&flow, "arazzo: 1.1.0\ninfo: {title: T, version: '1'}\nsourceDescriptions: [{name: orders, url: api/openapi.yaml, type: openapi}]\nworkflows: []\n").unwrap();
    std::fs::write(&model, "$ref: 'order%20fields.json'\n").unwrap();
    std::fs::write(&fields, original).unwrap();
    std::fs::write(root.join("unrelated.yaml"), "unrelated").unwrap();
    let tree = git_tree(root);
    let sentinel = entry.with_extension("yaml.suspect-baseline");
    std::fs::write(&sentinel, "do not overwrite").unwrap();
    std::fs::write(
        &fields,
        original.replace("[\"amount\"]", "[\"amount\",\"currency\"]"),
    )
    .unwrap();

    let first = materialize(&tree, &flow).unwrap();
    let snapshot = first.root().to_owned();
    let second = materialize(&tree, &entry).unwrap();
    assert_ne!(second.root(), first.root());
    assert_eq!(
        second.strip_prefix(second.root()).unwrap(),
        Path::new("api/openapi.yaml")
    );
    assert_eq!(
        std::fs::read_to_string(snapshot.join("models/order fields.json")).unwrap(),
        original
    );
    assert!(!snapshot.join("unrelated.yaml").exists());
    drop(first);
    assert!(!snapshot.exists());
    assert!(second.exists());
    let output = suspect(
        root,
        &[
            "diff",
            "breaking",
            "--current",
            "api/openapi.yaml",
            "--baseline",
            &tree,
        ],
    );
    assert_eq!(
        output.status.code(),
        Some(1),
        "{} {}",
        stdout(&output),
        stderr(&output)
    );
    assert!(stdout(&output).contains("currency"), "{}", stdout(&output));
    std::fs::write(
        root.join(".suspect.yaml"),
        format!("diff:\n  baseline: '{tree}'\n"),
    )
    .unwrap();
    let configured = suspect(root, &["diff", "breaking", "--current", "api/openapi.yaml"]);
    assert_eq!(configured.status.code(), Some(1), "{}", stderr(&configured));
    assert_eq!(stdout(&configured), stdout(&output));
    assert_eq!(
        std::fs::read_to_string(&sentinel).unwrap(),
        "do not overwrite"
    );
}

#[test]
fn related_files_use_the_pinned_tree_without_staging_or_compiling_them() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let entry = root.join("api.yaml");
    let manifest = root.join("suspect.project.json");
    let old = br#"{"$ref":"missing.json","version":1}"#;
    std::fs::write(&entry, SPEC).unwrap();
    std::fs::write(&manifest, old).unwrap();
    std::fs::create_dir(root.join("removed")).unwrap();
    std::fs::write(root.join("removed/bytes"), [0xff, 0, 1]).unwrap();
    let tree = git_tree(root);
    let reference = "refs/tags/previous";
    git(root, &["update-ref", reference, &tree]);
    let snapshot = suspect_cli::baseline::materialize(reference, &entry).unwrap();
    std::fs::write(&manifest, "changed").unwrap();
    std::fs::remove_dir_all(root.join("removed")).unwrap();
    let added = root.join("new.json");
    std::fs::write(&added, "new").unwrap();
    let changed = git_tree(root);
    git(root, &["update-ref", reference, &changed]);
    assert_eq!(snapshot.related(&manifest).unwrap().unwrap(), old);
    assert_eq!(snapshot.related(&added).unwrap(), None);
    assert_eq!(
        snapshot
            .related(&root.join("removed/bytes"))
            .unwrap()
            .unwrap(),
        [0xff, 0, 1]
    );
    assert!(snapshot.related(&root.join("removed")).is_err());
    assert!(snapshot.related(&root.join("../outside.json")).is_err());
    assert!(!snapshot.root().join("suspect.project.json").exists());
    assert!(!snapshot.root().join("removed").exists());
}

#[test]
fn git_snapshots_resolve_schema_resource_names_without_requiring_physical_files() {
    for (first, second) in [("actual.yaml", "alias.yaml"), ("alias.yaml", "actual.yaml")] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let entry = root.join("api.yaml");
        let mut spec = ORDERS.replace("../models/order.yaml", first);
        spec.push_str(&format!(
            "components:\n  schemas:\n    Order: {{$ref: '{second}'}}\n"
        ));
        std::fs::write(&entry, spec).unwrap();
        std::fs::write(root.join("actual.yaml"), "$id: alias.yaml\ntype: string\n").unwrap();
        let tree = git_tree(root);
        let baseline = suspect_cli::baseline::materialize(&tree, &entry).unwrap();
        assert!(baseline.root().join("actual.yaml").is_file());
        assert!(!baseline.root().join("alias.yaml").exists());
    }
}

#[test]
fn missing_or_escaping_baseline_references_never_read_current_files() {
    use suspect_cli::baseline::{BaselineError, materialize};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let entry = root.join("api.yaml");
    std::fs::write(
        &entry,
        ORDERS.replace("../models/order.yaml", "current.yaml"),
    )
    .unwrap();
    let tree = git_tree(root);
    let current = root.join("current.yaml");
    std::fs::write(&current, "type: object\n").unwrap();
    assert!(matches!(
        materialize(&tree, &current),
        Err(BaselineError::MissingAtRef { .. })
    ));
    let error = materialize(&tree, &entry).unwrap_err();
    assert!(matches!(error, BaselineError::Invalid(_)), "{error}");
    assert!(error.to_string().contains("current.yaml"), "{error}");

    std::fs::write(&entry, ORDERS).unwrap();
    let tree = git_tree(root);
    let error = materialize(&tree, &entry).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("outside the baseline repository"),
        "{error}"
    );
}

#[cfg(unix)]
#[test]
fn symlinks_are_not_followed_in_the_baseline_tree() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let entry = root.join("api.yaml");
    std::fs::write(&entry, ORDERS.replace("../models/order.yaml", "link.yaml")).unwrap();
    std::fs::write(root.join("target.yaml"), "type: object\n").unwrap();
    std::fs::write(root.join("other.yaml"), SPEC).unwrap();
    std::fs::create_dir(root.join("configs")).unwrap();
    std::fs::write(root.join("configs/sdk.json"), "{}").unwrap();
    std::os::unix::fs::symlink("target.yaml", root.join("link.yaml")).unwrap();
    let tree = git_tree(root);
    let error = suspect_cli::baseline::materialize(&tree, &entry).unwrap_err();
    assert!(error.to_string().contains("not a regular file"), "{error}");
    let snapshot = suspect_cli::baseline::materialize(&tree, &root.join("other.yaml")).unwrap();
    assert!(snapshot.related(&root.join("link.yaml")).is_err());
    std::os::unix::fs::symlink("configs", root.join("alias")).unwrap();
    assert_eq!(
        snapshot.related(&root.join("alias/sdk.json")).unwrap(),
        None
    );
}

/// A project with the spec and a baseline written from it.
fn baselined() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("api.yaml"), SPEC).unwrap();
    let out = suspect(dir.path(), &["check", "api.yaml"]);
    assert_eq!(out.status.code(), Some(1), "the spec has an error");
    let out = suspect(
        dir.path(),
        &[
            "check",
            "api.yaml",
            "--write-baseline",
            ".suspect/baseline.json",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(stderr(&out).contains("finding(s) to .suspect/baseline.json"));
    dir
}

#[test]
fn a_written_baseline_hides_every_current_finding() {
    let dir = baselined();
    let text = std::fs::read_to_string(dir.path().join(".suspect/baseline.json")).unwrap();
    let file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file["version"], 1);
    assert_eq!(file["tool"], "suspect");
    let entries = file["findings"].as_array().unwrap();
    // Documents are relative to the baseline file.
    let undeclared = entries
        .iter()
        .find(|e| e["code"] == "oas-path-param-not-declared")
        .expect("the error is recorded");
    assert_eq!(undeclared["document"], "../api.yaml");
    assert_eq!(undeclared["pointer"], "/paths/~1pets~1{petId}");
    assert_eq!(undeclared["count"], 1);
    // Sorted by document, pointer, code.
    let keys: Vec<(String, String, String)> = entries
        .iter()
        .map(|e| {
            (
                e["document"].as_str().unwrap().to_owned(),
                e["pointer"].as_str().unwrap().to_owned(),
                e["code"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted);
    assert!(text.ends_with('\n'));

    let out = suspect(
        dir.path(),
        &["check", "api.yaml", "--baseline", ".suspect/baseline.json"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
    assert_eq!(stdout(&out), "");
    assert!(
        stderr(&out).contains("baselined finding(s) hidden"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn a_new_finding_fails_and_is_the_only_one_shown() {
    let dir = baselined();
    std::fs::write(
        dir.path().join("api.yaml"),
        format!("{SPEC}  /owners/{{ownerId}}:\n    get:\n      operationId: getOwner\n      responses: {{'200': {{description: ok}}}}\n"),
    )
    .unwrap();
    let out = suspect(
        dir.path(),
        &[
            "check",
            "api.yaml",
            "--baseline",
            ".suspect/baseline.json",
            "--format",
            "json",
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    let findings = report["findings"].as_array().unwrap();
    assert!(!findings.is_empty());
    for f in findings {
        assert!(
            f["pointer"]
                .as_str()
                .unwrap()
                .starts_with("/paths/~1owners~1{ownerId}"),
            "only the new path's findings: {f}"
        );
    }
    assert!(report["baselined"].as_u64().unwrap() > 0);
}

#[test]
fn moving_an_operation_keeps_it_baselined_and_renaming_its_path_does_not() {
    let dir = baselined();
    // The two path items swap places, and every line moves.
    let moved = "openapi: 3.1.0\ninfo: {title: T, version: '1'}\n\npaths:\n  /pets/{petId}:\n    get:\n      responses: {'200': {description: ok}}\n\n  /pets:\n    get:\n      responses: {'200': {description: ok}}\n";
    std::fs::write(dir.path().join("api.yaml"), moved).unwrap();
    let out = suspect(
        dir.path(),
        &["check", "api.yaml", "--baseline", ".suspect/baseline.json"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
    assert_eq!(stdout(&out), "");

    let renamed = moved.replace("/pets/{petId}", "/animals/{petId}");
    std::fs::write(dir.path().join("api.yaml"), renamed).unwrap();
    let out = suspect(
        dir.path(),
        &["check", "api.yaml", "--baseline", ".suspect/baseline.json"],
    );
    assert_eq!(out.status.code(), Some(1));
    let shown = stdout(&out);
    assert!(shown.contains("oas-path-param-not-declared"), "{shown}");
    assert!(
        !shown.contains("/pets`"),
        "the unchanged path stays hidden: {shown}"
    );
}

#[test]
fn check_baseline_in_settings_applies_to_check_validate_lint_and_ci() {
    let dir = baselined();
    std::fs::write(
        dir.path().join(".suspect.yaml"),
        "check:\n  baseline: .suspect/baseline.json\n",
    )
    .unwrap();
    for command in ["check", "validate", "lint"] {
        let out = suspect(dir.path(), &[command, "api.yaml"]);
        assert_eq!(out.status.code(), Some(0), "{command}: {}", stdout(&out));
    }
    std::fs::write(
        dir.path().join("suspect.project.json"),
        r#"{"version": 1, "name": "p", "entry": "api.yaml"}"#,
    )
    .unwrap();
    let out = suspect(
        dir.path(),
        &["ci", ".", "--stage", "check", "--format", "json"],
    );
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    let stage = &report["projects"][0]["stages"][0];
    assert_eq!(stage["passed"], true, "{stage}");
    assert!(
        stage["summary"].as_str().unwrap().contains("baselined"),
        "{stage}"
    );
}

#[test]
fn sarif_marks_baseline_state_and_fingerprints() {
    let dir = baselined();
    std::fs::write(
        dir.path().join("api.yaml"),
        SPEC.replace("/pets:\n", "/cats:\n"),
    )
    .unwrap();
    let out = suspect(
        dir.path(),
        &[
            "check",
            "api.yaml",
            "--baseline",
            ".suspect/baseline.json",
            "--format",
            "sarif",
        ],
    );
    let log: Value = serde_json::from_slice(&out.stdout).unwrap();
    let results = log["runs"][0]["results"].as_array().unwrap();
    let state = |s: &str| results.iter().filter(|r| r["baselineState"] == s).count();
    assert!(state("unchanged") > 0, "{log}");
    assert!(state("new") > 0, "{log}");
    assert_eq!(state("unchanged") + state("new"), results.len());
    let fingerprints: std::collections::HashSet<&str> = results
        .iter()
        .map(|r| r["partialFingerprints"]["suspect/v1"].as_str().unwrap())
        .collect();
    assert!(fingerprints.iter().all(|f| f.len() == 64));
}

#[test]
fn an_unreadable_or_malformed_baseline_exits_2() {
    let dir = baselined();
    let out = suspect(
        dir.path(),
        &["check", "api.yaml", "--baseline", "missing.json"],
    );
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("cannot read baseline"),
        "{}",
        stderr(&out)
    );
    std::fs::write(dir.path().join("bad.json"), "[1, 2]").unwrap();
    let out = suspect(dir.path(), &["check", "api.yaml", "--baseline", "bad.json"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("is not a suspect findings baseline"),
        "{}",
        stderr(&out)
    );
    assert_eq!(
        suspect(
            dir.path(),
            &[
                "check",
                "api.yaml",
                "--baseline",
                "a.json",
                "--write-baseline",
                "b.json"
            ]
        )
        .status
        .code(),
        Some(2),
        "the two flags conflict"
    );
}
