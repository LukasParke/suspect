//! Timeouts and retries of the C++ client, against a server that fails.

use std::process::Command;

use suspect_codegen::{backend::Backend, write_files};

use crate::retries::{Server, checked, defaults, generate};

const PROJECT: &str = "cmake_minimum_required(VERSION 3.24)
project(consumer CXX)
set(SUSPECT_SDK_WARNINGS_AS_ERRORS ON)
add_subdirectory(${CMAKE_CURRENT_SOURCE_DIR}/cpp sdk)
add_executable(consumer consumer.cpp)
target_link_libraries(consumer PRIVATE retry_sdk::retry_sdk)
";
const CONSUMER: &str = r#"
#include <cstdlib>
#include <iostream>
#include <retry_sdk/sdk.hpp>

using namespace retry_sdk;
void check(bool condition, int line) { if (!condition) { std::cerr << "line " << line << '\n'; std::exit(1); } }
#define CHECK(condition) check((condition), __LINE__)
Client client(ClientOptions options = {}) {
    options.server_url = std::getenv("RETRY_SERVER");
    auto result = Client::with_curl({}, std::move(options));
    CHECK(static_cast<bool>(result));
    return std::move(result).value();
}
template <class Outcome> bool busy(const Outcome& outcome) {
    return !outcome && std::visit([](const auto& error) {
        if constexpr (std::is_same_v<std::decay_t<decltype(error)>, SdkError>) return false;
        else return error.response.status == 503;
    }, outcome.error());
}
template <class Outcome> bool failed(const Outcome& outcome, SdkError::Kind kind) {
    if (outcome) return false;
    const auto* error = std::get_if<SdkError>(&outcome.error());
    return error && error->kind == kind;
}
template <class Outcome> bool answered(const Outcome& outcome, std::string_view attempts) {
    return outcome && std::get<0>(outcome.value()).data.attempts.token() == attempts;
}

int main(int, char** arguments) {
    if (std::string_view(arguments[1]) == "defaults") {
        const auto api = client();
        CHECK(answered(api.get_flaky(), "3"));
        CHECK(answered(api.get_dropped(), "2"));
        CHECK(busy(api.get_down()));
        CHECK(busy(api.get_later()));
        CHECK(busy(api.create_once()));
        CHECK(answered(api.create_again(), "2"));
        CHECK(busy(api.get_once()));
        return 0;
    }
    ClientOptions none; none.max_retries = 0;
    CallOptions once; once.max_retries = 1;
    CHECK(busy(client(none).get_flaky()));
    CHECK(busy(client(none).get_down({}, once)));
    ClientOptions many; many.max_retries = 5;
    CHECK(busy(client(many).create_once()));
    ClientOptions hurried; hurried.timeout = std::chrono::milliseconds(300);
    const auto start = std::chrono::steady_clock::now();
    CHECK(failed(client(hurried).get_slow(), SdkError::Kind::Timeout));
    CHECK(std::chrono::steady_clock::now() - start < std::chrono::seconds(5));
    ClientOptions excessive; excessive.max_retries = 11;
    CHECK(failed(client(excessive).get_down(), SdkError::Kind::Configuration));
}
"#;

#[test]
#[ignore = "requires cmake, a C++20 compiler and libcurl on the test host"]
fn native_calls_time_out_and_repeat_only_what_is_safe() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    write_files(
        &generate(
            Backend::CppHttp,
            "retry_sdk",
            Some("retry_sdk"),
            Some(defaults()),
        ),
        root,
    )
    .unwrap();
    std::fs::write(root.join("CMakeLists.txt"), PROJECT).unwrap();
    std::fs::write(root.join("consumer.cpp"), CONSUMER).unwrap();
    checked(Command::new("cmake").args(["-S", ".", "-B", "build"]), root);
    checked(
        Command::new("cmake").args(["--build", "build", "--parallel", "8"]),
        root,
    );
    let server = Server::start();
    let run = |scenario: &str| {
        checked(
            Command::new(root.join("build/consumer"))
                .arg(scenario)
                .env("RETRY_SERVER", &server.url),
            root,
        );
    };
    run("defaults");
    server.assert_default_attempts();
    run("options");
    server.assert_option_attempts();
}
