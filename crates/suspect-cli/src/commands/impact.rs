//! Rechecks recorded traffic against two independent contracts. Request
//! rejections and mismatches in historical replies are separate evidence:
//! an old response does not prove what the new server will return.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use clap::Args;
use serde::Serialize;
use suspect_ir::{IrMedia, IrOperation, IrSpec, ParamIn};
use suspect_journal::{CassetteEntry, REDACTED, Redactor, request_key};
use suspect_runtime::{Conformance, Exchange, Reply, Schemas, Violation};

use crate::ReportFormat;

/// One impact review.
#[derive(Debug, Args)]
pub struct ImpactArgs {
    /// The previous spec revision.
    #[arg(required = true)]
    pub old: PathBuf,
    /// The candidate spec revision.
    #[arg(required = true)]
    pub new: PathBuf,
    /// Recorded Suspect Cassette of production-like traffic.
    #[arg(required = true)]
    pub cassette: PathBuf,
    /// Output format for the report.
    #[command(flatten)]
    pub report: crate::Report,
}

/// The result for one direction of one recording against one spec.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The recorded values satisfy the declared contract.
    Passed,
    /// The recorded values violate a declared requirement.
    Failed,
    /// The check could not establish validity.
    Unknown,
    /// The operation does not exist, so its reply could not be checked.
    Skipped,
}

/// Evidence for one validation result.
#[derive(Debug, Clone, Serialize)]
pub struct Check {
    /// Whether validation passed, failed, was indeterminate, or did not apply.
    pub outcome: Outcome,
    /// Located findings, or the reason this check could not run.
    pub reasons: Vec<String>,
}

impl Check {
    fn from_violations(violations: &[Violation]) -> Self {
        let outcome = if violations.is_empty() {
            Outcome::Passed
        } else if violations.iter().any(Violation::is_indeterminate) {
            Outcome::Unknown
        } else {
            Outcome::Failed
        };
        Self {
            outcome,
            reasons: violations.iter().map(Violation::located).collect(),
        }
    }

    fn reason(outcome: Outcome, message: &str) -> Self {
        Self {
            outcome,
            reasons: vec![message.to_owned()],
        }
    }
}

/// The same side of a recorded exchange under each revision.
#[derive(Debug, Clone, Serialize)]
pub struct Comparison {
    /// Evaluation against the previous contract.
    pub old: Check,
    /// Evaluation against the candidate contract.
    pub new: Check,
}

impl Comparison {
    /// A previously accepted recording is now rejected.
    #[must_use]
    pub fn regressed(&self) -> bool {
        self.old.outcome == Outcome::Passed && self.new.outcome == Outcome::Failed
    }

    fn unknown(&self) -> bool {
        self.old.outcome == Outcome::Unknown || self.new.outcome == Outcome::Unknown
    }
}

/// One evaluated recorded exchange.
#[derive(Debug, Clone, Serialize)]
pub struct ExchangeVerdict {
    /// Sequence number within the input cassette.
    pub id: u64,
    /// Recorded method.
    pub method: String,
    /// Request path, without the host, query, or fragment.
    pub path: String,
    /// Recorded response status.
    pub status: u16,
    /// Consumer fingerprint (`user-agent`, `x-consumer-id`, else `unknown`).
    pub consumer: String,
    /// Both sides passed the old contract.
    pub passes_old: bool,
    /// Both sides passed the new contract.
    pub passes_new: bool,
    /// Recorded request compared against both contracts.
    pub request: Comparison,
    /// Recorded reply compared against both contracts.
    pub response: Comparison,
    /// Human-readable summary of findings.
    pub reason: String,
}

impl ExchangeVerdict {
    /// Either the request or the response newly fails.
    #[must_use]
    pub fn broken(&self) -> bool {
        self.request.regressed() || self.response.regressed()
    }

    fn unknown(&self) -> bool {
        self.request.unknown() || self.response.unknown()
    }
}

/// The complete impact report.
#[derive(Debug, Default, Serialize)]
pub struct ImpactReport {
    /// How many recorded exchanges were evaluated.
    pub evaluated: usize,
    /// Exchanges that pass both revisions.
    pub unaffected: usize,
    /// Exchanges with a new failure on either side (counted once).
    pub broken: usize,
    /// Previously accepted requests the candidate rejects.
    pub request_breaks: usize,
    /// Previously accepted replies outside the new response contract.
    pub response_mismatches: usize,
    /// Pre-existing failures with no newly failing side.
    pub already_failing: usize,
    /// Indeterminate exchanges with no proven new failure.
    pub unknown: usize,
    /// Broken exchanges grouped by consumer.
    pub by_consumer: BTreeMap<String, Vec<ExchangeVerdict>>,
    /// Every evaluated exchange, for drill-down.
    pub exchanges: Vec<ExchangeVerdict>,
}

