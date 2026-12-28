//! One API and one server for the retry tests of every language. The server
//! fails on purpose and counts what arrives, so a test checks the attempts on
//! the wire and not what a client says about them.
#![allow(dead_code)]

use std::{
    collections::BTreeMap,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    process::Command,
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

/// `operationId`, method, and the requests a default client must send.
pub const OPERATIONS: [(&str, &str, usize); 7] = [
    // 503 twice, then 200.
    ("getFlaky", "get", 3),
    // The first connection closes without a response.
    ("getDropped", "get", 2),
    // Always 503.
    ("getDown", "get", 3),
    // 503 and `Retry-After: 3600`.
    ("getLater", "get", 1),
    // POST isn't safe to repeat.
    ("createOnce", "post", 1),
    // POST that the configuration calls safe.
    ("createAgain", "post", 2),
    // GET that the configuration calls unsafe.
    ("getOnce", "get", 1),
];
/// Never answers.
pub const SLOW: &str = "getSlow";

fn contract() -> Arc<Contract> {
    let mut paths = serde_json::Map::new();
    for (id, method) in OPERATIONS
        .iter()
        .map(|(id, method, _)| (*id, *method))
        .chain([(SLOW, "get")])
    {
        paths.insert(
            format!("/{id}"),
            json!({method: {"operationId": id, "responses": {
                "200": {"description": "Done", "content": {"application/json": {"schema": {
                    "type": "object", "required": ["attempts"], "properties": {"attempts": {"type": "integer"}}}}}},
                "503": {"description": "Busy", "content": {"application/json": {"schema": {
                    "type": "object", "required": ["message"], "properties": {"message": {"type": "string"}}}}}}
            }}}),
        );
    }
    let document = json!({"openapi": "3.1.0", "info": {"title": "Retries", "version": "1"},
        "servers": [{"url": "http://127.0.0.1:9"}], "security": [], "paths": paths});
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

/// The retry settings every test generates with, unless it passes others.
pub fn defaults() -> Value {
    json!({"version": "v1", "retries": {"operations": {"createAgain": true, "getOnce": false}}})
}

pub fn generate(
    backend: Backend,
    package: &str,
    import: Option<&str>,
    defaults: Option<Value>,
) -> Vec<OutFile> {
    try_generate(backend, package, import, defaults).unwrap_or_else(|error| panic!("{error}"))
}

pub fn try_generate(
    backend: Backend,
    package: &str,
    import: Option<&str>,
    defaults: Option<Value>,
) -> Result<Vec<OutFile>, String> {
    let contract = contract();
    let selected: Vec<_> = contract
        .operations()
        .map(|operation| operation.source().clone())
        .collect();
    let options = GenerationOptions {
        sdk_defaults: defaults.map(|value| serde_json::from_value::<SdkDefaults>(value).unwrap()),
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

type Counts = Arc<Mutex<BTreeMap<String, usize>>>;

/// The failing server. It stops with the test process.
pub struct Server {
    pub url: String,
    counts: Counts,
}

impl Server {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let counts = Counts::default();
        let shared = Arc::clone(&counts);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let counts = Arc::clone(&shared);
                std::thread::spawn(move || answer(stream, &counts));
            }
        });
        Self { url, counts }
    }

    /// Requests received since the last call, by operation.
    pub fn take(&self) -> BTreeMap<String, usize> {
        std::mem::take(&mut *self.counts.lock().unwrap())
    }

    /// Checks one call of each of [`OPERATIONS`] by a client with its defaults.
    pub fn assert_default_attempts(&self) {
        let expected: BTreeMap<_, _> = OPERATIONS
            .iter()
            .map(|(id, _, attempts)| ((*id).to_owned(), *attempts))
            .collect();
        let mut received = self.take();
        received.remove(SLOW);
        assert_eq!(received, expected);
    }

    /// Checks the calls of a client with its own settings: `getFlaky` with no
    /// repetitions, `getDown` with one, and `createOnce` with five.
    pub fn assert_option_attempts(&self) {
        let mut received = self.take();
        received.remove(SLOW);
        let expected = [("getFlaky", 1), ("getDown", 2), ("createOnce", 1)];
        assert_eq!(
            received,
            expected.map(|(id, count)| (id.to_owned(), count)).into()
        );
    }
}

fn answer(mut stream: TcpStream, counts: &Counts) {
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
    let id = head
        .split(' ')
        .nth(1)
        .unwrap_or_default()
        .trim_start_matches('/')
        .to_owned();
    let attempt = {
        let mut counts = counts.lock().unwrap();
        let count = counts.entry(id.clone()).or_default();
        *count += 1;
        *count
    };
    let (status, retry_after) = match (id.as_str(), attempt) {
        ("getDropped", 1) => return,
        (SLOW, _) => {
            std::thread::sleep(Duration::from_secs(20));
            return;
        }
        ("getFlaky", 3..) | ("getDropped" | "createAgain", 2..) => (200, None),
        ("getLater", _) => (503, Some(3600)),
        _ => (503, Some(0)),
    };
    let body = if status == 200 {
        json!({"attempts": attempt})
    } else {
        json!({"message": "busy"})
    }
    .to_string();
    let mut head = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        if status == 200 {
            "OK"
        } else {
            "Service Unavailable"
        },
        body.len()
    );
    if let Some(seconds) = retry_after {
        head.push_str(&format!("Retry-After: {seconds}\r\n"));
    }
    let _ = stream.write_all(format!("{head}\r\n{body}").as_bytes());
}

/// Runs a tool and shows its output when it fails.
pub fn checked(command: &mut Command, root: &Path) -> String {
    let output = command
        .current_dir(root)
        .output()
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.status.success(), "{command:?}\n{text}");
    text
}
