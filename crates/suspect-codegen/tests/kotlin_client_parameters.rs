//! Header parameters that the Kotlin client sends with every call.

use std::process::Command;

use suspect_codegen::{backend::Backend, write_files};

use crate::client_parameters::{Server, generate};
use crate::retries::checked;

const CONSUMER: &str = r#"
package test.things

import java.net.URI
import kotlinx.coroutines.runBlocking

private suspend fun client(parameters: ClientParameters, block: suspend (Client) -> Unit): Unit =
    Client(Credentials(), options = ClientOptions(serverUrl = URI(System.getenv("THINGS_SERVER")), parameters = parameters)).use { block(it) }

private suspend fun refused(client: Client, reason: String) {
    try { client.listThings() } catch (error: SdkException) {
        check(error.message!!.contains(reason)) { error.message!! }
        return
    }
    error("the call must fail: $reason")
}

public fun main(): Unit = runBlocking {
    client(ClientParameters(clientId = "abc", product = "Demo")) {
        val things = it.listThings().data
        check(things.id == "abc" && things.product == "Demo")
        check(it.getOpen().data.product == "Demo")
        val plain = it.getPlain().data
        check(plain.id == "" && plain.product == "")
    }
    client(ClientParameters()) {
        check(it.getOpen().data.product == "")
        refused(it, "clientId is required")
    }
    client(ClientParameters(clientId = "a\nb")) { refused(it, "control character") }
}
"#;

#[test]
#[ignore = "requires JDK 21 and Maven on the test host"]
fn native_calls_carry_the_client_parameters() {
    let directory = tempfile::tempdir().unwrap();
    write_files(
        &generate(Backend::KotlinHttp, "test.things:sdk", Some("test.things")),
        directory.path(),
    )
    .unwrap();
    let root = directory.path().join("kotlin");
    std::fs::write(
        root.join("src/test/kotlin/test/things/Consumer.kt"),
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
    let run = |class: &str, server: &str| {
        checked(
            Command::new("java")
                .arg("-cp")
                .arg(format!(
                    "target/classes:target/test-classes:{}",
                    libraries.trim()
                ))
                .arg(class)
                .env("THINGS_SERVER", server),
            &root,
        );
    };
    let server = Server::start();
    run("test.things.ConsumerKt", &server.url);
    server.assert_requests();
    run("test.things.GeneratedExamples", "");
}

#[test]
fn the_readme_shows_the_option_and_inputs_lose_the_headers() {
    let files = generate(Backend::KotlinHttp, "test.things:sdk", Some("test.things"));
    let readme = &files
        .iter()
        .find(|file| file.path == "kotlin/README.md")
        .unwrap()
        .content;
    assert!(
        readme.contains("ClientOptions(parameters = ClientParameters(clientId = \"abc123\"))"),
        "{readme}"
    );
    assert!(!files.iter().any(|file| file.content.contains("xProduct")));
}
