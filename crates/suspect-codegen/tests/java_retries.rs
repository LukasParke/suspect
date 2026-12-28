//! Timeouts and retries of the Java client, against a server that fails.

use std::{path::PathBuf, process::Command};

use suspect_codegen::{backend::Backend, write_files};

use crate::retries::{Server, checked, defaults, generate};

const CONSUMER: &str = r#"
import java.net.URI;
import java.time.Duration;
import test.retries.*;

public final class Consumer {
    static HttpRuntime.Options.Builder options() {
        return HttpRuntime.Options.builder().serverUrl(URI.create(System.getenv("RETRY_SERVER")));
    }
    static void busy(Runnable call) {
        try { call.run(); } catch (SdkException error) {
            if (error.status() == 503 && error.getClass() != SdkException.class) return;
            throw error;
        }
        throw new AssertionError("a declared 503 must reach the caller");
    }
    static void check(boolean condition) { if (!condition) throw new AssertionError(); }

    public static void main(String[] arguments) {
        if (arguments[0].equals("defaults")) {
            try (Client client = new Client(options().build())) {
                check(client.getFlaky().data().attempts().exactIntegerValue(19).intValueExact() == 3);
                check(client.getDropped().data().attempts().exactIntegerValue(19).intValueExact() == 2);
                busy(() -> client.getDown());
                busy(() -> client.getLater());
                busy(() -> client.createOnce());
                check(client.createAgain().data().attempts().exactIntegerValue(19).intValueExact() == 2);
                busy(() -> client.getOnce());
            }
            return;
        }
        try (Client client = new Client(options().maxRetries(0).build())) {
            busy(() -> client.getFlaky());
            busy(() -> client.getDown(RequestOptions.builder().maxRetries(1).build()));
        }
        try (Client client = new Client(options().maxRetries(5).build())) { busy(() -> client.createOnce()); }
        long start = System.nanoTime();
        try (Client client = new Client(options().timeout(Duration.ofMillis(300)).build())) {
            client.getSlow();
            throw new AssertionError();
        } catch (SdkException error) { check(error.kind().equals("timeout") && System.nanoTime() - start < 5_000_000_000L); }
        try { options().maxRetries(11).build(); }
        catch (IllegalArgumentException expected) { return; }
        throw new AssertionError("11 retries must be refused");
    }
}
"#;

#[test]
#[ignore = "requires JDK 21 on the test host"]
fn native_calls_time_out_and_repeat_only_what_is_safe() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    write_files(
        &generate(
            Backend::JavaHttp,
            "test.retries:sdk",
            Some("test.retries"),
            Some(defaults()),
        ),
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
        ]),
        root,
    );
    let server = Server::start();
    let run = |scenario: &str| {
        checked(
            Command::new(home.join("bin/java"))
                .args([
                    "-cp",
                    "classes:java/src/main/resources",
                    "Consumer",
                    scenario,
                ])
                .env("RETRY_SERVER", &server.url),
            root,
        );
    };
    run("defaults");
    server.assert_default_attempts();
    run("options");
    server.assert_option_attempts();
}
