//! Timeouts and retries of the Ruby client, against a server that fails.

use std::process::Command;

use suspect_codegen::{backend::Backend, write_files};

use crate::retries::{Server, checked, defaults, generate};

const CONSUMER: &str = r#"
require 'retry_sdk'

def client(**options, &block) = RetrySdk::Client.open(server_url: ENV.fetch('RETRY_SERVER'), **options, &block)
def check(condition) = condition || raise('unexpected outcome')
def busy
  yield
rescue RetrySdk::ApiError => error
  check(error.status == 503)
else
  raise 'a declared 503 must reach the caller'
end

if ARGV == ['defaults']
  client do |api|
    check(api.get_flaky.data.attempts.to_i == 3)
    check(api.get_dropped.data.attempts.to_i == 2)
    busy { api.get_down }
    busy { api.get_later }
    busy { api.create_once }
    check(api.create_again.data.attempts.to_i == 2)
    busy { api.get_once }
  end
  exit
end

client(max_retries: 0) { |api| busy { api.get_flaky } }
client(max_retries: 1) { |api| busy { api.get_down } }
client(max_retries: 5) { |api| busy { api.create_once } }
start = Process.clock_gettime(Process::CLOCK_MONOTONIC)
begin
  client(timeout: 0.3, &:get_slow)
  raise 'the deadline must end the call'
rescue RetrySdk::TimeoutError
  check(Process.clock_gettime(Process::CLOCK_MONOTONIC) - start < 5)
end
begin
  client(max_retries: 11) { nil }
rescue ArgumentError
  exit
end
raise '11 retries must be refused'
"#;

#[test]
#[ignore = "requires ruby on the test host"]
fn native_calls_time_out_and_repeat_only_what_is_safe() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    write_files(
        &generate(
            Backend::RubyHttp,
            "retry_sdk",
            Some("RetrySdk"),
            Some(defaults()),
        ),
        root,
    )
    .unwrap();
    std::fs::write(root.join("consumer.rb"), CONSUMER).unwrap();
    let server = Server::start();
    let run = |scenario: &str| {
        checked(
            Command::new(suspect_codegen::toolchain::require("ruby"))
                .args(["-w", "-I", "ruby/lib", "consumer.rb", scenario])
                .env("RETRY_SERVER", &server.url),
            root,
        );
    };
    run("defaults");
    server.assert_default_attempts();
    run("options");
    server.assert_option_attempts();
}
