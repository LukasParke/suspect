//! Header parameters that the C# client sends with every call.

use std::process::Command;

use suspect_codegen::{backend::Backend, write_files};

use crate::client_parameters::{Server, generate};
use crate::retries::checked;

const PROJECT: &str = r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><OutputType>Exe</OutputType><TargetFramework>net8.0</TargetFramework><Nullable>enable</Nullable><ImplicitUsings>enable</ImplicitUsings><TreatWarningsAsErrors>true</TreatWarningsAsErrors></PropertyGroup><ItemGroup><ProjectReference Include="../csharp/Suspect.csproj" /></ItemGroup></Project>"#;
const CONSUMER: &str = r#"
using Things.Sdk;

static Client Create(ClientParameters parameters) => new(new Credentials(), new ClientOptions { ServerUrl = Environment.GetEnvironmentVariable("THINGS_SERVER"), Parameters = parameters });
static void Check(bool condition) { if (!condition) throw new InvalidOperationException(); }
static async Task Refused(Client client, string reason)
{
    try { await client.ListThingsAsync(); }
    catch (SdkException error) { if (!error.Message.Contains(reason)) throw; return; }
    throw new InvalidOperationException("the call must fail: " + reason);
}

using (var client = Create(new ClientParameters { ClientId = "abc", Product = "Demo" }))
{
    var things = (await client.ListThingsAsync()).Data;
    Check(things.Id == "abc" && things.Product == "Demo");
    Check((await client.GetOpenAsync()).Data.Product == "Demo");
    var plain = (await client.GetPlainAsync()).Data;
    Check(plain.Id == "" && plain.Product == "");
}
using (var client = Create(new ClientParameters()))
{
    Check((await client.GetOpenAsync()).Data.Product == "");
    await Refused(client, "ClientId is required");
}
using (var client = Create(new ClientParameters { ClientId = "a\nb" })) await Refused(client, "control character");
"#;

#[test]
#[ignore = "requires the .NET SDK on the test host"]
fn native_calls_carry_the_client_parameters() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    write_files(
        &generate(Backend::CsharpHttp, "Things.Sdk", Some("Things.Sdk")),
        root,
    )
    .unwrap();
    let consumer = root.join("consumer");
    std::fs::create_dir(&consumer).unwrap();
    std::fs::write(consumer.join("Consumer.csproj"), PROJECT).unwrap();
    std::fs::write(consumer.join("Program.cs"), CONSUMER).unwrap();
    checked(
        Command::new("dotnet")
            .args(["build", "-v", "q", "-nologo", "-o", "../built"])
            .env("DOTNET_CLI_HOME", root.join("home"))
            .env("DOTNET_GENERATE_ASPNET_CERTIFICATE", "false"),
        &consumer,
    );
    let server = Server::start();
    checked(
        Command::new("dotnet")
            .arg("built/Consumer.dll")
            .env("THINGS_SERVER", &server.url),
        root,
    );
    server.assert_requests();
    checked(
        Command::new("dotnet")
            .args(["run", "--project", "examples/Examples.csproj", "-v", "q"])
            .env("DOTNET_CLI_HOME", root.join("home")),
        &root.join("csharp"),
    );
}

#[test]
fn the_readme_shows_the_option_and_inputs_lose_the_headers() {
    let files = generate(Backend::CsharpHttp, "Things.Sdk", Some("Things.Sdk"));
    let readme = &files
        .iter()
        .find(|file| file.path == "csharp/README.md")
        .unwrap()
        .content;
    assert!(
        readme.contains(
            "new ClientOptions { Parameters = new ClientParameters { ClientId = \"abc123\" } }"
        ),
        "{readme}"
    );
    assert!(!files.iter().any(|file| file.content.contains("XProduct")));
}
