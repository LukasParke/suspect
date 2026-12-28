//! Retries and timeouts of the Python clients, against a server that fails.

use std::{path::Path, process::Command};

use suspect_codegen::{backend::Backend, write_files};

use crate::retries::{SLOW, Server, checked, defaults, generate};

const CONSUMER: &str = r#"
import asyncio
import inspect
import sys
import time
from retry_sdk import ApiError, AsyncClient, Client, SdkError

url, mode, scenario = sys.argv[1:]


class Calls:
    """One client per call, sync or async, so both run the same checks."""

    def __init__(self, **options):
        self.options = options

    def __getattr__(self, name):
        def call():
            if mode == 'sync':
                with Client(server_url=url, **self.options) as client:
                    return getattr(client, name)()

            async def run():
                async with AsyncClient(server_url=url, **self.options) as client:
                    return await getattr(client, name)()
            return asyncio.run(run())
        return call


def failed(call, error_type, check):
    try:
        call()
    except error_type as error:
        assert check(error), repr(error)
    else:
        raise AssertionError('the call must fail')


def busy(error):
    return error.status == 503


calls = Calls()
if scenario == 'defaults':
    assert calls.get_flaky().data.attempts == 3
    assert calls.get_dropped().data.attempts == 2
    failed(calls.get_down, ApiError, busy)
    failed(calls.get_later, ApiError, busy)
    failed(calls.create_once, ApiError, busy)
    assert calls.create_again().data.attempts == 2
    failed(calls.get_once, ApiError, busy)
else:
    failed(Calls(max_retries=0).get_flaky, ApiError, busy)
    failed(Calls(max_retries=1).get_down, ApiError, busy)
    failed(Calls(max_retries=5).create_once, ApiError, busy)
    start = time.monotonic()
    failed(Calls(timeout=0.3).get_slow, SdkError, lambda error: error.kind == 'timeout')
    assert time.monotonic() - start < 5
    failed(Calls(max_retries=11).get_flaky, ValueError, lambda error: 'max_retries' in str(error))
"#;

#[test]
#[ignore = "requires python3 with httpx on the test host"]
fn native_calls_repeat_only_what_is_safe() {
    let directory = tempfile::tempdir().unwrap();
    let files = generate(
        Backend::PythonHttp,
        "retry-sdk",
        Some("retry_sdk"),
        Some(defaults()),
    );
    write_files(&files, directory.path()).unwrap();
    std::fs::write(directory.path().join("consumer.py"), CONSUMER).unwrap();
    let python = crate::python_pagination::httpx_interpreter().expect("a python3 with httpx");
    let run = |server: &Server, mode: &str, scenario: &str| {
        checked(
            Command::new(&python)
                .args(["consumer.py", &server.url, mode, scenario])
                .env("PYTHONPATH", directory.path().join("python/src")),
            Path::new(directory.path()),
        );
    };
    for mode in ["sync", "async"] {
        let server = Server::start();
        run(&server, mode, "defaults");
        server.assert_default_attempts();
        run(&server, mode, "options");
        let mut received = server.take();
        // The timed-out call isn't sent again.
        assert_eq!(received.remove(SLOW), Some(1), "{mode}");
        assert_eq!(
            received,
            [("getFlaky", 1), ("getDown", 2), ("createOnce", 1)]
                .map(|(id, count)| (id.to_owned(), count))
                .into(),
            "{mode}"
        );
    }
}
