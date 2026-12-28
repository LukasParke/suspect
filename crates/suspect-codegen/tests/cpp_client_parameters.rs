//! Header parameters that the C++ client sends with every call.

use std::process::Command;

use suspect_codegen::{backend::Backend, write_files};

use crate::client_parameters::{Server, generate};
use crate::retries::checked;

const PROJECT: &str = "cmake_minimum_required(VERSION 3.24)
project(consumer CXX)
set(SUSPECT_SDK_WARNINGS_AS_ERRORS ON)
add_subdirectory(${CMAKE_CURRENT_SOURCE_DIR}/cpp sdk)
add_executable(consumer consumer.cpp)
target_link_libraries(consumer PRIVATE things_sdk::things_sdk)
";
const CONSUMER: &str = r#"
#include <cstdlib>
#include <iostream>
#include <things_sdk/sdk.hpp>

using namespace things_sdk;
void check(bool condition, int line) { if (!condition) { std::cerr << "line " << line << '\n'; std::exit(1); } }
#define CHECK(condition) check((condition), __LINE__)
Client client(ClientParameters parameters) {
    ClientOptions options;
    options.server_url = std::getenv("THINGS_SERVER");
    options.parameters = std::move(parameters);
    auto result = Client::with_curl({}, std::move(options));
    CHECK(static_cast<bool>(result));
    return std::move(result).value();
}
template <class Outcome> bool answered(const Outcome& outcome, std::string_view id, std::string_view product) {
    if (!outcome) { std::visit([](const auto& error) { if constexpr (requires { error.message; }) std::cerr << error.message << '\n'; }, outcome.error()); return false; }
    const auto& data = std::get<0>(outcome.value()).data;
    return data.id == id && data.product == product;
}
template <class Outcome> bool refused(const Outcome& outcome, std::string_view reason) {
    if (outcome) return false;
    const auto* error = std::get_if<SdkError>(&outcome.error());
    return error && error->message.find(reason) != std::string::npos;
}

int main() {
    ClientParameters both; both.client_id = "abc"; both.product = "Demo";
    const auto api = client(both);
    CHECK(answered(api.list_things(), "abc", "Demo"));
    CHECK(answered(api.get_open(), "", "Demo"));
    CHECK(answered(api.get_plain(), "", ""));
    const auto bare = client({});
    CHECK(answered(bare.get_open(), "", ""));
    CHECK(refused(bare.list_things(), "client_id is required"));
    ClientParameters broken; broken.client_id = "a\nb";
    CHECK(refused(client(broken).list_things(), "control character"));
}
"#;

#[test]
#[ignore = "requires cmake, a C++20 compiler and libcurl on the test host"]
fn native_calls_carry_the_client_parameters() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    write_files(
        &generate(Backend::CppHttp, "things_sdk", Some("things_sdk")),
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
    checked(
        Command::new(root.join("build/consumer")).env("THINGS_SERVER", &server.url),
        root,
    );
    server.assert_requests();
}

#[test]
fn the_readme_shows_the_option_and_inputs_lose_the_headers() {
    let files = generate(Backend::CppHttp, "things_sdk", Some("things_sdk"));
    let readme = &files
        .iter()
        .find(|file| file.path == "cpp/README.md")
        .unwrap()
        .content;
    assert!(
        readme.contains("options.parameters.client_id = \"abc123\";"),
        "{readme}"
    );
    assert!(!files.iter().any(|file| file.content.contains("x_product")));
}
