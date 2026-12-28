//! Timeouts and retries of the TypeScript client, against a server that fails.

use std::process::Command;

use serde_json::json;
use suspect_codegen::{backend::Backend, write_files};

use crate::retries::{Server, checked, generate, try_generate};

const CONSUMER: &str = r#"
import assert from 'node:assert/strict';
import * as sdk from './dist/source/index.js';
const options = { serverURL: process.argv[2] };
const client = sdk.createClient(options);
const failed = async (call, kind, status) => {
    const error = await call.then(() => assert.fail('the call must fail'), error => error);
    assert.equal(error.kind, kind, String(error));
    assert.equal(error.response?.status, status);
};
if (process.argv[3] === 'defaults') {
    assert.equal((await client.getFlaky()).data.attempts, 3n);
    assert.equal((await client.getDropped()).data.attempts, 2n);
    await failed(client.getDown(), 'api-error', 503);
    await failed(client.getLater(), 'api-error', 503);
    await failed(client.createOnce(), 'api-error', 503);
    assert.equal((await client.createAgain()).data.attempts, 2n);
    await failed(client.getOnce(), 'api-error', 503);
} else {
    await failed(sdk.createClient({ ...options, maxRetries: 0 }).getFlaky(), 'api-error', 503);
    await failed(client.getDown({}, { maxRetries: 1 }), 'api-error', 503);
    await failed(sdk.createClient({ ...options, maxRetries: 5 }).createOnce(), 'api-error', 503);
    const start = Date.now();
    await failed(sdk.createClient({ ...options, timeoutMs: 300 }).getSlow(), 'timeout');
    await failed(client.getSlow({}, { timeoutMs: 300 }), 'timeout');
    await failed(client.getSlow({}, { signal: AbortSignal.timeout(300) }), 'cancelled');
    assert.ok(Date.now() - start < 5000);
    await failed(client.getFlaky({}, { maxRetries: 11 }), 'request-representation');
    await failed(client.getFlaky({}, { timeoutMs: 0 }), 'request-representation');
}
"#;

#[test]
#[ignore = "requires npm/tsc and node on the test host"]
fn native_calls_time_out_and_repeat_only_what_is_safe() {
    let directory = tempfile::tempdir().unwrap();
    let files = generate(
        Backend::TypescriptHttp,
        "@fixtures/retries",
        None,
        Some(crate::retries::defaults()),
    );
    write_files(&files, directory.path()).unwrap();
    let root = directory.path().join("typescript");
    checked(
        Command::new("tsc").args([
            "--strict",
            "--exactOptionalPropertyTypes",
            "--noUncheckedIndexedAccess",
            "--target",
            "ES2022",
            "--module",
            "NodeNext",
            "--moduleResolution",
            "NodeNext",
            "--outDir",
            "dist",
            "source/index.ts",
        ]),
        &root,
    );
    std::fs::write(root.join("consumer.mjs"), CONSUMER).unwrap();
    let server = Server::start();
    let node = suspect_codegen::toolchain::pinned_node(22);
    checked(
        Command::new(&node).args(["consumer.mjs", &server.url, "defaults"]),
        &root,
    );
    server.assert_default_attempts();
    checked(
        Command::new(&node).args(["consumer.mjs", &server.url, "options"]),
        &root,
    );
    server.assert_option_attempts();
}

#[test]
fn retries_follow_the_method_and_the_configuration() {
    let operations = |defaults| {
        let files = generate(Backend::TypescriptHttp, "@fixtures/retries", None, defaults);
        let file = |path: &str| {
            files
                .iter()
                .find(|file| file.path == path)
                .unwrap()
                .content
                .clone()
        };
        (file("typescript/operations.ts"), file("typescript/http.md"))
    };
    let retries = |code: &str, id: &str| {
        let line = code
            .lines()
            .find(|line| line.starts_with(&format!("const {id}Descriptor")))
            .unwrap();
        line.split("retries: ").nth(1).unwrap()[..1].to_owned()
    };
    let (code, guide) = operations(Some(crate::retries::defaults()));
    assert_eq!(retries(&code, "getFlaky"), "2");
    assert_eq!(retries(&code, "createOnce"), "n");
    assert_eq!(retries(&code, "createAgain"), "2");
    assert_eq!(retries(&code, "getOnce"), "n");
    assert!(guide.contains("up to 2 times"), "{guide}");
    assert!(guide.contains("safe too: `createAgain`"), "{guide}");
    assert!(guide.contains("never repeated: `getOnce`"), "{guide}");

    // Without `sdk_defaults` the setting exists, and nothing repeats by itself.
    let (code, guide) = operations(None);
    assert_eq!(retries(&code, "getFlaky"), "0");
    assert_eq!(retries(&code, "createOnce"), "n");
    assert!(guide.contains("doesn't repeat calls unless"), "{guide}");
}

#[test]
fn a_misspelled_operation_stops_the_generation() {
    let error = try_generate(
        Backend::TypescriptHttp,
        "@fixtures/retries",
        None,
        Some(json!({"version": "v1", "retries": {"operations": {"getOnse": false}}})),
    )
    .unwrap_err();
    assert!(error.contains("sdk-retries-operation-unknown"), "{error}");
    assert!(error.contains("getOnse"), "{error}");
}
