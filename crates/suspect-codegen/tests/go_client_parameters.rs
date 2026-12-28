//! Header parameters that the Go client sends with every call.

use std::process::Command;

use suspect_codegen::{backend::Backend, write_files};

use crate::client_parameters::{Server, generate};
use crate::retries::checked;

const CONSUMER: &str = r#"
package sdk_test

import (
	"context"
	"os"
	"strings"
	"testing"

	sdk "example.com/things"
)

func client(t *testing.T, parameters sdk.ClientParameters) *sdk.Client {
	client, err := sdk.NewClient(sdk.Credentials{}, sdk.ClientOptions{ServerURL: os.Getenv("THINGS_SERVER"), Parameters: parameters})
	if err != nil {
		t.Fatal(err)
	}
	return client
}

func TestParameters(t *testing.T) {
	ctx := context.Background()
	c := client(t, sdk.ClientParameters{ClientId: "abc", Product: "Demo"})
	if r, err := c.ListThingsData(ctx); err != nil || r.Id != "abc" || r.Product != "Demo" {
		t.Fatal(r, err)
	}
	if r, err := c.GetOpenData(ctx); err != nil || r.Id != "" || r.Product != "Demo" {
		t.Fatal(r, err)
	}
	if r, err := c.GetPlainData(ctx); err != nil || r.Id != "" || r.Product != "" {
		t.Fatal(r, err)
	}
	bare := client(t, sdk.ClientParameters{})
	if r, err := bare.GetOpenData(ctx); err != nil || r.Product != "" {
		t.Fatal(r, err)
	}
	if _, err := bare.ListThings(ctx); err == nil || !strings.Contains(err.Error(), "ClientId is required") {
		t.Fatal(err)
	}
	if _, err := client(t, sdk.ClientParameters{ClientId: "a\nb"}).ListThings(ctx); err == nil || !strings.Contains(err.Error(), "control character") {
		t.Fatal(err)
	}
}
"#;

#[test]
#[ignore = "requires go on the test host"]
fn native_calls_carry_the_client_parameters() {
    let directory = tempfile::tempdir().unwrap();
    let files = generate(Backend::GoHttp, "example.com/things", None);
    write_files(&files, directory.path()).unwrap();
    let root = directory.path().join("go");
    std::fs::write(root.join("things_consumer_test.go"), CONSUMER).unwrap();
    let server = Server::start();
    let run = |arguments: &[&str]| {
        checked(
            Command::new("go")
                .args(arguments)
                .env("GOWORK", "off")
                .env("THINGS_SERVER", &server.url),
            &root,
        )
    };
    run(&["vet", "./..."]);
    run(&["test", "-count=1", "-run", "TestParameters", "."]);
    server.assert_requests();
    assert_eq!(run(&["fmt", "client_parameters.go", "http_runtime.go"]), "");
}

#[test]
fn the_readme_shows_the_option_and_inputs_lose_the_headers() {
    let files = generate(Backend::GoHttp, "example.com/things", None);
    let file = |path: &str| &files.iter().find(|file| file.path == path).unwrap().content;
    assert!(
        file("go/README.md").contains("Parameters: sdk.ClientParameters{ClientId: \"abc123\"},")
    );
    assert!(!file("go/operations.go").contains("SetXClientId"));
}
