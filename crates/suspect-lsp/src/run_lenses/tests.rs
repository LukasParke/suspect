//! Tests for run lenses and the workflow-run core against a canned
//! transport.

use super::*;
use suspect_low::LowDoc;
use suspect_source::Source;
use suspect_test::transports::{CannedTransport, Match};
use suspect_test::{HttpResponse, OpKey};

const ARAZZO: &str = r#"
arazzo: 1.0.0
info:
  title: flows
  version: "1.0"
sourceDescriptions:
  - name: petstore
    url: spec.yaml
workflows:
  - workflowId: create-and-fetch
    steps:
      - stepId: create-pet
        operationId: createPet
        successCriteria:
          - condition: '{$statusCode} == 201'
  - workflowId: cleanup-user
    steps:
      - stepId: delete-user
        successCriteria:
          - condition: '{$statusCode} == 204'
"#;

fn arazzo_doc() -> LowDoc {
    LowDoc::parse(
        "mem://flow.arazzo.yaml".into(),
        Source::from_vec(ARAZZO.as_bytes().to_vec()),
    )
}

#[test]
fn one_run_lens_per_workflow_with_command_and_args() {
    let doc = arazzo_doc();
    let lenses = run_lenses(&doc);
    assert_eq!(lenses.len(), 2);

    assert_eq!(
        lenses[0].command.as_ref().unwrap().title,
        "▶ Run create-and-fetch"
    );
    let cmd = lenses[0].command.as_ref().unwrap();
    assert_eq!(cmd.command, RUN_WORKFLOW_COMMAND);
    let args = cmd.arguments.as_ref().unwrap();
    assert_eq!(args[0], serde_json::json!("mem://flow.arazzo.yaml"));
    assert_eq!(args[1], serde_json::json!("create-and-fetch"));

    // Anchored at the workflowId key line of each workflow.
    assert!(lenses[0].range.start.line < lenses[1].range.start.line);

    // Non-Arazzo documents get no run lenses.
    let oas = LowDoc::parse(
        "mem://spec.yaml".into(),
        Source::from_vec(b"openapi: 3.1.0\ninfo: {title: t, version: '1'}\n".to_vec()),
    );
    assert!(run_lenses(&oas).is_empty());
}

/// The schema table of a description with no schemas, for a plan built by
/// hand.
fn contracts() -> Vec<std::sync::Arc<suspect_test::Schemas>> {
    vec![std::sync::Arc::new(suspect_test::Schemas::default())]
}

/// A single-step workflow whose criterion range points at the fixture's
/// condition string (`condition: '{$statusCode} == 201'`).
fn failing_plan(range: std::ops::Range<usize>) -> WfPlan {
    WfPlan {
        workflow_id: "create-and-fetch".to_owned(),
        inputs: Default::default(),
        input_defaults: Default::default(),
        steps: vec![suspect_test::StepPlan {
            step_id: "create-pet".to_owned(),
            operation: OpKey {
                method: suspect_ir::Method::Post,
                path: "/pets".to_owned(),
            },
            parameters: Vec::new(),
            request_body: None,
            request_content_type: None,
            success: vec![suspect_test::CriterionPlan {
                kind: suspect_test::CriterionKind::Equals {
                    pointer: None,
                    expected: suspect_test::Expected::Literal(serde_json::json!(201)),
                },
                range,
            }],
            outputs: Vec::new(),
            on_failure: Vec::new(),
            on_success: Vec::new(),
            timeout_ms: None,
            message: None,
            workflow_call: None,
            depends_on: Vec::new(),
            workflow_depends_on: Vec::new(),
            security: Vec::new(),
            // An operation of the (empty) description below that declares
            // no responses: only the criterion decides.
            responses: Vec::new(),
            ir_operation: None,
            contract: Some(0),
            accept: "application/json".to_owned(),
            body_pointers: Vec::new(),
            think: None,
        }],
        depends_on: Vec::new(),
        outputs: Vec::new(),
    }
}

