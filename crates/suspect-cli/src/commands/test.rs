//! `suspect test run` — compile Arazzo suites and execute them against a
//! live server or a recorded cassette.
//!
//! One invocation runs any number of Arazzo documents as one gate: each
//! document is compiled against the OpenAPI descriptions it names, its
//! workflows run, and every reply is held to the declared contract at the
//! configured [`Conformance`] level. The exit code is `1` when any step of
//! any document fails.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::http::LiveTransport;
use suspect_journal::Journal;
use suspect_source::Uri;
use suspect_test::coverage::{CoverageTracker, TeeObserver};
use suspect_test::reporters::{self, Case};
use suspect_test::transports::ReplayTransport;
use suspect_test::{
    Conformance, EventObserver, HttpClient, RunAuth, RunOpts, RunSummary, TestEvent,
};

/// File-name endings that mark a document as an Arazzo suite when a
/// directory is searched.
const SUITE_SUFFIXES: [&str; 3] = [".arazzo.yaml", ".arazzo.yml", ".arazzo.json"];

/// How every document of one `suspect test run` invocation is run.
#[derive(Debug, Clone, Copy)]
pub struct Suite<'a> {
    /// Base URL prepended to operation paths.
    pub base_url: &'a str,
    /// Run only workflows whose id contains this substring.
    pub filter: Option<&'a str>,
    /// Workflow inputs supplied to every workflow that declares them.
    pub inputs: &'a serde_json::Map<String, serde_json::Value>,
    /// Run offline against this recorded cassette instead of live HTTP.
    pub cassette: Option<&'a Path>,
    /// Print the event stream as one JSON object per line.
    pub ndjson: bool,
    /// Message broker directory for Arazzo 1.1 AsyncAPI steps.
    pub message_broker: Option<&'a Path>,
    /// Credentials file; `None` discovers `.suspect/credentials.json`.
    pub credentials: Option<&'a Path>,
    /// Append the run summary to this journal file.
    pub journal: Option<&'a Path>,
    /// How much of the declared response contract each reply is held to.
    pub conformance: Conformance,
    /// Validate every outbound HTTP request against its declared OpenAPI
    /// parameters and request body schema.
    pub check_requests: bool,
    /// Assert JSON Schema `format` keywords (`uuid`, `email`, `date-time`,
    /// `uri`, `ipv4`, `ipv6`) during contract validation.
    pub strict_format: bool,
    /// Print OpenAPI operation and response-status coverage summary.
    pub coverage: bool,
    /// Write machine-readable JSON contract coverage report here.
    pub coverage_file: Option<&'a Path>,
    /// Minimum required operation coverage percentage (`0..=100`); exit 1 when
    /// coverage falls below this threshold.
    pub min_coverage: Option<f64>,
}

/// Parses `--input name=value` flags into a workflow input map: each value
/// is parsed as JSON when it parses, else taken as a string.
///
/// # Errors
/// Returns an error for a flag without `=` or with an empty name.
pub fn parse_inputs(raw: &[String]) -> anyhow::Result<serde_json::Map<String, serde_json::Value>> {
    super::inputs::parse_inputs(None, raw)
}

/// Resolves the credentials a run injects, the way every testing flow
/// does: an explicit file wins; otherwise `SUSPECT_CREDENTIALS`; otherwise
/// `.suspect/credentials.json` discovered by walking up from the Arazzo
/// document. No file is a valid state — workflows whose operations declare
/// no security run fine without one — reported distinctly from a file that
/// exists but fails to load.
///
/// # Errors
/// Propagates a credentials file that cannot be read, parsed or
/// interpolated.
pub fn load_credentials(
    arazzo: &Path,
    credentials: Option<&Path>,
) -> anyhow::Result<suspect_test::auth::AuthConfig> {
    let auth = match credentials {
        Some(path) => Some(
            suspect_test::auth::load_credentials_file(path).map_err(|e| anyhow::anyhow!("{e}"))?,
        ),
        // `test.credentials` (and `SUSPECT_CREDENTIALS`) arrive as
        // `credentials`, resolved by the caller.
        None => suspect_test::auth::discover_credentials(arazzo.parent().unwrap_or(Path::new(".")))
            .map(|path| {
                suspect_test::auth::load_credentials_file(&path).map_err(|e| anyhow::anyhow!("{e}"))
            })
            .transpose()?,
    };
    Ok(auth.unwrap_or_default())
}