impl ImpactReport {
    /// A new failure, incomplete evaluation, or lack of evidence blocks this gate.
    #[must_use]
    pub fn fails(&self) -> bool {
        self.broken > 0 || self.unknown > 0 || self.evaluated == 0
    }

    fn record(&mut self, verdict: ExchangeVerdict) {
        self.evaluated += 1;
        if verdict.broken() {
            self.broken += 1;
            self.request_breaks += usize::from(verdict.request.regressed());
            self.response_mismatches += usize::from(verdict.response.regressed());
            self.by_consumer
                .entry(verdict.consumer.clone())
                .or_default()
                .push(verdict.clone());
        } else if verdict.unknown() {
            self.unknown += 1;
        } else if !verdict.passes_old {
            self.already_failing += 1;
        } else {
            self.unaffected += 1;
        }
        self.exchanges.push(verdict);
    }
}

/// Runs the impact analysis.
///
/// # Errors
/// File IO, workspace, or cassette failures.
pub fn impact(args: &ImpactArgs) -> anyhow::Result<i32> {
    let report = analyze(&args.old, &args.new, &args.cassette)?;
    match args.report.format {
        ReportFormat::Json => println!("{}", serde_json::to_string_pretty(&report)?),
        ReportFormat::Text => {
            println!(
                "evaluated {} recorded exchange(s): {} unaffected, {} broken, {} already failing, {} unknown",
                report.evaluated,
                report.unaffected,
                report.broken,
                report.already_failing,
                report.unknown
            );
            if report.evaluated == 0 {
                println!("no recorded exchanges to compare");
            }
            if report.broken > 0 {
                println!(
                    "{} request rejection(s), {} historical response mismatch(es)",
                    report.request_breaks, report.response_mismatches
                );
                for (consumer, exchanges) in &report.by_consumer {
                    println!("{consumer}: {} broken exchange(s)", exchanges.len());
                    for exchange in exchanges {
                        println!(
                            "  {} {} → {}: {}",
                            exchange.method, exchange.path, exchange.status, exchange.reason
                        );
                    }
                }
            }
            for exchange in report
                .exchanges
                .iter()
                .filter(|exchange| exchange.unknown() && !exchange.broken())
            {
                println!(
                    "  unknown #{} {} {}: {}",
                    exchange.id, exchange.method, exchange.path, exchange.reason
                );
            }
        }
    }
    Ok(i32::from(report.fails()))
}

/// Evaluates every cassette exchange against both revisions.
///
/// # Errors
/// File IO, workspace, or cassette parse failures.
pub fn analyze(old: &Path, new: &Path, cassette: &Path) -> anyhow::Result<ImpactReport> {
    let old_spec = load_ir(old)?;
    let new_spec = load_ir(new)?;
    let old_schemas = Schemas::from_spec(&old_spec);
    let new_schemas = Schemas::from_spec(&new_spec);
    let (_, entries) = suspect_journal::read_cassette(std::fs::File::open(cassette)?)?;
    let redactor = Redactor::default();
    let mut report = ImpactReport::default();
    for raw in entries {
        let entry = redactor.cassette_entry(&raw);
        let key = request_key(&entry.url);
        let (path, query) = key
            .split_once('?')
            .map_or((key.as_str(), None), |(path, query)| (path, Some(query)));
        let (old_request, old_response) = evaluate(&old_spec, &old_schemas, &entry, path, query);
        let (new_request, new_response) = evaluate(&new_spec, &new_schemas, &entry, path, query);
        let mut reasons = Vec::new();
        for (label, check) in [
            ("request", &new_request),
            ("recorded response", &new_response),
            ("old request", &old_request),
            ("old response", &old_response),
        ] {
            if !check.reasons.is_empty() && check.outcome != Outcome::Skipped {
                reasons.push(format!("{label}: {}", check.reasons.join("; ")));
            }
        }
        report.record(ExchangeVerdict {
            id: entry.id,
            consumer: consumer_of(&entry.request_headers),
            method: entry.method,
            path: path.to_owned(),
            status: entry.status,
            passes_old: old_request.outcome == Outcome::Passed
                && old_response.outcome == Outcome::Passed,
            passes_new: new_request.outcome == Outcome::Passed
                && new_response.outcome == Outcome::Passed,
            request: Comparison {
                old: old_request,
                new: new_request,
            },
            response: Comparison {
                old: old_response,
                new: new_response,
            },
            reason: reasons.join("; "),
        });
    }
    Ok(report)
}

