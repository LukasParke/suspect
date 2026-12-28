use super::*;
use crate::commands::publish::release_from_value;

fn rendered(targets: &str) -> String {
    let value = serde_json::from_str::<serde_json::Value>(&format!(
        r#"{{"version": "1.4.0", "targets": [{targets}]}}"#
    ))
    .unwrap();
    let manifest = release_from_value(&value, ".".into()).unwrap();
    let order = publish_order(&manifest);
    render(&manifest, "suspect.project.json", &order, "release.yml")
}

const EVERY: &str = r#"
    {"backend": "typescript", "directory": "sdk/ts", "package": "@acme/sdk"},
    {"backend": "python", "directory": "sdk/py", "package": "acme-sdk"},
    {"backend": "rust", "directory": "sdk/rust", "package": "acme-sdk"},
    {"backend": "ruby", "directory": "sdk/ruby", "package": "acme_sdk"},
    {"backend": "csharp", "directory": "sdk/csharp", "package": "Acme.Sdk"},
    {"backend": "dart", "directory": "sdk/dart", "package": "acme_sdk"},
    {"backend": "java", "directory": "sdk/java", "package": "com.acme:sdk"},
    {"backend": "kotlin", "directory": "sdk/kotlin", "package": "com.acme:sdk-kotlin"},
    {"backend": "terraform", "directory": "sdk/terraform", "package": "acme/acme", "publish": "goreleaser release --clean", "secrets": ["GPG_PRIVATE_KEY"], "depends_on": ["go"]},
    {"backend": "go", "directory": "sdk/go", "package": "github.com/acme/sdk/sdk/go"}
"#;

fn document(targets: &str) -> serde_json::Value {
    let text = rendered(targets);
    crate::commands::structured::parse("release.yml".as_ref(), text.as_bytes())
        .unwrap_or_else(|e| panic!("{e}\n{text}"))
}

#[test]
fn every_registry_gets_valid_jobs_with_pinned_actions() {
    let workflow = document(EVERY);
    assert_eq!(
        workflow["permissions"],
        serde_json::json!({}),
        "no job has a right that it doesn't ask for"
    );
    let jobs = workflow["jobs"].as_object().unwrap();
    for (name, job) in jobs {
        assert!(job["permissions"].is_object(), "{name}");
        for step in job["steps"].as_array().unwrap() {
            let Some(uses) = step["uses"].as_str() else {
                assert!(!step["run"].as_str().unwrap().is_empty(), "{name}");
                continue;
            };
            let (action, revision) = uses.split_once('@').unwrap();
            assert!(
                action.starts_with("LukasParke/suspect/")
                    || (revision.len() == 40 && revision.chars().all(|c| c.is_ascii_hexdigit())),
                "{name}: {uses} isn't pinned"
            );
        }
    }
    // The last job waits for all packages.
    assert_eq!(jobs["release"]["needs"].as_array().unwrap().len(), 10);
}

#[test]
fn trusted_publishing_needs_no_secret_and_the_build_has_no_rights() {
    let workflow = document(EVERY);
    let jobs = &workflow["jobs"];
    for backend in ["typescript", "python", "rust", "ruby", "csharp", "dart"] {
        let publish = &jobs[format!("publish-{backend}")];
        assert_eq!(publish["permissions"]["id-token"], "write", "{backend}");
        assert_eq!(publish["environment"], "release");
        assert!(!publish.to_string().contains("secrets."), "{publish}");
        let build = &jobs[format!("build-{backend}")];
        assert_eq!(
            build["permissions"],
            serde_json::json!({"contents": "read"}),
            "{backend}"
        );
    }
    // These publish jobs have the files only, not the package's code.
    for backend in ["typescript", "python", "ruby", "csharp"] {
        let publish = jobs[format!("publish-{backend}")].to_string();
        assert!(!publish.contains("actions/checkout"), "{publish}");
        assert!(publish.contains("actions/download-artifact"), "{publish}");
    }
    assert!(
        jobs["publish-java"]
            .to_string()
            .contains("secrets.MAVEN_GPG_KEY")
    );
}

#[test]
fn the_same_workflow_serves_every_version() {
    let text = rendered(EVERY);
    assert!(text.contains(r#"tags: ["v*"]"#), "{text}");
    assert!(!text.contains("1.4.0"), "{text}");
    assert!(text.contains(r#"--tag "$GITHUB_REF_NAME""#), "{text}");
}

#[test]
fn a_custom_command_runs_as_written_after_what_it_depends_on() {
    let workflow = document(EVERY);
    let job = &workflow["jobs"]["publish-terraform"];
    assert_eq!(job["needs"], serde_json::json!(["check", "publish-go"]));
    let step = job["steps"].as_array().unwrap().last().unwrap();
    assert!(
        rendered(EVERY).contains("        run: |\n          goreleaser release --clean\n"),
        "{step}"
    );
    assert_eq!(step["working-directory"], "sdk/terraform");
    assert_eq!(
        step["env"]["GPG_PRIVATE_KEY"],
        "${{ secrets.GPG_PRIVATE_KEY }}"
    );
    assert!(workflow["jobs"]["build-terraform"].is_null());
}

#[test]
fn a_go_module_in_a_directory_gets_its_own_tag() {
    let workflow = document(EVERY);
    let job = &workflow["jobs"]["publish-go"];
    assert_eq!(job["permissions"]["contents"], "write");
    let step = job["steps"].as_array().unwrap().last().unwrap();
    assert_eq!(step["working-directory"], "sdk/go");
    assert!(
        step["run"]
            .as_str()
            .unwrap()
            .contains("$(git rev-parse --show-prefix)v$VERSION")
    );
}
