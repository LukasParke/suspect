//! Generated packages say nothing about the machine that generated them.

use std::sync::Arc;

use serde_json::json;
use suspect_codegen::backend::{self, Backend, TargetConfig};
use suspect_ir::contract::Contract;

/// Writes one description that spans two files into `folder` and generates
/// `backend` from it.
fn generate(folder: &std::path::Path, backend: Backend) -> Vec<(String, String)> {
    let specs = folder.join("specs");
    std::fs::create_dir_all(folder.join("shared")).unwrap();
    std::fs::create_dir_all(&specs).unwrap();
    std::fs::write(
        folder.join("shared/pet.json"),
        json!({"type":"object","required":["name"],"additionalProperties":false,
            "properties":{"name":{"type":"string","description":"The name"}}})
        .to_string(),
    )
    .unwrap();
    let entry = specs.join("api.json");
    std::fs::write(
        &entry,
        json!({"openapi":"3.1.0","info":{"title":"Pets","version":"1"},
            "servers":[{"url":"https://api.example.test/{stage}","variables":{"stage":{"default":"v1"}}}],
            "security":[{"Bearer":[]}],
            "components":{"securitySchemes":{"Bearer":{"type":"http","scheme":"bearer"}},
                "parameters":{"Trace":{"name":"X-Trace","in":"header","description":"Trace","schema":{"type":"string"}}}},
            "paths":{"/pets/{id}":{"post":{"operationId":"updatePet",
                "parameters":[{"name":"id","in":"path","required":true,"schema":{"type":"string"},"example":"7"},
                    {"$ref":"#/components/parameters/Trace"}],
                "requestBody":{"required":true,"content":{"application/json":{"schema":{"$ref":"../shared/pet.json"},
                    "example":{"name":"Rex"}}}},
                "responses":{"200":{"description":"The pet",
                    "content":{"application/json":{"schema":{"$ref":"../shared/pet.json"}}}}}}}}})
        .to_string(),
    )
    .unwrap();
    let uri = suspect_source::Uri::from_path(&entry).unwrap();
    let workspace = Arc::new(
        suspect_ref::WorkspaceBuilder::new()
            .root(folder)
            .build()
            .unwrap(),
    );
    let contract = Arc::new(Contract::from_workspace(&workspace, &uri).unwrap());
    let operations: Vec<_> = contract
        .operations()
        .map(|operation| operation.source().clone())
        .collect();
    let config = TargetConfig {
        backend,
        package_name: match backend.name() {
            "java-http" | "kotlin-http" => "com.example:pets",
            "php-http" => "example/pets",
            "swift-http" | "csharp-http" => "Pets",
            "go-http" => "example.com/pets",
            _ => "pets",
        }
        .into(),
        package_version: "1.2.3".into(),
        import_name: None,
    };
    backend::generate(contract, &operations, &config)
        .unwrap_or_else(|errors| panic!("{}: {errors:?}", backend.name()))
        .into_iter()
        .map(|file| (file.path, file.content))
        .collect()
}

#[test]
fn every_backend_generates_the_same_package_in_any_folder() {
    let root = tempfile::tempdir().unwrap();
    // Punctuation that Markdown, HTML and string literals escape.
    let here = root.path().join("some_folder (a) & <b>'s");
    let there = root.path().join("elsewhere/deeper");
    for backend in Backend::ALL {
        let first = generate(&here, *backend);
        let second = generate(&there, *backend);
        assert_eq!(first.len(), second.len(), "{}", backend.name());
        for ((path, left), (other, right)) in first.iter().zip(&second) {
            assert_eq!(path, other);
            for (left, right) in left.lines().zip(right.lines()) {
                assert_eq!(left, right, "{} {path}", backend.name());
            }
            assert_eq!(left, right, "{} {path}", backend.name());
        }
    }
}
