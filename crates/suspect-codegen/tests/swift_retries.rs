//! Timeouts and retries of the Swift client, against a server that fails.

use std::process::Command;

use suspect_codegen::{backend::Backend, toolchain, write_files};

use crate::retries::{Server, checked, defaults, generate};

const CONSUMER: &str = r#"
import Foundation
import XCTest
@testable import RetrySdk

final class RetriesConsumer: XCTestCase {
    func client(maxRetries: Int? = nil, timeout: TimeInterval = 30) -> Client {
        Client(options: ClientOptions(serverURL: ProcessInfo.processInfo.environment["RETRY_SERVER"], timeout: timeout, maxRetries: maxRetries))
    }
    func busy(_ call: () async throws -> Any, line: UInt = #line) async {
        do { _ = try await call(); XCTFail("a declared 503 must reach the caller", line: line) }
        catch let error as SDKError { XCTFail("\(error)", line: line) }
        catch {}
    }
    func testDefaults() async throws {
        let api = client()
        let flaky = try await api.getFlaky(), dropped = try await api.getDropped(), again = try await api.createAgain()
        XCTAssertEqual(flaky.data.attempts, 3)
        XCTAssertEqual(dropped.data.attempts, 2)
        XCTAssertEqual(again.data.attempts, 2)
        await busy { try await api.getDown() }
        await busy { try await api.getLater() }
        await busy { try await api.createOnce() }
        await busy { try await api.getOnce() }
    }
    func testOptions() async throws {
        await busy { try await client(maxRetries: 0).getFlaky() }
        await busy { try await client(maxRetries: 0).getDown(options: RequestOptions(maxRetries: 1)) }
        await busy { try await client(maxRetries: 5).createOnce() }
        let start = ProcessInfo.processInfo.systemUptime
        do { _ = try await client(timeout: 0.3).getSlow(); XCTFail("the deadline must end the call") }
        catch let error as SDKError { XCTAssertEqual(error.kind, .timeout) }
        XCTAssertLessThan(ProcessInfo.processInfo.systemUptime - start, 5)
        do { _ = try await client(maxRetries: 11).getDown(); XCTFail("11 retries must be refused") }
        catch let error as SDKError { XCTAssertEqual(error.kind, .requestRepresentation) }
    }
    func testDates() {
        let format = DateFormatter()
        format.locale = Locale(identifier: "en_US_POSIX"); format.timeZone = TimeZone(secondsFromGMT: 0)
        format.dateFormat = "EEE, dd MMM yyyy HH:mm:ss 'GMT'"
        let soon = HTTPRetry.delay(0, status: 503, headers: [HTTPHeader("Retry-After", format.string(from: Date(timeIntervalSinceNow: 40)))])
        XCTAssertEqual(soon ?? 0, 39.5, accuracy: 2)
        XCTAssertNil(HTTPRetry.delay(0, status: 503, headers: [HTTPHeader("Retry-After", format.string(from: Date(timeIntervalSinceNow: 90)))]))
    }
}
"#;

#[test]
#[ignore = "requires Swift 6 on the test host"]
fn native_calls_time_out_and_repeat_only_what_is_safe() {
    let directory = tempfile::tempdir().unwrap();
    write_files(
        &generate(Backend::SwiftHttp, "RetrySdk", None, Some(defaults())),
        directory.path(),
    )
    .unwrap();
    let root = directory.path().join("swift");
    std::fs::write(
        root.join("Tests/RetrySdkTests/RetriesConsumer.swift"),
        CONSUMER,
    )
    .unwrap();
    let server = Server::start();
    let run = |test: &str| {
        checked(
            Command::new(toolchain::require("swift"))
                .args(["test", "--filter", test])
                .env("RETRY_SERVER", &server.url),
            &root,
        );
    };
    run("RetriesConsumer/testDates");
    run("RetriesConsumer/testDefaults");
    server.assert_default_attempts();
    run("RetriesConsumer/testOptions");
    server.assert_option_attempts();
}
