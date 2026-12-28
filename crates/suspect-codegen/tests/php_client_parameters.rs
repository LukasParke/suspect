//! Header parameters that the PHP client sends with every call.

use std::process::Command;

use suspect_codegen::{backend::Backend, write_files};

use crate::client_parameters::{Server, generate};
use crate::retries::checked;

const CONSUMER: &str = r#"<?php
declare(strict_types=1);
namespace ThingsSdk;

foreach (glob(__DIR__ . '/php/src/*.php') as $file) { require_once $file; }

function client(ClientParameters $parameters): Client
{
    return new Client(new Credentials([]), options: new ClientOptions(serverUrl: (string) getenv('THINGS_SERVER'), parameters: $parameters));
}
function check(bool $condition): void { if (!$condition) { throw new \LogicException('unexpected outcome'); } }
function refused(Client $client, string $reason): void
{
    try { $client->listThings(); }
    catch (SdkError $error) {
        if (!str_contains($error->getMessage(), $reason)) { throw $error; }
        return;
    }
    throw new \LogicException('the call must fail: ' . $reason);
}

$client = client(new ClientParameters(clientId: 'abc', product: 'Demo'));
$things = $client->listThings()->body;
check($things->id === 'abc' && $things->product === 'Demo');
check($client->getOpen()->body->product === 'Demo');
$plain = $client->getPlain()->body;
check($plain->id === '' && $plain->product === '');
$bare = client(new ClientParameters());
check($bare->getOpen()->body->product === '');
refused($bare, 'clientId is required');
refused(client(new ClientParameters(clientId: "a\nb")), 'control character');
"#;

#[test]
#[ignore = "requires PHP 8.3 with cURL on the test host"]
fn native_calls_carry_the_client_parameters() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    write_files(
        &generate(Backend::PhpHttp, "test/things-sdk", Some("ThingsSdk")),
        root,
    )
    .unwrap();
    std::fs::write(root.join("consumer.php"), CONSUMER).unwrap();
    let server = Server::start();
    checked(
        Command::new(suspect_codegen::toolchain::require("php"))
            .args(["-d", "error_reporting=-1", "consumer.php"])
            .env("THINGS_SERVER", &server.url),
        root,
    );
    server.assert_requests();
    std::fs::write(
        root.join("autoload.php"),
        "<?php foreach (glob(__DIR__ . '/php/src/*.php') as $file) { require_once $file; }",
    )
    .unwrap();
    checked(
        Command::new(suspect_codegen::toolchain::require("php"))
            .args(["-d", "error_reporting=-1", "php/examples/client.php"])
            .env("SUSPECT_SDK_AUTOLOAD", root.join("autoload.php")),
        root,
    );
}

#[test]
fn the_readme_shows_the_option_and_inputs_lose_the_headers() {
    let files = generate(Backend::PhpHttp, "test/things-sdk", Some("ThingsSdk"));
    let readme = &files
        .iter()
        .find(|file| file.path == "php/README.md")
        .unwrap()
        .content;
    assert!(
        readme.contains("new ClientOptions(parameters: new ClientParameters(clientId: "),
        "{readme}"
    );
    assert!(!files.iter().any(|file| file.content.contains("xProduct")));
}
