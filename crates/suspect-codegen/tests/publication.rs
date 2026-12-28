//! Packages are private until the application says how they are published.
use std::sync::Arc;

use suspect_codegen::OutFile;
use suspect_codegen::backend::{Backend, GenerationOptions, TargetConfig, generate_with_options};
use suspect_codegen::publication::Publication;
use suspect_ir::contract::Contract;
use suspect_ref::WorkspaceBuilder;
use suspect_source::Uri;

const SPEC: &str = r#"{"openapi":"3.1.0","info":{"title":"Widgets","version":"1"},
"servers":[{"url":"https://widgets.example"}],"paths":{"/w":{"get":{"operationId":"getW",
"responses":{"200":{"description":"ok","content":{"application/json":{"schema":{"type":"string"}}}}}}}}}"#;

fn about() -> Publication {
    Publication {
        description: "Widgets & \"more\" for $5".into(),
        license: "MIT".into(),
        authors: vec!["Ada O'Neil <ada@example.com>".into(), "Example".into()],
        repository: "https://github.com/example/widgets".into(),
        repositories: [(
            "python-http".to_owned(),
            "https://github.com/example/widgets-python/".to_owned(),
        )]
        .into(),
        homepage: Some("https://widgets.example".into()),
        keywords: vec!["widgets".into(), "api".into()],
    }
}

fn package(backend: Backend, publication: Option<Publication>) -> Result<Vec<OutFile>, String> {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("openapi.json");
    std::fs::write(&path, SPEC).unwrap();
    let workspace = Arc::new(WorkspaceBuilder::new().root(root.path()).build().unwrap());
    let contract =
        Arc::new(Contract::from_workspace(&workspace, &Uri::from_path(&path).unwrap()).unwrap());
    let operations: Vec<_> = contract
        .operations()
        .map(|operation| operation.source().clone())
        .collect();
    let (package_name, import_name) = match backend.name() {
        "java-http" | "kotlin-http" => ("com.example:widgets", Some("com.example.widgets")),
        "go-http" => ("example.com/widgets", None),
        "php-http" => ("example/widgets", Some("Example\\Widgets")),
        "ruby-http" | "csharp-http" => ("widgets", Some("Widgets")),
        "swift-http" => ("Widgets", None),
        _ => ("widgets", None),
    };
    generate_with_options(
        contract,
        &operations,
        &TargetConfig {
            backend,
            package_name: package_name.into(),
            package_version: "1.0.0".into(),
            import_name: import_name.map(Into::into),
        },
        &GenerationOptions {
            publication,
            ..Default::default()
        },
    )
    .map_err(|errors| errors[0].message.clone())
}

fn manifest(files: &[OutFile], name: &str) -> String {
    files
        .iter()
        .find(|file| file.path.matches('/').count() == 1 && file.path.ends_with(name))
        .unwrap_or_else(|| panic!("{name}"))
        .content
        .clone()
}

/// Profile, manifest, what keeps the package private, and what it says when
/// it's published.
const MANIFESTS: &[(&str, &str, &str, &[&str])] = &[
    (
        "typescript-http",
        "package.json",
        "\"private\": true",
        &[
            "\"license\": \"MIT\"",
            "git+https://github.com/example/widgets.git",
            "\"access\": \"public\"",
        ],
    ),
    (
        "python-http",
        "pyproject.toml",
        "Private :: Do Not Upload",
        &[
            "license=\"MIT\"",
            "{name=\"Ada O'Neil\",email=\"ada@example.com\"}, {name=\"Example\"}",
            "Issues=\"https://github.com/example/widgets-python/issues\"",
        ],
    ),
    (
        "rust-http",
        "Cargo.toml",
        "publish = false",
        &[
            "license = \"MIT\"",
            "repository = \"https://github.com/example/widgets\"",
        ],
    ),
    (
        "java-http",
        "pom.xml",
        "",
        &[
            "<name>MIT</name>",
            "Widgets &amp; \"more\"",
            "<connection>scm:git:https://github.com/example/widgets.git</connection>",
            "<profile><id>release</id>",
        ],
    ),
    (
        "kotlin-http",
        "pom.xml",
        "",
        &[
            "<name>MIT</name>",
            "<email>ada@example.com</email>",
            "<profile><id>release</id>",
        ],
    ),
    (
        "csharp-http",
        ".csproj",
        "",
        &[
            "<PackageLicenseExpression>MIT</PackageLicenseExpression>",
            "<Authors>Ada O'Neil;Example</Authors>",
        ],
    ),
    (
        "ruby-http",
        ".gemspec",
        "",
        &["s.licenses = ['MIT']", "['Ada O\\'Neil', 'Example']"],
    ),
    (
        "php-http",
        "composer.json",
        "proprietary",
        &["\"license\": \"MIT\"", "\"name\": \"Ada O'Neil\""],
    ),
    (
        "dart-http",
        "pubspec.yaml",
        "publish_to: none",
        &[
            "repository: \"https://github.com/example/widgets\"",
            "topics: [\"widgets\", \"api\"]",
        ],
    ),
    (
        "cpp-http",
        "CMakeLists.txt",
        "",
        &["DESCRIPTION \"Widgets & \\\"more\\\" for \\$5\" HOMEPAGE_URL"],
    ),
];

#[test]
fn a_package_is_private_until_its_publication_is_configured() {
    for backend in Backend::ALL {
        let Some((_, name, private, facts)) =
            MANIFESTS.iter().find(|entry| entry.0 == backend.name())
        else {
            assert!(matches!(backend.name(), "go-http" | "swift-http"));
            package(*backend, Some(about())).unwrap();
            continue;
        };
        let before = manifest(&package(*backend, None).unwrap(), name);
        let after = manifest(&package(*backend, Some(about())).unwrap(), name);
        assert!(before.contains(private), "{}: {before}", backend.name());
        assert!(!before.contains("github.com/example"), "{before}");
        if !private.is_empty() {
            assert!(!after.contains(private), "{}: {after}", backend.name());
        }
        for fact in *facts {
            assert!(after.contains(fact), "{}: {fact}\n{after}", backend.name());
        }
        if name.ends_with(".json") {
            let value: serde_json::Value = serde_json::from_str(&after).unwrap();
            assert_eq!(value["description"], about().description);
            assert_eq!(value["homepage"], "https://widgets.example");
        }
    }
}

#[test]
fn an_unusable_fact_stops_the_generation() {
    let mut about = about();
    about.license = "Apache 2.0".into();
    let error = package(Backend::RustHttp, Some(about)).unwrap_err();
    assert!(error.contains("SPDX"), "{error}");
}
