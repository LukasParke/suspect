//! Header parameters that the Rust client sends with every call.

use suspect_codegen::{backend::Backend, write_files};

use crate::client_parameters::{Server, generate};
use crate::retries::checked;

const CONSUMER: &str = r#"
use things_sdk::{Client, ClientOptions, ClientParameters, Credentials, reqwest_transport::ReqwestTransport};

fn client(parameters: ClientParameters) -> Client<ReqwestTransport> {
    let options = ClientOptions { server_url: std::env::args().nth(1), parameters, ..Default::default() };
    Client::with_reqwest(Credentials::new()).unwrap().with_options(options)
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let c = client(ClientParameters { client_id: Some("abc".into()), product: Some("Demo".into()) });
    let seen = &c.list_things_default().await.unwrap().data;
    assert_eq!((seen.id.as_str(), seen.product.as_str()), ("abc", "Demo"));
    let seen = &c.get_open_default().await.unwrap().data;
    assert_eq!((seen.id.as_str(), seen.product.as_str()), ("", "Demo"));
    let seen = &c.get_plain_default().await.unwrap().data;
    assert_eq!((seen.id.as_str(), seen.product.as_str()), ("", ""));
    let bare = client(ClientParameters::default());
    assert_eq!(bare.get_open_default().await.unwrap().data.product, "");
    let error = format!("{}", bare.list_things_default().await.unwrap_err());
    assert!(error.contains("client_id is required"), "{error}");
    let broken = client(ClientParameters { client_id: Some("a\nb".into()), product: None });
    let error = format!("{}", broken.list_things_default().await.unwrap_err());
    assert!(error.contains("control character"), "{error}");
}
"#;

#[test]
#[ignore = "requires cargo with cached dependencies on the test host"]
fn native_calls_carry_the_client_parameters() {
    let directory = tempfile::tempdir().unwrap();
    let files = generate(Backend::RustHttp, "things-sdk", None);
    write_files(&files, directory.path()).unwrap();
    let consumer = directory.path().join("consumer");
    std::fs::create_dir_all(consumer.join("src")).unwrap();
    std::fs::write(
        consumer.join("Cargo.toml"),
        "[package]\nname=\"consumer\"\nversion=\"0.0.0\"\nedition=\"2024\"\n[dependencies]\nthings-sdk={path=\"../rust\"}\ntokio={version=\"1\",features=[\"rt\",\"macros\",\"time\",\"net\"]}\n[workspace]\n",
    )
    .unwrap();
    std::fs::write(consumer.join("src/main.rs"), CONSUMER).unwrap();
    let server = Server::start();
    checked(
        suspect_codegen::toolchain::nested_cargo()
            .args(["run", "--offline", "--quiet", "--", &server.url])
            .env_remove("RUST_MIN_STACK"),
        &consumer,
    );
    server.assert_requests();
}

#[test]
fn the_readme_shows_the_option_and_inputs_lose_the_headers() {
    let files = generate(Backend::RustHttp, "things-sdk", None);
    let readme = &files
        .iter()
        .find(|file| file.path == "rust/README.md")
        .unwrap()
        .content;
    assert!(
        readme.contains(
            "parameters: ClientParameters { client_id: Some(\"abc123\".into()), ..Default::default() },"
        ),
        "{readme}"
    );
    assert!(
        !files
            .iter()
            .any(|file| file.content.contains("with_x_product"))
    );
}
