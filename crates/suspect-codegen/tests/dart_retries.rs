//! Timeouts and retries of the Dart client, against a server that fails.

use std::process::Command;

use suspect_codegen::{backend::Backend, toolchain, write_files};

use crate::retries::{Server, checked, defaults, generate};

const CONSUMER: &str = r#"
import 'dart:io';
import 'package:retry_sdk/retry_sdk_io.dart';

Future<T> using<T>(Future<T> Function(Client) call, {int? maxRetries, Duration timeout = const Duration(seconds: 30)}) async {
  final client = Client(transport: IoTransport(), credentials: const Credentials(), maxRetries: maxRetries,
      timeout: timeout, server: Uri.parse(Platform.environment['RETRY_SERVER']!));
  try { return await call(client); } finally { await client.close(); }
}
void check(bool condition) { if (!condition) { throw StateError('unexpected outcome'); } }
Future<void> busy(Future<Object> Function() call) async {
  try { await call(); } on ApiException catch (error) { check(error.status == 503); return; }
  throw StateError('a declared 503 must reach the caller');
}

Future<void> main(List<String> arguments) async {
  if (arguments.single == 'defaults') {
    await using((client) async {
      check((await client.getFlaky()).data.attempts.toString() == '3');
      check((await client.getDropped()).data.attempts.toString() == '2');
      await busy(client.getDown);
      await busy(client.getLater);
      await busy(client.createOnce);
      check((await client.createAgain()).data.attempts.toString() == '2');
      await busy(client.getOnce);
    });
    return;
  }
  await using((client) => busy(client.getFlaky), maxRetries: 0);
  await using((client) => busy(client.getDown), maxRetries: 1);
  await using((client) => busy(client.createOnce), maxRetries: 5);
  final clock = Stopwatch()..start();
  try {
    await using((client) => client.getSlow(), timeout: const Duration(milliseconds: 300));
    check(false);
  } on TimeoutException { check(clock.elapsed < const Duration(seconds: 5)); }
  try { await using((client) async {}, maxRetries: 11); } on ConfigurationException { return; }
  throw StateError('11 retries must be refused');
}
"#;

#[test]
#[ignore = "requires dart on the test host"]
fn native_calls_time_out_and_repeat_only_what_is_safe() {
    let directory = tempfile::tempdir().unwrap();
    write_files(
        &generate(Backend::DartHttp, "retry_sdk", None, Some(defaults())),
        directory.path(),
    )
    .unwrap();
    let root = directory.path().join("dart");
    std::fs::write(root.join("example/consumer.dart"), CONSUMER).unwrap();
    let dart = toolchain::require("dart");
    checked(Command::new(&dart).args(["pub", "get", "--offline"]), &root);
    checked(
        Command::new(&dart).args(["analyze", "--fatal-infos", "lib"]),
        &root,
    );
    let server = Server::start();
    let run = |scenario: &str| {
        checked(
            Command::new(&dart)
                .args(["run", "example/consumer.dart", scenario])
                .env("RETRY_SERVER", &server.url),
            &root,
        );
    };
    run("defaults");
    server.assert_default_attempts();
    run("options");
    server.assert_option_attempts();
}
