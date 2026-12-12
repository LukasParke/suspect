//! Measure contract scenarios exercised by cassettes and generate targeted workflows.

mod scenarios;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use clap::Args;
use serde::Serialize;
use serde_json::{Value, json};
use suspect_ir::contract::{Contract, ContractSeverity};
use suspect_ir::{IrSpec, Method, OpSelector};
use suspect_journal::{CassetteEntry, Redactor, read_cassette, request_key};
use suspect_runtime::Schemas;
use suspect_source::Uri;
use suspect_test::CoverageTracker;
use suspect_test::arazzo_gen::{render_yaml, standalone_step};

use super::impact::{Outcome, evaluate};

/// Inputs for the offline behavioral coverage report.
#[derive(Debug, Args)]
pub struct GapsArgs {
    /// OpenAPI description under test.
    spec: PathBuf,
    /// Recorded coverage evidence (repeatable). Without it all scenarios start uncovered.
    #[arg(long, value_name = "FILE")]
    cassette: Vec<PathBuf>,
    /// Prioritize operations whose wire behavior changed since this Git revision.
    #[arg(long, value_name = "REF", conflicts_with = "old")]
    baseline: Option<String>,
    /// Previous OpenAPI document instead of a Git revision.
    #[arg(long, value_name = "SPEC")]
    old: Option<PathBuf>,
    /// Write a new Arazzo suite for generatable gaps. Never overwrites a file.
    #[arg(short, long, value_name = "FILE", conflicts_with_all = ["check", "check_changed"])]
    output: Option<PathBuf>,
    /// Fail if any scenarios are uncovered.
    #[arg(long, conflicts_with = "check_changed")]
    check: bool,
    /// Fail for uncovered scenarios on changed operations only (requires --baseline or --old).
    #[arg(long)]
    check_changed: bool,
    /// Human-readable or machine-readable coverage.
    #[command(flatten)]
    report: crate::Report,
}

#[derive(Debug, Default, Serialize)]
struct Metric {
    covered: usize,
    total: usize,
    percent: Option<f64>,
}

impl Metric {
    fn record(&mut self, covered: bool) {
        self.covered += usize::from(covered);
        self.total += 1;
        self.percent = Some((1000.0 * self.covered as f64 / self.total as f64).round() / 10.0);
    }

    fn print(&self, label: &str) {
        let percent = self
            .percent
            .map_or_else(|| "n/a".to_owned(), |value| format!("{value:.1}%"));
        println!("{label:<28} {}/{} ({percent})", self.covered, self.total);
    }
}

#[derive(Debug, Serialize)]
struct Gap {
    method: Method,
    path: String,
    category: &'static str,
    scenario: String,
    changed: bool,
    high_risk: bool,
    workflow_id: Option<String>,
}

#[derive(Default, Serialize)]
struct Report {
    format: &'static str,
    exchanges: usize,
    unmatched: usize,
    unknown: usize,
    nonconforming_requests: usize,
    nonconforming_responses: usize,
    operations: Metric,
    response_variants: Metric,
    request_constraints: Metric,
    authentication: Metric,
    changed_behavior: Option<Metric>,
    high_risk_gaps: usize,
    gaps: Vec<Gap>,
    available_workflows: usize,
    generated_workflows: usize,
}

impl Report {
    fn print(&self) {
        println!(
            "{} exchanges: {} unmatched, {} unknown, {} nonconforming requests, {} nonconforming responses",
            self.exchanges,
            self.unmatched,
            self.unknown,
            self.nonconforming_requests,
            self.nonconforming_responses
        );
        self.operations.print("Operations exercised");
        self.response_variants.print("Response variants");
        self.request_constraints.print("Request constraints");
        self.authentication.print("Authentication scenarios");
        if let Some(metric) = &self.changed_behavior {
            metric.print("Changed behavior");
        }
        println!(
            "{} gaps ({} high-risk), {} workflows available, {} written",
            self.gaps.len(),
            self.high_risk_gaps,
            self.available_workflows,
            self.generated_workflows
        );
        if self.available_workflows > 0 && self.generated_workflows == 0 {
            println!("Add -o gaps.arazzo.yaml to save the suggested workflows.");
        }
        for gap in &self.gaps {
            let priority = if gap.changed {
                "changed"
            } else if gap.high_risk {
                "high"
            } else {
                "normal"
            };
            let workflow = gap.workflow_id.as_deref().unwrap_or("manual");
            println!(
                "[{priority}] {} {}: {} ({workflow})",
                gap.method, gap.path, gap.scenario
            );
        }
    }
}

type Route = (Method, String);

