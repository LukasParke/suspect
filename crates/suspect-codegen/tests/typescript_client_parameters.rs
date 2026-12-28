//! Header parameters that the TypeScript client sends with every call.

use std::process::Command;

use serde_json::json;
use suspect_codegen::{backend::Backend, write_files};

use crate::client_parameters::{Server, generate, try_generate};
use crate::retries::checked;

const CONSUMER: &str = r#"
// @ts-ignore the generated package has no types for Node
import assert from 'node:assert/strict';
declare const process: { argv: string[]; exit(code: number): never };
import { createClient } from './source/index.js';
async function main(serverURL: string): Promise<void> {
    const parameters = { clientId: 'abc', product: 'Demo' };
    const client = createClient({ serverURL, parameters });
    parameters.clientId = 'changed later';
    assert.deepEqual({ ...(await client.listThings({ page: '2' })).data }, { id: 'abc', product: 'Demo' });
    assert.deepEqual({ ...(await client.getOpen()).data }, { id: '', product: 'Demo' });
    assert.deepEqual({ ...(await client.getPlain()).data }, { id: '', product: '' });
    const bare = createClient({ serverURL });
    assert.deepEqual({ ...(await bare.getOpen()).data }, { id: '', product: '' });
    await assert.rejects(bare.listThings(), /listThings needs the client parameter clientId/);
    await assert.rejects(createClient({ serverURL, parameters: { clientId: 'a\nb' } }).listThings(), /X-Client-Id/);
}
// @ts-expect-error every operation that declares clientId needs it
createClient({ parameters: { product: 'Demo' } });
// @ts-expect-error the client sends it, so a call doesn't take it
type Gone = import('./source/index.js').operations.ListThingsInput['X-Client-Id'];
main(process.argv[2]!).catch(error => { console.error(error); process.exit(1); });
"#;

#[test]
#[ignore = "requires npm/tsc and node on the test host"]
fn native_calls_carry_the_client_parameters() {
    let directory = tempfile::tempdir().unwrap();
    let files = generate(Backend::TypescriptHttp, "@fixtures/things", None);
    write_files(&files, directory.path()).unwrap();
    let root = directory.path().join("typescript");
    std::fs::write(root.join("consumer.ts"), CONSUMER).unwrap();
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
            "consumer.ts",
        ]),
        &root,
    );
    let server = Server::start();
    checked(
        Command::new(suspect_codegen::toolchain::pinned_node(22))
            .args(["dist/consumer.js", &server.url]),
        &root,
    );
    server.assert_requests();
}

#[test]
fn the_readme_shows_the_option_and_inputs_lose_the_headers() {
    let files = generate(Backend::TypescriptHttp, "@fixtures/things", None);
    let file = |path: &str| {
        &files
            .iter()
            .find(|file| file.path == path)
            .unwrap_or_else(|| panic!("{path}"))
            .content
    };
    let readme = file("typescript/README.md");
    assert!(
        readme.contains("const client = createClient({ parameters: { clientId: \"abc123\" } });")
    );
    assert!(readme.contains("| `product` | The X-Product header. Sent as the header X-Product with 2 operations, which work without it. Example: Demo |"), "{readme}");
    assert!(!file("typescript/operations.ts").contains("The X-Client-Id header\n"));
}

/// A package can have hundreds of operations. Importing it must not build them.
#[test]
fn importing_the_package_builds_no_operation() {
    let files = generate(Backend::TypescriptHttp, "@fixtures/things", None);
    for (path, built, waiting) in [
        (
            "typescript/http/protocol-data.ts",
            "export const ",
            " = /* @__PURE__ */ once((): ProtocolOperation => {",
        ),
        (
            "typescript/operations.ts",
            "Descriptor = ",
            "Descriptor = /* @__PURE__ */ once(() => ({ operationId:",
        ),
        ("typescript/validation-program.ts", "const node", " = '{"),
        (
            "typescript/model-codecs.ts",
            "const __suspectExpression",
            " = '{",
        ),
    ] {
        let content = &files.iter().find(|file| file.path == path).unwrap().content;
        let lines: Vec<_> = content
            .lines()
            .filter(|line| !line.starts_with("import") && line.contains(built))
            .collect();
        assert!(!lines.is_empty(), "{path} has no {built}");
        for line in lines {
            assert!(line.contains(waiting), "{path}: {line}");
        }
    }
}

#[test]
fn a_parameter_the_client_cannot_hold_stops_the_generation() {
    let error = |parameters| {
        try_generate(
            Backend::TypescriptHttp,
            "@fixtures/things",
            None,
            &parameters,
        )
        .unwrap_err()
    };
    for (parameters, expected) in [
        (
            json!({"missing": "X-Missing"}),
            "sdk-client-parameters-unknown",
        ),
        (json!({"page": "page"}), "sdk-client-parameters-unknown"),
        (
            json!({"limited": "X-Limited"}),
            "sdk-client-parameters-type",
        ),
        (json!({"clientId": "X-Client-Id"}), "snake_case"),
        (json!({"class": "X-Client-Id"}), "reserved"),
        (json!({"a": "X-Client-Id", "b": "x-client-id"}), "twice"),
        (
            json!({"client_id": "X-Client-Id", "clientid": "X-Product"}),
            "too similar",
        ),
    ] {
        let error = error(parameters);
        assert!(error.contains(expected), "{expected}: {error}");
    }
}
