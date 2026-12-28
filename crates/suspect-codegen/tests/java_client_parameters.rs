//! Header parameters that the Java client sends with every call.

use std::{path::PathBuf, process::Command};

use suspect_codegen::{backend::Backend, write_files};

use crate::client_parameters::{Server, generate};
use crate::retries::checked;

const CONSUMER: &str = r#"
import java.net.URI;
import test.things.*;

public final class Consumer {
    static Client client(ClientParameters parameters) {
        return new Client(HttpRuntime.Options.builder().serverUrl(URI.create(System.getenv("THINGS_SERVER"))).parameters(parameters).build());
    }
    static void equal(String actual, String expected) { if (!actual.equals(expected)) throw new AssertionError(actual); }
    static void refused(Client client, String reason) {
        try { client.listThings(); } catch (SdkException error) {
            if (error.getMessage().contains(reason)) return;
            throw error;
        }
        throw new AssertionError("the call must fail: " + reason);
    }

    public static void main(String[] arguments) {
        try (Client client = client(ClientParameters.builder().clientId("abc").product("Demo").build())) {
            var things = client.listThings().data();
            equal(things.id() + " " + things.product(), "abc Demo");
            equal(client.getOpen().data().product(), "Demo");
            var plain = client.getPlain().data();
            equal(plain.id() + plain.product(), "");
        }
        try (Client client = client(ClientParameters.builder().product("Demo").product(null).build())) {
            equal(client.getOpen().data().product(), "");
            refused(client, "clientId is required");
        }
        try (Client client = client(ClientParameters.builder().clientId("a\nb").build())) { refused(client, "control character"); }
    }
}
"#;

#[test]
#[ignore = "requires JDK 21 on the test host"]
fn native_calls_carry_the_client_parameters() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    write_files(
        &generate(Backend::JavaHttp, "test.things:sdk", Some("test.things")),
        root,
    )
    .unwrap();
    let home = std::env::var_os("JAVA_HOME").map_or_else(
        || suspect_codegen::toolchain::java_home().unwrap_or_else(|skip| panic!("{skip}")),
        PathBuf::from,
    );
    std::fs::write(root.join("Consumer.java"), CONSUMER).unwrap();
    checked(
        Command::new(home.join("bin/javac")).args([
            "--release",
            "21",
            "-Xlint:all",
            "-Werror",
            "-d",
            "classes",
            "--source-path",
            "java/src/main/java",
            "Consumer.java",
            "java/examples/GettingStarted.java",
            "java/examples/HandleErrors.java",
        ]),
        root,
    );
    let server = Server::start();
    checked(
        Command::new(home.join("bin/java"))
            .args(["-cp", "classes:java/src/main/resources", "Consumer"])
            .env("THINGS_SERVER", &server.url),
        root,
    );
    server.assert_requests();
}

#[test]
fn the_readme_shows_the_option_and_inputs_lose_the_headers() {
    let files = generate(Backend::JavaHttp, "test.things:sdk", Some("test.things"));
    let readme = &files
        .iter()
        .find(|file| file.path == "java/README.md")
        .unwrap()
        .content;
    assert!(
        readme.contains(".parameters(ClientParameters.builder().clientId(\"abc123\").build())"),
        "{readme}"
    );
    assert!(!files.iter().any(|file| file.content.contains("xProduct")));
}