fn changed_routes(old: &Path, new: &Path, spec: &IrSpec) -> Result<BTreeSet<Route>> {
    let (_, changes) = super::breaking::compare_revisions(old, new)?;
    let mut changed = BTreeSet::new();
    for change in changes {
        if matches!(
            change.code.as_str(),
            "wire-operation-removed" | "wire-operation-id-renamed"
        ) {
            continue;
        }
        let mut matched = false;
        for operation in &spec.operations {
            let relevant = match &change.operation_id_after {
                Some(id) => operation.id.as_ref() == Some(id),
                None => {
                    let path = operation.path.replace('~', "~0").replace('/', "~1");
                    let method = operation.method.as_str().to_ascii_lowercase();
                    let prefix = format!("/paths/{path}/{method}");
                    change.source_after.as_ref().is_some_and(|location| {
                        location.pointer == prefix
                            || location.pointer.starts_with(&format!("{prefix}/"))
                    })
                }
            };
            if relevant {
                changed.insert((operation.method, operation.path.clone()));
                matched = true;
            }
        }
        if !matched {
            changed.extend(
                spec.operations
                    .iter()
                    .map(|operation| (operation.method, operation.path.clone())),
            );
            break;
        }
    }
    Ok(changed)
}

struct Observation<'a> {
    entry: &'a CassetteEntry,
    target: String,
    valid_request: bool,
    body: Option<Value>,
}

impl Observation<'_> {
    fn success(&self) -> bool {
        self.valid_request && (200..300).contains(&self.entry.status)
    }

    fn query(&self) -> Option<&str> {
        self.target.split_once('?').map(|(_, query)| query)
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.entry
            .request_headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

fn observe<'a>(
    spec: &IrSpec,
    schemas: &Schemas,
    entries: &'a [CassetteEntry],
    coverage: &CoverageTracker,
    report: &mut Report,
) -> BTreeMap<Route, Vec<Observation<'a>>> {
    let mut evidence = BTreeMap::<Route, Vec<Observation<'a>>>::new();
    report.exchanges = entries.len();
    for entry in entries {
        let target = request_key(&entry.url);
        let (path, query) = target
            .split_once('?')
            .map_or((target.as_str(), None), |(path, query)| (path, Some(query)));
        let (request, response) = evaluate(spec, schemas, entry, path, query);
        if response.outcome == Outcome::Skipped {
            report.unmatched += 1;
            continue;
        }
        if request.outcome == Outcome::Unknown || response.outcome == Outcome::Unknown {
            report.unknown += 1;
            continue;
        }
        let valid_request = request.outcome == Outcome::Passed;
        report.nonconforming_requests += usize::from(!valid_request);
        report.nonconforming_responses += usize::from(response.outcome == Outcome::Failed);
        if response.outcome != Outcome::Passed
            || !valid_request && !(400..500).contains(&entry.status)
        {
            continue;
        }
        let Some(operation) = spec.operation_for_request(&entry.method, path) else {
            continue;
        };
        coverage.record(&entry.method, &operation.path, entry.status, false);
        evidence
            .entry((operation.method, operation.path.clone()))
            .or_default()
            .push(Observation {
                entry,
                target,
                valid_request,
                body: serde_json::from_slice(&entry.request_body.bytes()).ok(),
            });
    }
    evidence
}

