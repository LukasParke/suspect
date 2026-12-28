//! Timeouts and retries of the Kotlin client, against a server that fails.

use std::process::Command;

use suspect_codegen::{backend::Backend, write_files};

use crate::retries::{Server, checked, defaults, generate};

const CONSUMER: &str = r#"
package test.retries

import java.net.URI
import java.time.Duration
import kotlinx.coroutines.runBlocking

private val options = ClientOptions(serverUrl = URI(System.getenv("RETRY_SERVER")))

private suspend fun <T> client(options: ClientOptions, block: suspend (Client) -> T): T =
    Client(Credentials(), options = options).use { block(it) }

private suspend fun busy(call: suspend () -> Any) {
    try { call() } catch (error: ApiException) {
        check(error.response.status == 503)
        return
    }
    error("a declared 503 must reach the caller")
}

public fun main(args: Array<String>): Unit = runBlocking {
    if (args.single() == "defaults") {
        client(options) {
            check(it.getFlaky().data.attempts == JsonNumber.of(3L))
            check(it.getDropped().data.attempts == JsonNumber.of(2L))
            busy { it.getDown() }
            busy { it.getLater() }
            busy { it.createOnce() }
            check(it.createAgain().data.attempts == JsonNumber.of(2L))
            busy { it.getOnce() }
        }
        return@runBlocking
    }
    client(options.copy(maxRetries = 0)) {
        busy { it.getFlaky() }
        busy { it.getDown(requestOptions = RequestOptions(maxRetries = 1)) }
    }
    client(options.copy(maxRetries = 5)) { busy { it.createOnce() } }
    val start = System.nanoTime()
    try {
        client(options.copy(timeout = Duration.ofMillis(300))) { it.getSlow() }
        error("the deadline must end the call")
    } catch (error: SdkException) {
        check(error.kind == FailureKind.TIMEOUT && System.nanoTime() - start < 5_000_000_000)
    }
    check(runCatching { ClientOptions(maxRetries = 11) }.exceptionOrNull() is IllegalArgumentException)
}
"#;

#[test]
#[ignore = "requires JDK 21 and Maven on the test host"]
fn native_calls_time_out_and_repeat_only_what_is_safe() {
    let directory = tempfile::tempdir().unwrap();
    write_files(
        &generate(
            Backend::KotlinHttp,
            "test.retries:sdk",
            Some("test.retries"),
            Some(defaults()),
        ),
        directory.path(),
    )
    .unwrap();
    let root = directory.path().join("kotlin");
    std::fs::write(
        root.join("src/test/kotlin/test/retries/Consumer.kt"),
        CONSUMER,
    )
    .unwrap();
    let mut build = Command::new("mvn");
    build.args([
        "-q",
        "-B",
        "-DskipTests",
        "test-compile",
        "dependency:build-classpath",
        "-Dmdep.outputFile=target/classpath",
        "-Dmdep.includeScope=test",
    ]);
    checked(&mut build, &root);
    let libraries = std::fs::read_to_string(root.join("target/classpath")).unwrap();
    let server = Server::start();
    let run = |scenario: &str| {
        checked(
            Command::new("java")
                .arg("-cp")
                .arg(format!(
                    "target/classes:target/test-classes:{}",
                    libraries.trim()
                ))
                .args(["test.retries.ConsumerKt", scenario])
                .env("RETRY_SERVER", &server.url),
            &root,
        );
    };
    run("defaults");
    server.assert_default_attempts();
    run("options");
    server.assert_option_attempts();
}
