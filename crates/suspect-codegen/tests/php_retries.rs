//! Timeouts and retries of the PHP client, against a server that fails.

use std::process::Command;

use suspect_codegen::{backend::Backend, write_files};

use crate::retries::{Server, checked, defaults, generate};

const CONSUMER: &str = r#"<?php
declare(strict_types=1);
namespace RetrySdk;

require __DIR__ . '/php/autoload.php';

function client(mixed ...$options): Client
{
    return new Client(new Credentials([]), new CurlTransport(), new ClientOptions(...$options, serverUrl: getenv('RETRY_SERVER')));
}
function check(bool $condition): void { if (!$condition) { throw new \LogicException('unexpected outcome'); } }
function busy(callable $call): void
{
    try { $call(); }
    catch (ApiError $error) { check($error->status === 503); return; }
    throw new \LogicException('a declared 503 must reach the caller');
}

if ($argv[1] === 'defaults') {
    $client = client();
    check($client->getFlaky()->body->attempts->toInt() === 3);
    check($client->getDropped()->body->attempts->toInt() === 2);
    busy($client->getDown(...));
    busy($client->getLater(...));
    busy($client->createOnce(...));
    check($client->createAgain()->body->attempts->toInt() === 2);
    busy($client->getOnce(...));
    exit;
}

$client = client(maxRetries: 0);
busy($client->getFlaky(...));
busy(fn () => $client->getDown(options: new RequestOptions(maxRetries: 1)));
busy(client(maxRetries: 5)->createOnce(...));
$start = microtime(true);
try {
    client(timeoutMilliseconds: 300)->getSlow();
    check(false);
} catch (SdkError $error) { check($error->kind === 'timeout' && microtime(true) - $start < 5); }
try { client(maxRetries: 11); }
catch (SdkError $error) { exit; }
throw new \LogicException('11 retries must be refused');
"#;

#[test]
#[ignore = "requires PHP 8.3 with cURL on the test host"]
fn native_calls_time_out_and_repeat_only_what_is_safe() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    write_files(
        &generate(
            Backend::PhpHttp,
            "test/retry-sdk",
            Some("RetrySdk"),
            Some(defaults()),
        ),
        root,
    )
    .unwrap();
    crate::php_autoload::write(&root.join("php"));
    std::fs::write(root.join("consumer.php"), CONSUMER).unwrap();
    let server = Server::start();
    let run = |scenario: &str| {
        checked(
            Command::new(suspect_codegen::toolchain::require("php"))
                .args(["-d", "error_reporting=-1", "consumer.php", scenario])
                .env("RETRY_SERVER", &server.url),
            root,
        );
    };
    run("defaults");
    server.assert_default_attempts();
    run("options");
    server.assert_option_attempts();
}
