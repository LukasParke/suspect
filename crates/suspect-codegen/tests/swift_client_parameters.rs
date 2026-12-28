//! Header parameters that the Swift client sends with every call.

use std::process::Command;

use suspect_codegen::{backend::Backend, toolchain, write_files};

use crate::client_parameters::{Server, generate};
use crate::retries::checked;

const CONSUMER: &str = r#"
import Foundation
import XCTest
import ThingsSdk

final class ParametersConsumer: XCTestCase {
    func client(_ parameters: ClientParameters) -> Client {
        Client(options: ClientOptions(serverURL: ProcessInfo.processInfo.environment["THINGS_SERVER"], parameters: parameters))
    }
    func refused(_ client: Client, _ reason: String, line: UInt = #line) async {
        do { _ = try await client.listThings(); XCTFail("the call must fail", line: line) }
        catch { XCTAssertTrue("\(error)".contains(reason), "\(error)", line: line) }
    }
    func testParameters() async throws {
        let api = client(ClientParameters(clientId: "abc", product: "Demo"))
        let things = try await api.listThings(), open = try await api.getOpen(), plain = try await api.getPlain()
        XCTAssertEqual([things.data.id, things.data.product], ["abc", "Demo"])
        XCTAssertEqual(open.data.product, "Demo")
        XCTAssertEqual([plain.data.id, plain.data.product], ["", ""])
        let bare = client(ClientParameters()), nothing = try await bare.getOpen()
        XCTAssertEqual(nothing.data.product, "")
        await refused(bare, "clientId is required")
        await refused(client(ClientParameters(clientId: "a\nb")), "control character")
    }
}
"#;

#[test]
#[ignore = "requires Swift 6 on the test host"]
fn native_calls_carry_the_client_parameters() {
    let directory = tempfile::tempdir().unwrap();
    write_files(
        &generate(Backend::SwiftHttp, "ThingsSdk", None),
        directory.path(),
    )
    .unwrap();
    let root = directory.path().join("swift");
    std::fs::write(
        root.join("Tests/ThingsSdkTests/ParametersConsumer.swift"),
        CONSUMER,
    )
    .unwrap();
    let server = Server::start();
    checked(
        Command::new(toolchain::require("swift"))
            .args(["test", "--filter", "ParametersConsumer/testParameters"])
            .env("THINGS_SERVER", &server.url),
        &root,
    );
    server.assert_requests();
}

#[test]
fn the_readme_shows_the_option_and_inputs_lose_the_headers() {
    let files = generate(Backend::SwiftHttp, "ThingsSdk", None);
    let readme = &files
        .iter()
        .find(|file| file.path == "swift/README.md")
        .unwrap()
        .content;
    assert!(
        readme.contains("ClientOptions(parameters: ClientParameters(clientId: \"abc123\"))"),
        "{readme}"
    );
    assert!(!files.iter().any(|file| file.content.contains("xProduct")));
}