/// The Arazzo documents `targets` name: each file as given, and every
/// suite document under each directory (searched recursively, hidden
/// entries skipped), in a stable order.
///
/// # Errors
/// A directory that holds no suite document, or one that cannot be read.
pub fn discover(targets: &[PathBuf]) -> anyhow::Result<Vec<PathBuf>> {
    let mut documents = Vec::new();
    for target in targets {
        if !target.is_dir() {
            documents.push(target.clone());
            continue;
        }
        let mut found = Vec::new();
        collect_suites(target, &mut found)?;
        if found.is_empty() {
            anyhow::bail!(
                "no Arazzo documents (*{}) under {}",
                SUITE_SUFFIXES.join(", *"),
                target.display()
            );
        }
        found.sort();
        documents.extend(found);
    }
    Ok(documents)
}

fn collect_suites(directory: &Path, found: &mut Vec<PathBuf>) -> anyhow::Result<()> {
    let entries = std::fs::read_dir(directory)
        .map_err(|e| anyhow::anyhow!("cannot read {}: {e}", directory.display()))?;
    for entry in entries {
        let entry =
            entry.map_err(|e| anyhow::anyhow!("cannot read {}: {e}", directory.display()))?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            collect_suites(&path, found)?;
        } else if SUITE_SUFFIXES.iter().any(|suffix| name.ends_with(suffix)) {
            found.push(path);
        }
    }
    Ok(())
}

/// A path as reports show it: as given, with `/` separators.
fn shown(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    text.strip_prefix("./").map_or(text.clone(), str::to_owned)
}

/// Runs one Arazzo document with the default reports: no report files,
/// strict conformance. The entry point of the project and CI stages.
///
/// # Errors
/// As [`run`].
#[allow(clippy::too_many_arguments)]
pub fn test_with_messages(
    arazzo: &Path,
    base_url: &str,
    filter: Option<&str>,
    inputs: &serde_json::Map<String, serde_json::Value>,
    offline_cassette: Option<&Path>,
    ndjson: bool,
    message_broker: Option<&Path>,
    credentials: Option<&Path>,
    journal: Option<&Path>,
    conformance: Conformance,
) -> anyhow::Result<i32> {
    run(
        &[arazzo.to_path_buf()],
        &Suite {
            base_url,
            filter,
            inputs,
            cassette: offline_cassette,
            ndjson,
            message_broker,
            credentials,
            journal,
            conformance,
            check_requests: false,
            strict_format: false,
            coverage: false,
            coverage_file: None,
            min_coverage: None,
        },
        &crate::ReportFiles::default(),
    )
}

/// Runs every document `targets` name as one gate and writes the requested
/// report files.
///
/// Returns `0` when every step of every document passed, `1` when any
/// failed (or when `--min-coverage` is not met), and `2` when nothing could
/// run: no document, or no workflow matching the filter.
///
/// # Errors
/// Propagates workspace/plan compilation failures and transport setup
/// errors; assertion failures surface through the exit code instead.
pub fn run(
    targets: &[PathBuf],
    suite: &Suite<'_>,
    report_files: &crate::ReportFiles,
) -> anyhow::Result<i32> {
    let documents = match discover(targets) {
        Ok(documents) => documents,
        Err(error) => {
            eprintln!("{error}");
            return Ok(2);
        }
    };
    let several = documents.len() > 1;
    let mut total = RunSummary::default();
    let mut cases: Vec<Case> = Vec::new();
    let total_coverage = CoverageTracker::default();
    let mut ran = 0usize;
    for document in &documents {
        let name = shown(document);
        if several && !suite.ndjson {
            println!("== {name} ==");
        }
        let Some((summary, document_cases, doc_coverage)) = run_document(document, suite)? else {
            continue;
        };
        ran += 1;
        total.passed += summary.passed;
        total.failed += summary.failed;
        total.skipped += summary.skipped;
        total.duration_ms += summary.duration_ms;
        total_coverage.merge_from(&doc_coverage);
        cases.extend(document_cases.into_iter().map(|case| Case {
            // Workflow ids are unique per document, not across documents.
            suite: if several {
                format!("{name}: {}", case.suite)
            } else {
                case.suite
            },
            ..case
        }));
    }
    if ran == 0 {
        eprintln!(
            "no workflows matched filter {:?}",
            suite.filter.unwrap_or("")
        );
        return Ok(2);
    }
    if several && !suite.ndjson {
        println!(
            "total: {} passed, {} failed, {} skipped across {ran} documents",
            total.passed, total.failed, total.skipped
        );
    }

    let cov_report = total_coverage.report();
    let want_cov_print = (suite.coverage || suite.min_coverage.is_some()) && !suite.ndjson;
    if want_cov_print {
        print!("{}", cov_report.render_console());
    }
    if let Some(path) = suite.coverage_file {
        crate::args::write_report(path, &(serde_json::to_string_pretty(&cov_report)? + "\n"))?;
    }
    let mut coverage_failed = false;
    if let Some(min) = suite.min_coverage
        && cov_report.operation_coverage_pct < min
    {
        eprintln!(
            "coverage gate failed: {:.1}% operation coverage < required {:.1}%",
            cov_report.operation_coverage_pct, min
        );
        coverage_failed = true;
    }

    let mut journal = Journal::new(super::run_sink(suite.journal, suite.ndjson)?);
    let [passed, failed, skipped] = [total.passed, total.failed, total.skipped];
    journal.run_summary(
        "test",
        u32::try_from(passed).unwrap_or(u32::MAX),
        u32::try_from(failed).unwrap_or(u32::MAX),
        u32::try_from(skipped).unwrap_or(u32::MAX),
        total.duration_ms as f64,
    );
    journal.flush()?;
    let report_name = match documents.as_slice() {
        [only] => shown(only),
        _ => "suspect test run".to_owned(),
    };
    report_files.write("test", &report_name, &total, &cases)?;
    Ok(i32::from(total.failed > 0 || coverage_failed))
}

