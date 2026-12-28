//! Header parameters that the Python clients send with every call.

use std::process::Command;

use suspect_codegen::{backend::Backend, write_files};

use crate::client_parameters::{Server, generate};
use crate::retries::checked;

const CONSUMER: &str = r#"
import asyncio
import sys
from things_sdk import AsyncClient, Client, ClientParameters, SdkError

url, mode = sys.argv[1:]
parameters = ClientParameters(client_id='abc', product='Demo')


def call(name, options, **arguments):
    if mode == 'sync':
        with Client(server_url=url, **options) as client:
            data = getattr(client, name)(**arguments).data
    else:
        async def run():
            async with AsyncClient(server_url=url, **options) as client:
                return (await getattr(client, name)(**arguments)).data
        data = asyncio.run(run())
    return data.id, data.product


assert call('list_things', {'parameters': parameters}, page='2') == ('abc', 'Demo')
assert call('get_open', {'parameters': parameters}) == ('', 'Demo')
assert call('get_plain', {'parameters': parameters}) == ('', '')
assert call('get_open', {}) == ('', '')
for options, expected in [({}, 'client_id is required'), ({'parameters': ClientParameters(client_id='a\nb')}, 'cannot be sent')]:
    try:
        call('list_things', options)
    except SdkError as error:
        assert expected in str(error), str(error)
    else:
        raise AssertionError('the call must fail')
"#;

#[test]
#[ignore = "requires python3 with httpx on the test host"]
fn native_calls_carry_the_client_parameters() {
    let directory = tempfile::tempdir().unwrap();
    let files = generate(Backend::PythonHttp, "things-sdk", Some("things_sdk"));
    write_files(&files, directory.path()).unwrap();
    std::fs::write(directory.path().join("consumer.py"), CONSUMER).unwrap();
    let python = crate::python_pagination::httpx_interpreter().expect("a python3 with httpx");
    for mode in ["sync", "async"] {
        let server = Server::start();
        checked(
            Command::new(&python)
                .args(["consumer.py", &server.url, mode])
                .env("PYTHONPATH", directory.path().join("python/src")),
            directory.path(),
        );
        server.assert_requests();
    }
    let server = Server::start();
    for arguments in [
        vec!["transport.py"],
        vec!["validated.py", "--server-url", &server.url, "--token", "t"],
        vec![
            "validated.py",
            "--server-url",
            &server.url,
            "--token",
            "t",
            "--async-client",
        ],
    ] {
        checked(
            Command::new(&python)
                .args(arguments)
                .env("PYTHONPATH", directory.path().join("python/src")),
            &directory.path().join("python/examples"),
        );
    }
}

#[test]
fn the_readme_shows_the_option_and_calls_lose_the_headers() {
    let files = generate(Backend::PythonHttp, "things-sdk", Some("things_sdk"));
    let file = |path: &str| &files.iter().find(|file| file.path == path).unwrap().content;
    assert!(
        file("python/README.md")
            .contains("client = Client(parameters=ClientParameters(client_id=\"abc123\"))")
    );
    for recipe in ["async_client", "errors", "quickstart", "transport"] {
        let recipe = file(&format!("python/examples/{recipe}.py"));
        assert!(
            recipe.contains("parameters=ClientParameters(client_id=\"abc123\")"),
            "{recipe}"
        );
    }
    let client = file("python/src/things_sdk/_client.py");
    assert!(
        client.contains("def list_things(\n        self,\n        *,\n        page: "),
        "{client}"
    );
}