#[tokio::test]
async fn core_reports_failure_anchored_at_recorded_range() {
    let recorded = 210..236;
    let wf = failing_plan(recorded.clone());
    let http = CannedTransport::new().route(
        Match {
            method: None,
            path_suffix: "/pets".to_owned(),
        },
        HttpResponse {
            status: 500,
            headers: Vec::new(),
            body: bytes::Bytes::from_static(b"boom"),
        },
    );

    let (summary, failures) = run_workflow_core(
        &wf,
        &contracts(),
        suspect_test::Conformance::Strict,
        "http://api.test",
        &http,
        None,
    )
    .await;
    assert_eq!(summary.passed, 0);
    assert_eq!(summary.failed, 1);
    assert_eq!(failures.len(), 1);
    let f = &failures[0];
    assert_eq!(f.step_id, "create-pet");
    assert_eq!(f.crit, "statusCode == 201");

    // The diagnostic anchors at the criterion's recorded source range.
    let doc = arazzo_doc();
    let diags = failures_to_diagnostics(
        &wf,
        &failures,
        doc.inner().bytes(),
        doc.inner().line_index(),
    );
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].source.as_deref(), Some("suspect-test"));
    assert_eq!(
        diags[0].message,
        format!("expected {}, got {}", f.expected, f.actual)
    );
    let li = doc.inner().line_index();
    let want_start = super::super::state::lsp_range(doc.inner().bytes(), li, recorded).start;
    assert_eq!(diags[0].range.start, want_start);
}

#[tokio::test]
async fn core_passing_run_yields_no_diagnostics() {
    let wf = failing_plan(10..30);
    let http = CannedTransport::new().route(
        Match {
            method: Some("POST".to_owned()),
            path_suffix: "/pets".to_owned(),
        },
        HttpResponse {
            status: 201,
            headers: Vec::new(),
            body: bytes::Bytes::from_static(b"{\"id\":7}"),
        },
    );

    // Events mirror through to a second channel so progress streaming is
    // exercised too.
    let (mirror, mut mirror_rx) = tokio::sync::mpsc::channel::<TestEvent>(64);
    let drainer = tokio::spawn(async move {
        let mut seen = Vec::new();
        while let Some(ev) = mirror_rx.recv().await {
            seen.push(ev);
        }
        seen
    });
    let (summary, failures) = run_workflow_core(
        &wf,
        &contracts(),
        suspect_test::Conformance::Strict,
        "http://api.test",
        &http,
        Some(&mirror),
    )
    .await;
    drop(mirror);
    let mirrored = drainer.await.unwrap();

    assert_eq!(summary.failed, 0);
    assert_eq!(summary.passed, 1);
    assert!(failures.is_empty());

    let doc = arazzo_doc();
    let diags = failures_to_diagnostics(
        &wf,
        &failures,
        doc.inner().bytes(),
        doc.inner().line_index(),
    );
    assert!(diags.is_empty());
    assert!(
        mirrored
            .iter()
            .any(|ev| matches!(ev, TestEvent::RunDone { .. }))
    );
}

#[test]
fn failure_range_falls_back_for_transport_errors() {
    let wf = failing_plan(5..9);
    let f = CriterionFailure {
        step_id: "create-pet".to_owned(),
        crit: "transport".to_owned(),
        expected: "an HTTP response".to_owned(),
        actual: "connection refused".to_owned(),
    };
    assert_eq!(failure_range(&wf, &f), 0..0);
}

/// A retry replaces the attempt it retries, not what an earlier run of the
/// same step failed before a goto ran it again.
#[test]
fn a_retry_replaces_only_the_attempt_in_progress() {
    let started = |step: &str| TestEvent::StepStarted {
        wf: "w".to_owned(),
        step: step.to_owned(),
    };
    let failed = |step: &str, actual: &str| TestEvent::CriterionFail {
        wf: "w".to_owned(),
        step: step.to_owned(),
        crit: "$statusCode == 202".to_owned(),
        expected: "202".to_owned(),
        actual: actual.to_owned(),
    };
    let retried = |step: &str| TestEvent::StepRetried {
        wf: "w".to_owned(),
        step: step.to_owned(),
        attempt: 1,
        limit: 2,
        delay_ms: 0,
    };
    // `work` fails with 500 and a goto runs the workflow again; its second
    // run fails with 503, is retried and passes. `other` fails throughout.
    let events = [
        started("other"),
        failed("other", "400"),
        started("work"),
        failed("work", "500"),
        started("work"),
        failed("work", "503"),
        retried("work"),
        started("work"),
    ];
    let reported: Vec<(String, String)> = reported_failures(&events)
        .into_iter()
        .map(|failure| (failure.step_id, failure.actual))
        .collect();
    assert_eq!(
        reported,
        [
            ("other".to_owned(), "400".to_owned()),
            ("work".to_owned(), "500".to_owned())
        ]
    );
}
