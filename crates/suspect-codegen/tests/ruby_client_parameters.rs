//! Header parameters that the Ruby client sends with every call.

use std::process::Command;

use suspect_codegen::{backend::Backend, write_files};

use crate::client_parameters::{Server, generate};
use crate::retries::checked;

const CONSUMER: &str = r#"
require 'things_sdk'

def client(**parameters, &block)
  ThingsSdk::Client.open(server_url: ENV.fetch('THINGS_SERVER'), parameters: ThingsSdk::ClientParameters.new(**parameters), &block)
end
def check(condition) = condition || raise('unexpected outcome')
def refused(api, reason)
  api.list_things
rescue ThingsSdk::RequestError => error
  check(error.message.include?(reason))
else
  raise 'the call must fail: ' + reason
end

client(client_id: 'abc', product: 'Demo') do |api|
  things = api.list_things.data
  check([things.id, things.product] == ['abc', 'Demo'])
  check(api.get_open.data.product == 'Demo')
  plain = api.get_plain.data
  check([plain.id, plain.product] == ['', ''])
end
client do |api|
  check(api.get_open.data.product == '')
  refused(api, 'client_id is required')
end
client(client_id: "a\nb") { |api| refused(api, 'control character') }
begin
  client(client_id: 1) { nil }
rescue ArgumentError
  exit
end
raise 'a value must be a string'
"#;

#[test]
#[ignore = "requires ruby on the test host"]
fn native_calls_carry_the_client_parameters() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    write_files(
        &generate(Backend::RubyHttp, "things_sdk", Some("ThingsSdk")),
        root,
    )
    .unwrap();
    std::fs::write(root.join("consumer.rb"), CONSUMER).unwrap();
    let server = Server::start();
    checked(
        Command::new(suspect_codegen::toolchain::require("ruby"))
            .args(["-w", "-I", "ruby/lib", "consumer.rb"])
            .env("THINGS_SERVER", &server.url),
        root,
    );
    server.assert_requests();
    checked(
        Command::new(suspect_codegen::toolchain::require("ruby")).args([
            "-I",
            "ruby/lib",
            "ruby/examples/contract_examples.rb",
        ]),
        root,
    );
}

#[test]
fn the_readme_shows_the_option_and_inputs_lose_the_headers() {
    let files = generate(Backend::RubyHttp, "things_sdk", Some("ThingsSdk"));
    let content = |path: &str| &files.iter().find(|file| file.path == path).unwrap().content;
    let readme = content("ruby/README.md");
    assert!(
        readme.contains("parameters: ThingsSdk::ClientParameters.new(client_id: \"abc123\")"),
        "{readme}"
    );
    let signatures = content("ruby/sig/things_sdk.rbs");
    assert_eq!(
        signatures.matches("?parameters: ClientParameters,").count(),
        2
    );
    assert!(!files.iter().any(|file| file.content.contains("x_product")));
}
