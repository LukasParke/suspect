//! Timeouts and retries of the C# client, against a server that fails.

use std::process::Command;

use suspect_codegen::{backend::Backend, write_files};

use crate::retries::{Server, checked, defaults, generate};

const PROJECT: &str = r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><OutputType>Exe</OutputType><TargetFramework>net8.0</TargetFramework><Nullable>enable</Nullable><ImplicitUsings>enable</ImplicitUsings><TreatWarningsAsErrors>true</TreatWarningsAsErrors></PropertyGroup><ItemGroup><ProjectReference Include="../csharp/Suspect.csproj" /></ItemGroup></Project>"#;
const CONSUMER: &str = r#"
using System.Diagnostics;
using Retry.Sdk;

var options = new ClientOptions { ServerUrl = Environment.GetEnvironmentVariable("RETRY_SERVER") };
static void Check(bool condition) { if (!condition) throw new InvalidOperationException(); }
static async Task Busy(Func<Task> call)
{
    try { await call(); }
    catch (ApiException error) { Check(error.Response?.Status == 503); return; }
    throw new InvalidOperationException("a declared 503 must reach the caller");
}

if (args[0] == "defaults")
{
    using var client = new Client(new Credentials(), options);
    Check((await client.GetFlakyAsync()).Data.Attempts.ToString() == "3");
    Check((await client.GetDroppedAsync()).Data.Attempts.ToString() == "2");
    await Busy(() => client.GetDownAsync());
    await Busy(() => client.GetLaterAsync());
    await Busy(() => client.CreateOnceAsync());
    Check((await client.CreateAgainAsync()).Data.Attempts.ToString() == "2");
    await Busy(() => client.GetOnceAsync());
    return;
}
using (var client = new Client(new Credentials(), options with { MaxRetries = 0 }))
{
    await Busy(() => client.GetFlakyAsync());
    await Busy(() => client.GetDownAsync(requestOptions: new RequestOptions { MaxRetries = 1 }));
}
using (var client = new Client(new Credentials(), options with { MaxRetries = 5 })) await Busy(() => client.CreateOnceAsync());
var clock = Stopwatch.StartNew();
try
{
    using var client = new Client(new Credentials(), options with { Timeout = TimeSpan.FromMilliseconds(300) });
    await client.GetSlowAsync();
    Check(false);
}
catch (SdkException error) { Check(error.Kind == SdkErrorKind.Timeout && clock.Elapsed < TimeSpan.FromSeconds(5)); }
try { new Client(new Credentials(), options with { MaxRetries = 11 }).Dispose(); }
catch (SdkException) { return; }
throw new InvalidOperationException("11 retries must be refused");
"#;

#[test]
#[ignore = "requires the .NET SDK on the test host"]
fn native_calls_time_out_and_repeat_only_what_is_safe() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    write_files(
        &generate(
            Backend::CsharpHttp,
            "Retry.Sdk",
            Some("Retry.Sdk"),
            Some(defaults()),
        ),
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
    let run = |scenario: &str| {
        checked(
            Command::new("dotnet")
                .args(["built/Consumer.dll", scenario])
                .env("RETRY_SERVER", &server.url),
            root,
        );
    };
    run("defaults");
    server.assert_default_attempts();
    run("options");
    server.assert_option_attempts();
}
