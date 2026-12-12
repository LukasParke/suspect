//! Run the bundled Petstore browse workflow against in-memory replies.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, ensure};
use clap::Args;
use suspect_ref::{DocumentProvider, ProvidedDocument, WorkspaceBuilder};
use suspect_source::Uri;
use suspect_test::transports::{CannedTransport, Match};
use suspect_test::{HttpResponse, TestEvent};

const SPEC: &str = "petstore.openapi.yaml";
const FLOWS: &str = "flows.arazzo.yaml";
const EXAMPLES: [(&str, &str); 2] = [
    (
        SPEC,
        include_str!("../../../../../examples/contract-testing/petstore.openapi.yaml"),
    ),
    (
        FLOWS,
        include_str!("../../../../../examples/contract-testing/flows.arazzo.yaml"),
    ),
];

/// Run the offline Petstore walkthrough, optionally saving its inputs.
#[derive(Debug, Args)]
pub struct DemoArgs {
    /// Preview saving the Petstore spec and Arazzo suite here.
    #[arg(short = 'o', long, value_name = "DIR")]
    pub output: Option<PathBuf>,
    /// Save the example files. Never replaces different existing content.
    #[arg(long, requires = "output")]
    pub yes: bool,
}

/// Executes a passing workflow, breaks the reply, then verifies the repair.
///
/// # Errors
/// The walkthrough cannot reproduce an expected result or export its examples.
pub fn demo(args: &DemoArgs) -> anyhow::Result<i32> {
    let base = Uri::parse("https://demo.invalid/")?;
    let documents = EXAMPLES
        .into_iter()
        .map(|(name, text)| {
            let uri = base.join(name)?;
            Ok(ProvidedDocument::new(uri.clone(), uri, text.as_bytes())?)
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    let workspace = Arc::new(
        WorkspaceBuilder::new()
            .document_provider(Arc::new(DocumentProvider::new(documents)?))
            .build()?,
    );
    workspace.open(base.join(SPEC)?.as_str())?;
    let suite = workspace.open(base.join(FLOWS)?.as_str())?;
    let mut plan = suspect_test::compile_plan(suite.doc(), &workspace)?;
    plan.workflows
        .retain(|workflow| workflow.workflow_id == "browse");

    println!("Petstore · offline contract test");
    println!("List pets, then open the first pet using its returned ID.");
    let runtime = tokio::runtime::Runtime::new()?;
    let valid = r#"{"id":"42","name":"Rex"}"#;
    let broken = r#"{"id":"42"}"#;
    for (step, body) in [
        ("Original", valid),
        ("Remove name", broken),
        ("Restore name", valid),
    ] {
        let transport = CannedTransport::new()
            .route(
                get("/pets"),
                json_reply(r#"{"items":[{"id":"42","name":"Rex"}]}"#),
            )
            .route(get("/pets/42"), json_reply(body));
        let (sender, mut events) = tokio::sync::mpsc::channel(16);
        let (summary, violations) = runtime.block_on(async {
            let collect = async {
                let mut violations = Vec::new();
                while let Some(event) = events.recv().await {
                    if let TestEvent::CriterionFail { crit, actual, .. } = event {
                        violations.push((crit, actual));
                    }
                }
                violations
            };
            tokio::join!(
                suspect_test::run_plan(&plan, base.as_str(), &transport, sender),
                collect
            )
        });
        println!("{step}: GET /pets/42 → 200 {body}");
        if body == broken {
            let (_, message) = violations
                .iter()
                .find(|(check, detail)| check == "response-schema" && detail.contains("name"))
                .context("expected the contract to reject the missing name")?;
            ensure!(
                summary.failed == 1 && summary.passed == 1,
                "unexpected demo result: {summary:?}"
            );
            println!("  FAIL (expected) · {message}");
        } else {
            ensure!(
                summary.passed == 2 && summary.failed == 0,
                "demo workflow failed: {violations:?}"
            );
            println!("  PASS · {} steps", summary.passed);
        }
    }
    if let Some(root) = &args.output {
        let files = EXAMPLES.map(|(path, text)| (PathBuf::from(path), text.to_owned()));
        super::apply(root, &files, args.yes)?;
        if args.yes {
            println!("From {} run: suspect init --from {SPEC}", root.display());
        }
    } else {
        println!("Try the example: suspect demo -o petstore --yes");
        println!("Or preview your own project: suspect init --from openapi.yaml");
    }
    Ok(0)
}

fn get(path: &str) -> Match {
    Match {
        method: Some("GET".to_owned()),
        path_suffix: path.to_owned(),
    }
}

fn json_reply(body: &'static str) -> HttpResponse {
    HttpResponse {
        status: 200,
        headers: vec![("content-type".to_owned(), "application/json".to_owned())],
        body: body.into(),
    }
}
