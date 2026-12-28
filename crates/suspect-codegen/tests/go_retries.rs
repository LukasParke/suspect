//! Timeouts and retries of the Go client, against a server that fails.

use std::process::Command;

use suspect_codegen::{backend::Backend, write_files};

use crate::retries::{Server, checked, defaults, generate};

const CONSUMER: &str = r#"
package sdk_test

import (
	"context"
	"errors"
	"os"
	"testing"
	"time"

	sdk "example.com/retries"
)

func client(t *testing.T, options sdk.ClientOptions) *sdk.Client {
	options.ServerURL = os.Getenv("RETRY_SERVER")
	client, err := sdk.NewClient(sdk.Credentials{}, options)
	if err != nil {
		t.Fatal(err)
	}
	return client
}

func busy(t *testing.T, err error) {
	t.Helper()
	var failure interface{ StatusCode() int }
	if err == nil || errors.As(err, &failure) && failure.StatusCode() != 503 {
		t.Fatalf("a 503 must reach the caller, got %v", err)
	}
	var transport *sdk.SDKError
	if errors.As(err, &transport) {
		t.Fatalf("a declared error, not %v", err)
	}
}

func TestDefaults(t *testing.T) {
	c, ctx := client(t, sdk.ClientOptions{}), context.Background()
	if r, err := c.GetFlakyData(ctx); err != nil || r.Attempts.String() != "3" {
		t.Fatal(r, err)
	}
	if r, err := c.GetDroppedData(ctx); err != nil || r.Attempts.String() != "2" {
		t.Fatal(r, err)
	}
	_, err := c.GetDown(ctx)
	busy(t, err)
	_, err = c.GetLater(ctx)
	busy(t, err)
	_, err = c.CreateOnce(ctx)
	busy(t, err)
	if r, err := c.CreateAgainData(ctx); err != nil || r.Attempts.String() != "2" {
		t.Fatal(r, err)
	}
	_, err = c.GetOnce(ctx)
	busy(t, err)
}

func TestOptions(t *testing.T) {
	ctx := context.Background()
	_, err := client(t, sdk.ClientOptions{MaxRetries: -1}).GetFlaky(ctx)
	busy(t, err)
	_, err = client(t, sdk.ClientOptions{MaxRetries: 1}).GetDown(ctx)
	busy(t, err)
	_, err = client(t, sdk.ClientOptions{MaxRetries: 5}).CreateOnce(ctx)
	busy(t, err)
	start := time.Now()
	_, err = client(t, sdk.ClientOptions{Timeout: 300 * time.Millisecond}).GetSlow(ctx)
	if !errors.Is(err, context.DeadlineExceeded) || time.Since(start) > 5*time.Second {
		t.Fatal(err)
	}
	if _, err = sdk.NewClient(sdk.Credentials{}, sdk.ClientOptions{MaxRetries: 11}); err == nil {
		t.Fatal("11 retries must be refused")
	}
}
"#;

#[test]
#[ignore = "requires go on the test host"]
fn native_calls_time_out_and_repeat_only_what_is_safe() {
    let directory = tempfile::tempdir().unwrap();
    write_files(
        &generate(
            Backend::GoHttp,
            "example.com/retries",
            None,
            Some(defaults()),
        ),
        directory.path(),
    )
    .unwrap();
    let root = directory.path().join("go");
    std::fs::write(root.join("retries_consumer_test.go"), CONSUMER).unwrap();
    let server = Server::start();
    let run = |test: &str| {
        checked(
            Command::new("go")
                .args(["test", "-count=1", "-run", test, "."])
                .env("GOWORK", "off")
                .env("RETRY_SERVER", &server.url),
            &root,
        );
    };
    run("TestDefaults");
    server.assert_default_attempts();
    run("TestOptions");
    server.assert_option_attempts();
}
