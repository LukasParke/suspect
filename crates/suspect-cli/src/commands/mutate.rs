//! Offline mutation gate for a recorded Arazzo suite.

use std::fs::File;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Context;
use suspect_source::Uri;
use suspect_test::transports::mutation::{self, Verdict};
use suspect_test::{RunAuth, RunOpts};

/// Options for testing whether a suite catches individual response changes.
#[derive(Debug, clap::Args)]
pub struct MutateArgs {
    /// Arazzo workflow document.
    arazzo: PathBuf,
    /// Recorded Suspect Cassette. No requests are sent over the network.
    #[arg(long, value_name = "FILE")]
    cassette: PathBuf,
    /// Maximum number of individual mutations to try (1 to 10000).
    #[arg(long, default_value_t = 100, value_parser = clap::value_parser!(u32).range(1..=10000))]
    max_mutants: u32,
    /// Fail if any change survives or the mutation budget is exhausted.
    #[arg(long)]
    check: bool,
    /// Base URL for resolving paths in the recording.
    #[arg(long)]
    base_url: Option<String>,
    /// Provide a workflow input (repeatable).
    #[arg(long = "input", value_name = "NAME=VALUE")]
    inputs: Vec<String>,
    /// JSON or YAML object of workflow inputs, applied before --input.
    #[arg(long, value_name = "FILE")]
    inputs_file: Option<PathBuf>,
    /// Credentials file used to build the offline requests.
    #[arg(long, value_name = "FILE")]
    credentials: Option<PathBuf>,
    /// Contract checks to run in addition to workflow success criteria.
    #[arg(long, value_enum, value_name = "LEVEL")]
    conformance: Option<crate::ConformanceLevel>,
    /// Also validate requests built by the workflows.
    #[arg(long)]
    check_requests: bool,
    /// Assert JSON Schema format keywords.
    #[arg(long)]
    strict_format: bool,
    /// Output format.
    #[command(flatten)]
    report: crate::Report,
}

/// Run the unmodified suite and then one fresh replay per response mutation.
///
/// # Errors
/// Invalid workflows, recordings, credentials, input bindings or configuration.
pub fn mutate(args: &MutateArgs) -> anyhow::Result<i32> {
    let settings = crate::test_settings(
        &args.arazzo,
        args.base_url.clone(),
        args.credentials.clone(),
        None,
        args.conformance,
    )?;
    let workspace = super::workspace_for_entry(&args.arazzo)?;
    let handle = workspace
        .get(&Uri::from_path(&args.arazzo)?)
        .context("Arazzo document not loaded")?;
    let doc = handle.doc();
    let mut plan = suspect_test::compile_plan(doc, &workspace)?;
    anyhow::ensure!(!plan.workflows.is_empty(), "no workflows to mutate");
    let file = File::open(&args.cassette)
        .with_context(|| format!("cannot open cassette {}", args.cassette.display()))?;
    let (_, entries) = suspect_journal::read_cassette(file)?;
    anyhow::ensure!(!entries.is_empty(), "cassette has no exchanges");
    let inputs = super::inputs::parse_inputs(args.inputs_file.as_deref(), &args.inputs)?;
    super::arazzo_gen::bind_recording(doc, &mut plan, &inputs, Some(&entries))?;
    let auth = super::test::load_credentials(&args.arazzo, settings.credentials.as_deref())?;
    let opts = RunOpts {
        inputs,
        auth: Arc::new(RunAuth::new(auth)),
        conformance: super::conformance(&settings.conformance),
        check_requests: args.check_requests,
        strict_format: args.strict_format,
        ..RunOpts::new(&settings.base_url)
    };
    let report = tokio::runtime::Runtime::new()?.block_on(mutation::run(
        &plan,
        &opts,
        entries,
        args.max_mutants as usize,
    ));
    if args.report.format.is_json() {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print_report(&report);
    }
    if !report.baseline_passed {
        eprintln!(
            "unmodified replay failed; inspect with suspect test run --cassette before mutating"
        );
        return Ok(1);
    }
    anyhow::ensure!(
        report.exercised != 0,
        "suite exercised no recorded HTTP exchanges"
    );
    Ok(i32::from(
        report.inconclusive > 0 || args.check && (report.survived > 0 || report.limited),
    ))
}

fn print_report(report: &mutation::Report) {
    let state = if report.baseline_passed {
        "passed"
    } else {
        "failed"
    };
    println!(
        "baseline {state}: {} recorded exchange(s) exercised, {} unused",
        report.exercised, report.unused
    );
    if !report.baseline_passed {
        return;
    }
    for case in &report.cases {
        let state = match case.verdict {
            Verdict::Detected => "detected",
            Verdict::Survived => "survived",
            Verdict::Inconclusive => "inconclusive",
        };
        println!(
            "  {state:<12} #{}: {}",
            case.exchange,
            case.mutation.escape_debug()
        );
    }
    println!(
        "{} detected, {} survived, {} inconclusive",
        report.detected, report.survived, report.inconclusive
    );
    if report.limited {
        println!("Partial results: increase --max-mutants to test more changes.");
    }
    if report.survived > 0 {
        println!("Review surviving changes and add successCriteria for behavior clients rely on.");
    }
}