/// Compiles and runs one document. `None` when the filter leaves it no
/// workflow to run.
fn run_document(
    arazzo: &Path,
    suite: &Suite<'_>,
) -> anyhow::Result<Option<(RunSummary, Vec<Case>, CoverageTracker)>> {
    let auth = load_credentials(arazzo, suite.credentials)?;
    let ws = super::workspace_for_entry(arazzo)?;
    let uri = Uri::from_path(arazzo)?;
    let handle = ws
        .get(&uri)
        .ok_or_else(|| anyhow::anyhow!("arazzo document not loaded"))?;
    let doc = handle.doc();
    let mut plan = suspect_test::compile_plan(doc, &ws)?;
    if let Some(want) = suite.filter {
        plan.workflows.retain(|wf| wf.workflow_id.contains(want));
    }
    if plan.workflows.is_empty() {
        return Ok(None);
    }

    let recording = suite
        .cassette
        .map(|path| -> anyhow::Result<_> {
            let file = std::fs::File::open(path).map_err(|error| {
                anyhow::anyhow!("cannot open cassette {}: {error}", path.display())
            })?;
            Ok(suspect_journal::read_cassette(file)?.1)
        })
        .transpose()?;
    let strict_query =
        super::arazzo_gen::bind_recording(doc, &mut plan, suite.inputs, recording.as_deref())?;
    let opts = RunOpts {
        inputs: suite.inputs.clone(),
        auth: Arc::new(RunAuth::new(auth)),
        conformance: suite.conformance,
        check_requests: suite.check_requests,
        strict_format: suite.strict_format,
        ..RunOpts::new(suite.base_url)
    };
    let tracker = CoverageTracker::from_plan(&plan);
    let ndjson = suite.ndjson;
    let rt = tokio::runtime::Runtime::new()?;
    let (summary, events) = rt.block_on(async {
        let http: Arc<dyn HttpClient> = match recording {
            Some(entries) if strict_query => {
                Arc::new(ReplayTransport::new(entries).with_strict_query())
            }
            Some(entries) => Arc::new(ReplayTransport::new(entries)),
            None => Arc::new(LiveTransport::new(std::time::Duration::from_secs(30))?),
        };
        let broker: Option<Arc<dyn suspect_test::messaging::MessageTransport>> =
            match suite.message_broker {
                Some(dir) => Some(Arc::new(
                    suspect_test::messaging::FileBroker::open(dir)
                        .map_err(|e| anyhow::anyhow!("{e}"))?,
                )),
                None => None,
            };
        let (tx, mut rx) = tokio::sync::mpsc::channel::<TestEvent>(256);
        let drainer = tokio::spawn(async move {
            let mut events = Vec::new();
            while let Some(event) = rx.recv().await {
                if ndjson {
                    println!(
                        "{}",
                        serde_json::to_string(&event).unwrap_or_else(|_| "{}".to_owned())
                    );
                } else {
                    println!("{}", reporters::event_line(&event));
                }
                events.push(event);
            }
            events
        });
        let event_obs = EventObserver(tx.clone());
        let tee = TeeObserver {
            first: &event_obs,
            second: &tracker,
        };
        let summary = suspect_test::run_plan_observed_with_broker(
            &plan,
            &opts,
            http.as_ref(),
            broker.as_deref(),
            &tee,
        )
        .await;
        let _ = tx
            .send(TestEvent::RunDone {
                passed: summary.passed,
                failed: summary.failed,
            })
            .await;
        drop(event_obs);
        drop(tx);
        let events = drainer
            .await
            .map_err(|e| anyhow::anyhow!("drainer panicked: {e}"))?;
        Ok::<_, anyhow::Error>((summary, events))
    })?;
    if !ndjson {
        print!("{}", reporters::console(&summary, &events));
    }
    Ok(Some((
        summary,
        reporters::workflow_cases(&plan, &events),
        tracker,
    )))
}