pub(crate) fn evaluate(
    spec: &IrSpec,
    schemas: &Schemas,
    entry: &CassetteEntry,
    path: &str,
    query: Option<&str>,
) -> (Check, Check) {
    let operation = match suspect_ir::resolve_request(&spec.operations, &entry.method, path) {
        Ok(Some(operation)) => operation,
        Ok(None) => {
            return (
                Check::reason(Outcome::Failed, "operation absent from contract"),
                Check::reason(
                    Outcome::Skipped,
                    "no operation to validate the response against",
                ),
            );
        }
        Err(reason) => {
            return (
                Check::reason(Outcome::Unknown, reason),
                Check::reason(Outcome::Unknown, reason),
            );
        }
    };
    let request = Exchange {
        path,
        query,
        headers: &entry.request_headers,
        body: &entry.request_body.bytes(),
    };
    let reply = Reply {
        method: &entry.method,
        status: entry.status,
        headers: &entry.response_headers,
        body: &entry.response_body.bytes(),
    };
    let request_check = if operation
        .parameters
        .iter()
        .any(|parameter| match parameter.location {
            ParamIn::Header => redacted_header(request.headers, &parameter.name),
            ParamIn::Cookie => redacted_header(request.headers, "cookie"),
            ParamIn::Query => query.is_some_and(|query| {
                query.split('&').any(|pair| {
                    suspect_runtime::request::query_value(Some(pair), &parameter.name)
                        .is_some_and(|value| value.contains(REDACTED))
                })
            }),
            ParamIn::Path => false,
        }) {
        Check::reason(
            Outcome::Unknown,
            "a declared request parameter was redacted",
        )
    } else if let Some(reason) =
        unavailable_body(&operation.request_content, request.headers, request.body)
    {
        Check::reason(Outcome::Unknown, reason)
    } else {
        Check::from_violations(&suspect_runtime::validate_request(
            operation, schemas, request,
        ))
    };
    let response =
        suspect_runtime::check_response(&operation.responses, schemas, reply, Conformance::Strict);
    let response_check = if let Some(declared) = operation.response_for(entry.status) {
        if declared
            .headers
            .iter()
            .any(|header| redacted_header(reply.headers, &header.name))
        {
            Check::reason(Outcome::Unknown, "a declared response header was redacted")
        } else if let Some(reason) = unavailable_body(&declared.content, reply.headers, reply.body)
        {
            Check::reason(Outcome::Unknown, reason)
        } else {
            Check::from_violations(&response.violations)
        }
    } else if response.violations.is_empty() {
        Check::reason(Outcome::Unknown, "no response contract declared")
    } else {
        Check::from_violations(&response.violations)
    };
    (request_check, response_check)
}

fn redacted_header(headers: &[(String, String)], name: &str) -> bool {
    headers
        .iter()
        .any(|(key, value)| key.eq_ignore_ascii_case(name) && value.contains(REDACTED))
}

fn unavailable_body(
    content: &[IrMedia],
    headers: &[(String, String)],
    body: &[u8],
) -> Option<&'static str> {
    if body.is_empty() {
        return None;
    }
    let essence = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
        .map(|(_, value)| suspect_ir::media_essence(value))
        .filter(|value| !value.is_empty());
    let media = match &essence {
        Some(value) => suspect_runtime::request::declared_media(content, value)?,
        None => suspect_ir::json_media(content)?,
    };
    media.schema.as_ref()?;
    if essence.is_some_and(|value| {
        !suspect_ir::is_json_media_type(&value) && value != "application/x-www-form-urlencoded"
    }) {
        return Some("the media type has a schema but no supported body decoder");
    }
    std::str::from_utf8(body)
        .ok()
        .filter(|text| text.contains(REDACTED))
        .map(|_| "the recorded body was redacted")
}

pub(crate) fn load_ir(path: &Path) -> anyhow::Result<IrSpec> {
    IrSpec::from_file(path).map_err(anyhow::Error::msg)
}

pub(crate) fn match_op<'spec>(
    spec: &'spec IrSpec,
    method: &str,
    path: &str,
) -> Option<&'spec IrOperation> {
    spec.operation_for_request(method, path)
}

/// The consumer fingerprint: user-agent, then x-consumer-id, else unknown.
fn consumer_of(headers: &[(String, String)]) -> String {
    for (name, value) in headers {
        if name.eq_ignore_ascii_case("user-agent") {
            return format!("user-agent:{value}");
        }
    }
    for (name, value) in headers {
        if name.eq_ignore_ascii_case("x-consumer-id") {
            return format!("consumer:{value}");
        }
    }
    "unknown".to_owned()
}