fn analyze(args: &GapsArgs, old: Option<&Path>) -> Result<(Report, Vec<Value>)> {
    let workspace = super::workspace_for_entry(&args.spec)?;
    let uri = Uri::from_path(&args.spec)?;
    let spec = IrSpec::from_workspace(&workspace, &uri).map_err(anyhow::Error::msg)?;
    ensure!(
        !spec.operations.is_empty(),
        "cannot measure a description with no supported operations"
    );
    let contract = Contract::from_workspace(&workspace, &uri)?;
    if let Some(diagnostic) = contract
        .diagnostics()
        .iter()
        .find(|diagnostic| diagnostic.severity == ContractSeverity::Error)
    {
        anyhow::bail!(
            "cannot measure an incomplete contract: {}: {}",
            diagnostic.code,
            diagnostic.message
        );
    }
    let operations = contract
        .operations()
        .map(|operation| {
            (
                (
                    operation.method().as_str(),
                    operation.path_template().unwrap_or_default(),
                ),
                operation,
            )
        })
        .collect::<BTreeMap<_, _>>();
    ensure!(
        operations.len() == spec.operations.len(),
        "some declared operations cannot be measured by the contract runtime"
    );
    let changes = old
        .map(|path| changed_routes(path, &args.spec, &spec))
        .transpose()?;
    let mut entries = Vec::new();
    let redactor = Redactor::new();
    for file in &args.cassette {
        let (_, recording) =
            read_cassette(File::open(file)?).with_context(|| format!("read {}", file.display()))?;
        entries.extend(recording.iter().map(|entry| redactor.cassette_entry(entry)));
    }
    let mut report = Report {
        format: "suspect.test.gaps.v1",
        changed_behavior: old.map(|_| Metric::default()),
        ..Report::default()
    };
    let coverage = CoverageTracker::from_spec(&spec);
    let schemas = Schemas::from_spec(&spec);
    let evidence = observe(&spec, &schemas, &entries, &coverage, &mut report);
    let mut workflows = Vec::new();
    for observed in coverage.report().operations {
        let method = Method::from_key(&observed.method.to_ascii_lowercase())
            .context("unknown HTTP method")?;
        let route = (method, observed.path.clone());
        let operation = spec
            .operation(OpSelector::MethodPath(method, &observed.path))
            .context("missing operation")?;
        let declaration = operations
            .get(&(observed.method.as_str(), observed.path.as_str()))
            .context("missing operation declaration")?;
        let changed = changes
            .as_ref()
            .is_some_and(|routes| routes.contains(&route));
        let observations = evidence.get(&route).map(Vec::as_slice).unwrap_or_default();
        let mut scenarios = scenarios::collect(&spec, operation, *declaration, observations);
        scenarios.push(scenarios::Scenario::Operation(observed.hits > 0));
        for status in observed.declared_statuses {
            let hit = observed.covered_statuses.contains(&status);
            scenarios.push(scenarios::Scenario::Response(status, hit));
        }
        let mut generated = BTreeMap::new();
        let mut base = None;
        for scenario in scenarios {
            let (category, metric) = match &scenario {
                scenarios::Scenario::Operation(_) => ("operation", &mut report.operations),
                scenarios::Scenario::Response(..) => ("response", &mut report.response_variants),
                scenarios::Scenario::Request(..) => ("request", &mut report.request_constraints),
                scenarios::Scenario::Auth(..) => ("authentication", &mut report.authentication),
            };
            let covered = scenario.covered();
            metric.record(covered);
            if changed && let Some(metric) = &mut report.changed_behavior {
                metric.record(covered);
            }
            if covered {
                continue;
            }
            let description = scenario.description();
            let workflow_id = (|| {
                let step = base
                    .get_or_insert_with(|| standalone_step(&spec, operation, "api"))
                    .as_ref()?;
                let steps = scenario.steps(&spec, step, operation, &schemas)?;
                Some(
                    generated
                        .entry(serde_json::to_string(&steps).ok()?)
                        .or_insert_with(|| {
                            let id = format!("gap-{}", workflows.len() + 1);
                            workflows.push(json!({
                                "workflowId": id,
                                "summary": format!("{method} {}: {description}", operation.path),
                                "steps": steps
                            }));
                            id
                        })
                        .clone(),
                )
            })();
            let high_risk = changed || matches!(category, "operation" | "authentication");
            report.high_risk_gaps += usize::from(high_risk);
            report.gaps.push(Gap {
                method,
                path: operation.path.clone(),
                category,
                scenario: description,
                changed,
                high_risk,
                workflow_id,
            });
        }
    }
    report
        .gaps
        .sort_by_key(|gap| (!gap.changed, !gap.high_risk));
    report.available_workflows = workflows.len();
    Ok((report, workflows))
}

fn write_suite(spec: &Path, output: &Path, workflows: Vec<Value>) -> Result<()> {
    if workflows.is_empty() {
        eprintln!("No automatically generatable gaps; no suite written.");
        return Ok(());
    }
    let url = super::arazzo_gen::relative_source_url(spec, &Uri::from_path(spec)?, Some(output));
    let suite = json!({
        "arazzo": "1.0.1",
        "info": { "title": "Behavioral coverage gaps", "version": "1.0.0" },
        "sourceDescriptions": [{ "name": "api", "type": "openapi", "url": url }],
        "workflows": workflows,
    });
    let rendered = if output
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
    {
        format!("{}\n", serde_json::to_string_pretty(&suite)?)
    } else {
        render_yaml(&suite)
    };
    let document = suspect_low::LowDoc::parse(
        Uri::from_path(output)?,
        suspect_source::Source::from_vec(rendered.as_bytes().to_vec()),
    );
    ensure!(
        document.syntax_errors().is_empty(),
        "invalid generated workflow syntax"
    );
    suspect_test::compile_plan(&document, &super::workspace_for_entry(spec)?)
        .context("compile generated workflows")?;
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent)?;
    }
    File::create_new(output)
        .with_context(|| format!("create {}", output.display()))?
        .write_all(rendered.as_bytes())?;
    eprintln!(
        "Wrote {}. Review before running: steps may modify data.",
        output.display()
    );
    Ok(())
}

/// Compute coverage from local recordings without sending any requests.
///
/// # Errors
/// Returns errors for missing or invalid inputs and output conflicts.
pub fn gaps(args: &GapsArgs) -> Result<i32> {
    let snapshot = args
        .baseline
        .as_deref()
        .map(|reference| crate::baseline::materialize(reference, &args.spec))
        .transpose()?;
    let old = args.old.as_deref().or(snapshot.as_deref());
    ensure!(
        !args.check_changed || old.is_some(),
        "--check-changed requires --old or --baseline"
    );
    let (mut report, workflows) = analyze(args, old)?;
    if let Some(output) = args.output.as_deref() {
        report.generated_workflows = workflows.len();
        write_suite(&args.spec, output, workflows)?;
    }
    if args.report.format.is_json() {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        report.print();
    }
    Ok(i32::from(
        (args.check && !report.gaps.is_empty())
            || (args.check_changed && report.gaps.iter().any(|gap| gap.changed)),
    ))
}
