//! `suspect traffic audit`: measure every response field of a spec against
//! recorded traffic.
//!
//! `traffic drift` holds each recorded exchange to the contract. This command
//! asks the opposite question: for each field the contract declares, does the
//! evidence support it? The answer names the line to correct.

mod observe;
mod overlay;
mod report;
mod schema;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use suspect_ir::{IrSpec, is_json_media_type, media_essence};

use crate::FindingsFormat;

pub use observe::Example;
pub use report::{AuditFinding, AuditReport, Coverage, FieldEvidence, Kind};
pub use schema::Type;

/// An audit and the corrections it suggests.
#[derive(Debug)]
pub struct Audit {
    /// What was found.
    pub report: AuditReport,
    /// Suggested corrections as an overlay document, when there are any.
    pub overlay: Option<suspect_overlay::Value>,
}

/// Audits the description at `spec_path` against `traffic` files.
///
/// # Errors
/// The description or a traffic file cannot be read.
pub fn audit(spec_path: &Path, traffic: &[PathBuf], min_samples: u64) -> anyhow::Result<Audit> {
    let spec = IrSpec::from_file(spec_path).map_err(|e| anyhow::anyhow!("{e}"))?;
    let mut schemas = schema::Schemas::open(spec_path)?;
    let dialect = suspect_runtime::Dialect::of_openapi(schemas.openapi());
    let mut evidence = observe::Evidence::default();
    let mut coverage = Coverage {
        operations: spec.operations.len(),
        ..Coverage::default()
    };
    let mut seen = BTreeSet::new();

    for file in traffic {
        let lines = super::traffic_file::read_traffic_lines(file)
            .map_err(|e| anyhow::anyhow!("{}: {e}", file.display()))?;
        for line in lines {
            let mut skip = |reason: &str| {
                *coverage.skipped.entry(reason.to_owned()).or_default() += 1;
            };
            let path = super::drift::from_method_url(&line.method, &line.url).path;
            let operation = spec.template_for_path(&path).and_then(|template| {
                spec.operations
                    .iter()
                    .find(|op| op.path == template && op.method.as_str() == line.method)
            });
            let Some(operation) = operation else {
                skip("from operations the spec does not declare");
                continue;
            };
            let Some((encoding, text)) = &line.response_body else {
                skip("recorded without a body");
                continue;
            };
            let Some(response) = operation.response_for(line.status) else {
                skip("with a status the spec does not declare");
                continue;
            };
            let bodies =
                schemas.bodies(operation.method.as_str(), &operation.path, &response.key());
            let sent = line
                .response_headers
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
                .map(|(_, value)| media_essence(value));
            if sent
                .as_deref()
                .is_some_and(|sent| !is_json_media_type(sent))
            {
                skip("that are not JSON");
                continue;
            }
            let body = bodies
                .iter()
                .find(|body| Some(media_essence(&body.media_type)) == sent)
                .or_else(|| {
                    bodies
                        .iter()
                        .find(|body| is_json_media_type(&media_essence(&body.media_type)))
                });
            let Some(body) = body else {
                skip("without a JSON schema in the spec");
                continue;
            };
            let bytes = suspect_journal::Body {
                encoding: *encoding,
                content: text.clone(),
                sha256: String::new(),
            }
            .bytes();
            let Ok(value) = serde_json::from_slice(&bytes) else {
                skip("that could not be parsed");
                continue;
            };
            coverage.responses += 1;
            let label = format!("{} {}", operation.method.as_str(), operation.path);
            observe::Walker::new(&mut schemas, &mut evidence, dialect, label.clone())
                .body(&value, body.schema);
            seen.insert(label);
        }
    }
    coverage.operations_seen = seen.len();

    let mut roots = Vec::new();
    for operation in &spec.operations {
        for response in &operation.responses {
            roots.extend(
                schemas
                    .bodies(operation.method.as_str(), &operation.path, &response.key())
                    .into_iter()
                    .filter(|body| is_json_media_type(&media_essence(&body.media_type)))
                    .map(|body| body.schema),
            );
        }
    }
    let report = report::build(&mut schemas, &evidence, &roots, coverage, min_samples);
    let overlay = overlay::suggest(&schemas, &report);
    Ok(Audit { report, overlay })
}

/// `suspect traffic audit <SPEC> <TRAFFIC>...`. With `check`, exits 1 when the
/// traffic contradicts the spec or when nothing could be audited.
///
/// # Errors
/// IO or parse failures, or an output file that cannot be written.
pub fn run(
    spec_path: &Path,
    traffic: &[PathBuf],
    min_samples: u64,
    suggest: Option<&Path>,
    check: bool,
    format: FindingsFormat,
) -> anyhow::Result<i32> {
    let Audit { report, overlay } = audit(spec_path, traffic, min_samples)?;
    match format {
        FindingsFormat::Text => {
            print!(
                "{}",
                report::text(&report, &spec_path.display().to_string())
            );
        }
        FindingsFormat::Json => {
            serde_json::to_writer_pretty(std::io::stdout(), &report)?;
            println!();
        }
        FindingsFormat::Sarif | FindingsFormat::Junit => {
            crate::output::print_findings_as(&report::diagnostics(&report), format)?;
        }
    }
    if let Some(path) = suggest {
        match overlay {
            Some(overlay) => {
                std::fs::write(path, overlay.to_yaml() + "\n")?;
                eprintln!(
                    "Wrote suggested corrections to {}. Review them, then run:\n  suspect overlay apply {} {}",
                    path.display(),
                    path.display(),
                    spec_path.display()
                );
            }
            None => eprintln!(
                "No corrections to suggest; {} was not written.",
                path.display()
            ),
        }
    }
    if report.coverage.responses == 0 {
        eprintln!(
            "Nothing was audited. Record responses with `suspect traffic gateway --mode record`; journals carry no bodies."
        );
        return Ok(i32::from(check));
    }
    let contradictions = report.contradictions();
    if check && contradictions > 0 {
        eprintln!("The traffic contradicts the spec in {contradictions} place(s).");
        return Ok(1);
    }
    Ok(0)
}
