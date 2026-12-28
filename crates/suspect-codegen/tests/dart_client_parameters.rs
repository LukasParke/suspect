//! Header parameters that the Dart client sends with every call.

use std::process::Command;

use suspect_codegen::{backend::Backend, toolchain, write_files};

use crate::client_parameters::{Server, generate};
use crate::retries::checked;

const CONSUMER: &str = r#"
import 'dart:io';
import 'package:things_sdk/things_sdk_io.dart';

Future<void> using(ClientParameters parameters, Future<void> Function(Client) call) async {
  final client = Client(transport: IoTransport(), parameters: parameters, server: Uri.parse(Platform.environment['THINGS_SERVER']!));
  try { await call(client); } finally { await client.close(); }
}
void check(bool condition) { if (!condition) { throw StateError('unexpected outcome'); } }
Future<void> refused(Client client, String reason) async {
  try { await client.listThings(); } on SdkException catch (error) {
    if (!error.toString().contains(reason)) { rethrow; }
    return;
  }
  throw StateError('the call must fail: $reason');
}

Future<void> main() async {
  await using(const ClientParameters(clientId: 'abc', product: 'Demo'), (client) async {
    final things = (await client.listThings()).data;
    check(things.id == 'abc' && things.product == 'Demo');
    check((await client.getOpen()).data.product == 'Demo');
    final plain = (await client.getPlain()).data;
    check(plain.id == '' && plain.product == '');
  });
  await using(const ClientParameters(), (client) async {
    check((await client.getOpen()).data.product == '');
    await refused(client, 'clientId is required');
  });
  await using(const ClientParameters(clientId: 'a\nb'), (client) => refused(client, 'control character'));
}
"#;

#[test]
#[ignore = "requires dart on the test host"]
fn native_calls_carry_the_client_parameters() {
    let directory = tempfile::tempdir().unwrap();
    write_files(
        &generate(Backend::DartHttp, "things_sdk", None),
        directory.path(),
    )
    .unwrap();
    let root = directory.path().join("dart");
    std::fs::write(root.join("example/consumer.dart"), CONSUMER).unwrap();
    let dart = toolchain::require("dart");
    checked(Command::new(&dart).args(["pub", "get", "--offline"]), &root);
    checked(
        Command::new(&dart).args([
            "analyze",
            "--fatal-infos",
            "lib",
            "example/quickstart.dart",
            "example/errors.dart",
        ]),
        &root,
    );
    let server = Server::start();
    checked(
        Command::new(&dart)
            .args(["run", "example/consumer.dart"])
            .env("THINGS_SERVER", &server.url),
        &root,
    );
    server.assert_requests();
}

#[test]
fn the_readme_shows_the_option_and_inputs_lose_the_headers() {
    let files = generate(Backend::DartHttp, "things_sdk", None);
    let readme = &files
        .iter()
        .find(|file| file.path == "dart/README.md")
        .unwrap()
        .content;
    assert!(
        readme.contains("parameters: const ClientParameters(clientId: \"abc123\"),"),
        "{readme}"
    );
    assert!(!files.iter().any(|file| file.content.contains("xProduct")));
}
