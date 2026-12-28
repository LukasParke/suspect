//! Timeouts and retries of the Rust client, against a server that fails.

use suspect_codegen::{backend::Backend, write_files};

use crate::retries::{Server, checked, defaults, generate};

const CONSUMER: &str = r#"
use retry_sdk::http::{ClientOptions, SdkErrorKind};
use retry_sdk::{Client, Credentials, operations::get_slow::GetSlowError, reqwest_transport::ReqwestTransport};
use std::time::{Duration, Instant};

fn client(change: impl FnOnce(&mut ClientOptions)) -> Client<ReqwestTransport> {
    let mut options = ClientOptions { server_url: std::env::args().nth(1), ..Default::default() };
    change(&mut options);
    Client::with_reqwest(Credentials::new()).unwrap().with_options(options)
}
fn busy<T: std::fmt::Debug, E: std::fmt::Debug>(outcome: Result<T, E>) {
    let text = format!("{:?}", outcome.expect_err("a 503 must reach the caller"));
    assert!(text.contains("503"), "{text}");
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    if std::env::args().nth(2).unwrap() == "defaults" {
        let client = client(|_| {});
        assert_eq!(client.get_flaky_default().await.unwrap().data.attempts.as_str().to_owned(), "3");
        assert_eq!(client.get_dropped_default().await.unwrap().data.attempts.as_str().to_owned(), "2");
        busy(client.get_down_default().await);
        busy(client.get_later_default().await);
        busy(client.create_once_default().await);
        assert_eq!(client.create_again_default().await.unwrap().data.attempts.as_str().to_owned(), "2");
        busy(client.get_once_default().await);
        return;
    }
    busy(client(|options| options.max_retries = Some(0)).get_flaky_default().await);
    busy(client(|options| options.max_retries = Some(1)).get_down_default().await);
    busy(client(|options| options.max_retries = Some(5)).create_once_default().await);
    let started = Instant::now();
    match client(|options| options.timeout = Some(Duration::from_millis(300))).get_slow_default().await {
        Err(GetSlowError::Sdk(error)) => assert_eq!(error.kind, SdkErrorKind::Timeout, "{error}"),
        other => panic!("{other:?}"),
    }
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(client(|options| options.max_retries = Some(11)).get_flaky_default().await.is_err());
}
"#;

#[test]
#[ignore = "requires cargo with cached dependencies on the test host"]
fn native_calls_time_out_and_repeat_only_what_is_safe() {
    let directory = tempfile::tempdir().unwrap();
    write_files(
        &generate(Backend::RustHttp, "retry-sdk", None, Some(defaults())),
        directory.path(),
    )
    .unwrap();
    let consumer = directory.path().join("consumer");
    std::fs::create_dir_all(consumer.join("src")).unwrap();
    std::fs::write(
        consumer.join("Cargo.toml"),
        "[package]\nname=\"consumer\"\nversion=\"0.0.0\"\nedition=\"2024\"\n[dependencies]\nretry-sdk={path=\"../rust\"}\ntokio={version=\"1\",features=[\"rt\",\"macros\",\"time\",\"net\"]}\n[workspace]\n",
    )
    .unwrap();
    std::fs::write(consumer.join("src/main.rs"), CONSUMER).unwrap();
    let server = Server::start();
    let run = |scenario: &str| {
        checked(
            suspect_codegen::toolchain::nested_cargo()
                .args(["run", "--offline", "--quiet", "--", &server.url, scenario])
                .env_remove("RUST_MIN_STACK"),
            &consumer,
        );
    };
    run("defaults");
    server.assert_default_attempts();
    run("options");
    server.assert_option_attempts();
}
