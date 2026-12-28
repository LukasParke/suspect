//! A package for a large contract stays small, loads, and compiles.
//!
//! The Plex contract (361 operations) once produced packages that no compiler
//! accepted; these are the properties that went wrong, at a size that is quick
//! to generate.

use std::sync::Arc;

use serde_json::{Value, json};
use suspect_codegen::{
    OutFile,
    backend::{self, Backend, TargetConfig},
};
use suspect_ir::contract::Contract;
use suspect_ref::{DocumentProvider, ProvidedDocument};
use suspect_source::Uri;

/// The largest package, Go, needs about 74 KB for one more operation of this
/// contract. A backend that writes shared parts out per operation goes past this.
const BYTES_PER_OPERATION: usize = 90_000;

/// Every operation takes the same ten parameters and answers with its own
/// small object, as large real contracts do.
fn contract(operations: usize) -> Arc<Contract> {
    let mut parameters = serde_json::Map::new();
    for index in 0..10 {
        parameters.insert(
            format!("P{index}"),
            json!({"name":format!("X-Client-{index}"),"in":"header","schema":{"type":"string"},
                "description":format!("Header {index}, described at some length as real contracts do"),
                "example":"value"}),
        );
    }
    let shared: Vec<Value> = (0..10)
        .map(|index| json!({"$ref":format!("#/components/parameters/P{index}")}))
        .collect();
    let paths: serde_json::Map<String, Value> = (0..operations)
        .map(|index| {
            (
                format!("/items/{index}"),
                json!({"get":{"operationId":format!("getItem{index}"),"summary":"Get an item",
                    "parameters":shared,
                    "responses":{"200":{"$ref":"#/components/responses/one-item"},
                        "404":{"description":"Not found","content":{"application/json":{"schema":{
                            "type":"object","required":["reason"],"properties":{"reason":{"type":"string"}}}}}}}}}),
            )
        })
        .collect();
    let document = json!({"openapi":"3.1.0","info":{"title":"Items","version":"1"},
        "servers":[{"url":"https://api.example.test"}],"security":[{"Key":[]}],
        "components":{"securitySchemes":{"Key":{"type":"apiKey","in":"header","name":"X-Key"}},
            "parameters":parameters,
            "schemas":{"Directory":{"type":"object","required":["path"],"properties":{"path":{"type":"string"}}}},
            "responses":{"one-item":{"description":"An item","content":{"application/json":{"schema":{
                "type":"object","properties":{"folder":{"$ref":"#/components/schemas/Directory"}}}}}}}},
        "paths":paths});
    let uri = Uri::parse("https://specs.example.test/items.json").unwrap();
    let provider = Arc::new(
        DocumentProvider::new([ProvidedDocument::new(
            uri.clone(),
            uri.clone(),
            document.to_string().into_bytes(),
        )
        .unwrap()])
        .unwrap(),
    );
    let workspace = Arc::new(
        suspect_ref::WorkspaceBuilder::new()
            .allowed_documents(provider.logical_uris())
            .document_provider(provider)
            .build()
            .unwrap(),
    );
    Arc::new(Contract::from_workspace(&workspace, &uri).unwrap())
}

fn generate(backend: Backend, operations: usize) -> Vec<OutFile> {
    let contract = contract(operations);
    let selected: Vec<_> = contract
        .operations()
        .map(|operation| operation.source().clone())
        .collect();
    let config = TargetConfig {
        backend,
        package_name: match backend.name() {
            "java-http" | "kotlin-http" => "com.example:items",
            "php-http" => "example/items",
            "swift-http" | "csharp-http" => "Items",
            "go-http" => "example.com/items",
            _ => "items",
        }
        .into(),
        package_version: "1.0.0".into(),
        import_name: None,
    };
    backend::generate(contract, &selected, &config)
        .unwrap_or_else(|errors| panic!("{}: {errors:?}", backend.name()))
}

fn size(files: &[OutFile]) -> usize {
    files.iter().map(|file| file.content.len()).sum()
}

#[test]
fn an_operation_costs_what_it_adds_and_not_what_it_shares() {
    let mut report = Vec::new();
    for backend in Backend::ALL {
        let growth = (size(&generate(*backend, 60)) - size(&generate(*backend, 20))) / 40;
        if growth > BYTES_PER_OPERATION {
            report.push(format!("{}: {growth} bytes", backend.name()));
        }
    }
    assert!(
        report.is_empty(),
        "one more operation may add {BYTES_PER_OPERATION} bytes to a package:\n{}",
        report.join("\n")
    );
}

fn content<'a>(files: &'a [OutFile], name: &str) -> &'a str {
    &files
        .iter()
        .find(|file| file.path.ends_with(name))
        .unwrap_or_else(|| panic!("no {name}"))
        .content
}

#[cfg(feature = "kotlin-sdk")]
#[test]
fn kotlin_spreads_codecs_over_several_classes() {
    // One JVM class holds 65,535 constants, which about 1,500 codecs use up.
    let files = generate(Backend::KotlinHttp, 240);
    assert!(content(&files, "/Codecs.kt").contains("public object Codecs"));
    for file in files.iter().filter(|file| file.path.contains("/Codecs")) {
        assert!(file.content.matches("internal fun read").count() <= 400);
    }
    assert!(content(&files, "/Codecs2.kt").contains("internal fun read"));
}

#[cfg(feature = "csharp-sdk")]
#[test]
fn csharp_models_never_share_a_name_with_an_implicit_using() {
    let files = generate(Backend::CsharpHttp, 1);
    assert!(
        files
            .iter()
            .any(|file| file.content.contains("record DirectoryModel"))
    );
}

#[cfg(feature = "dart-sdk")]
#[test]
fn dart_names_a_component_response_with_an_identifier() {
    let files = generate(Backend::DartHttp, 1);
    let models = content(&files, "/models.dart");
    assert!(models.contains("OneItemResponse"));
    assert!(!models.contains("class ComponentsResponseone-item"));
}

#[test]
fn go_parses_an_operation_when_it_is_first_called() {
    let files = generate(Backend::GoHttp, 1);
    let operations = content(&files, "/operations.go");
    assert!(operations.contains("lazyOperation0.load()"));
}
