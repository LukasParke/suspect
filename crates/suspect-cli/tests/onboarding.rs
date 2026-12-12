//! The first-run experience must work without a checkout, a server or credentials.

use std::fs;
use std::path::Path;
use std::process::Command;

const SPEC: &str = "openapi: 3.1.0
info: {title: Inventory, version: '1.0.0'}
paths:
  /inventory:
    get:
      operationId: listInventory
      responses:
        '200':
          description: List inventory
          content:
            application/json:
              schema: { $ref: './items.yaml' }
";

fn run(dir: &Path, args: &[&str], code: i32) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_suspect"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    let log = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.status.code(), Some(code), "{args:?}\n{log}");
    log
}

fn setup(root: &Path) {
    fs::write(root.join("store API.yaml"), SPEC).unwrap();
    fs::write(
        root.join("items.yaml"),
        "type: array\nitems: { type: string }\n",
    )
    .unwrap();
}

#[test]
fn demo_runs_offline_and_exports_working_examples_only_on_confirmation() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let log = run(root, &["demo"], 0);
    assert_eq!(log.matches("PASS").count(), 2, "{log}");
    assert!(
        log.contains("FAIL (expected)") && log.contains("name"),
        "{log}"
    );
    assert_eq!(root.read_dir().unwrap().count(), 0);
    run(root, &["demo", "-o", "petstore"], 0);
    let project = root.join("petstore");
    assert!(!project.exists());
    run(root, &["demo", "-o", "petstore", "--yes"], 0);
    assert!(project.join("flows.arazzo.yaml").is_file());
    run(
        &project,
        &["init", "--from", "petstore.openapi.yaml", "--yes"],
        0,
    );
    run(&project, &["project", "check"], 0);
    run(&project, &["project", "build", "--skip-tests"], 0);
    fs::write(project.join("flows.arazzo.yaml"), "my test").unwrap();
    run(root, &["demo", "-o", "petstore", "--yes"], 2);
    assert_eq!(
        fs::read_to_string(project.join("flows.arazzo.yaml")).unwrap(),
        "my test"
    );
}

#[test]
fn init_compiles_a_multifile_spec_and_preserves_relative_references() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join(".git")).unwrap();
    let project = root.join("service");
    fs::create_dir(&project).unwrap();
    setup(&project);
    let preview = run(
        root,
        &[
            "init",
            "--from",
            "service/store API.yaml",
            "--github-actions",
            "--mock",
        ],
        0,
    );
    assert!(preview.contains("Preview only") && preview.contains("Local mock"));
    assert_eq!(project.read_dir().unwrap().count(), 2);
    assert!(!root.join(".github").exists());
    let args = [
        "init",
        "--from",
        "service/store API.yaml",
        "--yes",
        "--github-actions",
        "--port",
        "9123",
    ];
    run(root, &args, 0);
    assert!(root.join(".github/workflows/suspect.yml").is_file());
    assert!(project.join(".suspect.yaml").is_file());
    let manifest =
        suspect_cli::commands::project::parse_manifest(&project.join("suspect.project.json"))
            .unwrap();
    assert_eq!(manifest.entry, project.join("store API.yaml"));
    assert_eq!(
        manifest.tests.unwrap().base_url.as_deref(),
        Some("http://127.0.0.1:9123")
    );
    assert!(
        fs::read_to_string(project.join("suspect-api.html"))
            .unwrap()
            .contains("listInventory")
    );
    let suite = fs::read_to_string(project.join("tests/suspect.arazzo.yaml")).unwrap();
    assert!(
        suite.contains("../store%20API.yaml") && suite.contains("listInventory"),
        "{suite}"
    );
    assert!(run(root, &args, 0).contains("keep"));
    run(&project, &["project", "check"], 0);
    run(&project, &["project", "build", "--skip-tests"], 0);
    run(
        root,
        &["ci", "--build", "--stage", "check", "--skip-tests"],
        0,
    );
    assert_eq!(
        fs::read_to_string(project.join("store API.yaml")).unwrap(),
        SPEC
    );
}

#[test]
fn a_conflict_cannot_leave_a_half_created_project() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    setup(root);
    fs::write(root.join("suspect-api.html"), "existing docs").unwrap();
    let log = run(root, &["init", "--from", "store API.yaml", "--yes"], 2);
    assert!(
        log.contains("CONFLICT") && log.contains("suspect-api.html"),
        "{log}"
    );
    assert_eq!(root.read_dir().unwrap().count(), 3);
    assert_eq!(
        fs::read_to_string(root.join("suspect-api.html")).unwrap(),
        "existing docs"
    );
}

#[test]
fn existing_settings_apply_and_checks_block_invalid_setup() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let settings = "gateway:\n  port: 9131\n";
    fs::write(root.join(".suspect.yaml"), settings).unwrap();
    fs::write(root.join("store API.yaml"), SPEC).unwrap();
    let args = ["init", "--from", "store API.yaml", "--yes"];
    let failure = run(root, &args, 1);
    assert!(
        failure.contains("No files written") && !failure.contains("suspect fix"),
        "{failure}"
    );
    assert_eq!(root.read_dir().unwrap().count(), 2);
    setup(root);
    fs::write(
        root.join("store API.yaml"),
        SPEC.replace("      operationId: listInventory\n", ""),
    )
    .unwrap();
    let success = run(root, &args, 0);
    assert!(
        success.contains("suspect fix 'store API.yaml'"),
        "{success}"
    );
    assert!(success.contains("http://127.0.0.1:9131"), "{success}");
    assert!(!root.join(".github").exists());
    assert_eq!(
        fs::read_to_string(root.join(".suspect.yaml")).unwrap(),
        settings
    );
}

#[test]
fn standalone_write_operations_get_a_runnable_step() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(
        root.join("api.yaml"),
        "openapi: 3.1.0
info: {title: Session, version: '1.0'}
paths:
  /session:
    delete:
      operationId: signOut
      responses:
        '204': {description: Signed out}
",
    )
    .unwrap();
    run(root, &["init", "--from", "api.yaml", "--yes"], 0);
    let suite = fs::read_to_string(root.join("tests/suspect.arazzo.yaml")).unwrap();
    assert!(suite.contains("signOut"), "{suite}");
}

#[cfg(unix)]
#[test]
fn setup_never_follows_existing_output_symlinks() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    setup(root);
    let other = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(other.path(), root.join("tests")).unwrap();
    run(root, &["init", "--from", "store API.yaml", "--yes"], 2);
    assert_eq!(other.path().read_dir().unwrap().count(), 0);
    assert!(!root.join("suspect.project.json").exists());
}
