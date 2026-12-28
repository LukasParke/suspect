//! One API and one server for the client-parameter tests of every language. The
//! server answers with the headers it received, so a test checks what is on the
//! wire and not what a client says about it.
#![allow(dead_code)]

use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
    time::Duration,
};

use serde_json::{Value, json};
use suspect_codegen::{
    OutFile,
    backend::{Backend, GenerationOptions, TargetConfig, generate_with_options},
    sdk_defaults::SdkDefaults,
};
use suspect_ir::contract::Contract;
use suspect_ref::WorkspaceBuilder;
use suspect_source::Uri;

fn contract() -> Arc<Contract> {
    let header = |name: &str, required: bool, example: &str| {
        json!({"name": name, "in": "header", "required": required, "example": example,
            "description": format!("The {name} header"), "schema": {"type": "string"}})
    };
    let id = header("X-Client-Id", true, "abc123");
    let product = header("X-Product", false, "Demo");
    let limited = json!({"name": "X-Limited", "in": "header",
        "schema": {"type": "string", "maxLength": 3}});
    let answer = json!({"200": {"description": "What arrived", "content": {"application/json": {"example": {"id": "abc", "product": "Demo"}, "schema": {
        "type": "object", "required": ["id", "product"],
        "properties": {"id": {"type": "string"}, "product": {"type": "string"}}}}}}});
    let operation = |id: &str, parameters: Value| json!({"get": {"operationId": id, "parameters": parameters, "responses": answer.clone()}});
    let page = json!({"name": "page", "in": "query", "schema": {"type": "string"}});
    let document = json!({"openapi": "3.1.0", "info": {"title": "Things", "version": "1"},
    "servers": [{"url": "http://127.0.0.1:9"}], "security": [], "paths": {
        "/things": operation("listThings", json!([id, product, page])),
        "/open": operation("getOpen", json!([product])),
        "/plain": operation("getPlain", json!([limited])),
    }});
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("api.json");
    std::fs::write(&path, document.to_string()).unwrap();
    let workspace = Arc::new(
        WorkspaceBuilder::new()
            .root(directory.path())
            .build()
            .unwrap(),
    );
    Arc::new(Contract::from_workspace(&workspace, &Uri::from_path(&path).unwrap()).unwrap())
}

/// `client_id` and `product` belong to the client.
pub fn parameters() -> Value {
    json!({"client_id": "X-Client-Id", "product": "x-product"})
}

pub fn generate(backend: Backend, package: &str, import: Option<&str>) -> Vec<OutFile> {
    try_generate(backend, package, import, &parameters()).unwrap_or_else(|error| panic!("{error}"))
}

/// Generates for all three operations with these client parameters.
pub fn try_generate(
    backend: Backend,
    package: &str,
    import: Option<&str>,
    parameters: &Value,
) -> Result<Vec<OutFile>, String> {
    let contract = contract();
    let selected: Vec<_> = contract
        .operations()
        .map(|operation| operation.source().clone())
        .collect();
    let defaults = json!({"version": "v1", "retries": {"max": 0}, "client_parameters": parameters});
    let options = GenerationOptions {
        sdk_defaults: Some(
            serde_json::from_value::<SdkDefaults>(defaults).map_err(|error| error.to_string())?,
        ),
        ..Default::default()
    };
    let target = TargetConfig {
        backend,
        package_name: package.into(),
        package_version: "1.0.0".into(),
        import_name: import.map(Into::into),
    };
    generate_with_options(contract, &selected, &target, &options)
        .map_err(|error| format!("{error:?}"))
}

/// Answers every request with its two headers, or empty strings.
pub struct Server {
    pub url: String,
    paths: Arc<Mutex<Vec<String>>>,
}

impl Server {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let paths = Arc::new(Mutex::new(Vec::new()));
        let shared = Arc::clone(&paths);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let paths = Arc::clone(&shared);
                std::thread::spawn(move || answer(stream, &paths));
            }
        });
        Self { url, paths }
    }

    /// Every test makes these calls and no others: `listThings`, `getOpen` and
    /// `getPlain` with both parameters set, then `getOpen` without any. A
    /// `listThings` without the parameter it needs must not arrive.
    pub fn assert_requests(&self) {
        let received = std::mem::take(&mut *self.paths.lock().unwrap());
        assert_eq!(received, ["/things", "/open", "/plain", "/open"]);
    }
}

fn answer(mut stream: TcpStream, paths: &Mutex<Vec<String>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut request = Vec::new();
    let mut chunk = [0; 1024];
    while !request.windows(4).any(|window| window == b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(read) => request.extend_from_slice(&chunk[..read]),
        }
    }
    let head = String::from_utf8_lossy(&request);
    paths.lock().unwrap().push(
        head.split(' ')
            .nth(1)
            .unwrap_or_default()
            .split('?')
            .next()
            .unwrap()
            .into(),
    );
    let header = |name: &str| {
        head.lines()
            .filter_map(|line| line.split_once(':'))
            .find(|(field, _)| field.eq_ignore_ascii_case(name))
            .map_or("", |(_, value)| value.trim())
    };
    let body = json!({"id": header("X-Client-Id"), "product": header("X-Product")}).to_string();
    let _ = stream.write_all(
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .as_bytes(),
    );
}
