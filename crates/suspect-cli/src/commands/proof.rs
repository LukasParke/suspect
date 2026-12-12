//! Verified HTTP counterexamples for API reviews and offline regression tests.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use suspect_ir::{IrOperation, IrSpec, Method, OpSelector};
use suspect_journal::{CassetteEntry, Redactor, read_cassette, request_key};
use suspect_runtime::{
    Conformance, Exchange, Reply, Schemas, Violation, check_response, validate_request,
};

use super::impact::{Comparison, evaluate, load_ir, match_op};

mod samples;

/// A concrete request or reply verified against both contract revisions.
#[derive(Debug, Serialize)]
pub struct Proof {
    /// Method and route template, not a recorded URL.
    pub operation: String,
    /// Requests travel old → new; replies travel new → old.
    pub direction: String,
    /// Whether the failure was observed, synthesized, or replayed.
    pub evidence: String,
    /// The rejecting runtime's diagnostic, computed on the exported example.
    pub reason: String,
    /// Sanitized, independently replayable example.
    pub example: Example,
    /// Sequence number of an observed request, when available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recording_id: Option<u64>,
}

/// A request (without status) or a response (with status).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Example {
    method: Method,
    path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    query: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    headers: Vec<(String, String)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<u16>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present_body"
    )]
    body: Option<Value>,
}

fn present_body<'de, Input: Deserializer<'de>>(
    input: Input,
) -> Result<Option<Value>, Input::Error> {
    Value::deserialize(input).map(Some)
}

struct Revision {
    spec: IrSpec,
    schemas: Schemas,
}

impl Revision {
    fn load(path: &Path) -> Result<Self> {
        let spec = load_ir(path)?;
        let schemas = Schemas::from_spec(&spec);
        Ok(Self { spec, schemas })
    }

    fn check(&self, example: &Example) -> Result<(&IrOperation, Option<String>)> {
        let method = example.method.as_str();
        let operation = self
            .spec
            .operation(OpSelector::MethodPath(example.method, &example.path))
            .or_else(|| match_op(&self.spec, method, &example.path))
            .context("operation unavailable for regression case")?;
        let body = example
            .body
            .as_ref()
            .map(serde_json::to_vec)
            .transpose()?
            .unwrap_or_default();
        let violations = if let Some(status) = example.status {
            ensure!(
                (100..=599).contains(&status) && !operation.responses.is_empty(),
                "uncheckable response"
            );
            check_response(
                &operation.responses,
                &self.schemas,
                Reply {
                    method,
                    status,
                    headers: &example.headers,
                    body: &body,
                },
                Conformance::Strict,
            )
            .violations
        } else {
            validate_request(
                operation,
                &self.schemas,
                Exchange {
                    path: &example.path,
                    query: example.query.as_deref(),
                    headers: &example.headers,
                    body: &body,
                },
            )
        };
        ensure!(
            !violations.iter().any(Violation::is_indeterminate),
            "cannot evaluate a regression against an unresolved contract"
        );
        Ok((operation, violations.first().map(Violation::located)))
    }
}

struct Revisions {
    old: Revision,
    new: Revision,
}

impl Revisions {
    fn load(old: &Path, new: &Path) -> Result<Self> {
        Ok(Self {
            old: Revision::load(old)?,
            new: Revision::load(new)?,
        })
    }

    fn rejection(&self, example: &Example) -> Result<(&IrOperation, Option<String>)> {
        let (operation, baseline) = self.old.check(example)?;
        let (_, candidate) = self.new.check(example)?;
        if example.status.is_some() {
            ensure!(
                baseline.is_some(),
                "baseline does not reject the saved response"
            );
            Ok((operation, baseline.filter(|_| candidate.is_none())))
        } else {
            ensure!(baseline.is_none(), "baseline rejects the saved request");
            Ok((operation, candidate))
        }
    }

    fn proof(&self, example: Example, evidence: &str) -> Result<Option<Proof>> {
        let (operation, Some(reason)) = self.rejection(&example)? else {
            return Ok(None);
        };
        Ok(Some(Proof {
            operation: operation_label(operation),
            direction: if example.status.is_some() {
                "response"
            } else {
                "request"
            }
            .to_owned(),
            evidence: evidence.to_owned(),
            reason,
            example,
            recording_id: None,
        }))
    }

    fn search(&self, mut example: Example) -> Option<Proof> {
        if let Some(body) = &mut example.body {
            Redactor::new().json_value(body);
        }
        let mut proof = self.proof(example, "synthesized").ok()??;
        let mut reduced = proof.example.clone();
        if let Some(body) = reduced.body.take() {
            let mut attempt = reduced.clone();
            reduced.body = Some(samples::reduce(body, |candidate| {
                attempt.body = Some(candidate.clone());
                self.rejection(&attempt)
                    .is_ok_and(|(_, reason)| reason.as_ref() == Some(&proof.reason))
            }));
        }
        proof.example = reduced;
        Some(proof)
    }

    fn recorded(&self, entry: &CassetteEntry, observed: &BTreeSet<String>) -> Option<Proof> {
        let target = request_key(&entry.url);
        let (path, query) = target
            .split_once('?')
            .map_or((target.as_str(), None), |(path, query)| (path, Some(query)));
        let operation = match_op(&self.old.spec, &entry.method, path)?;
        if observed.contains(&operation_label(operation)) {
            return None;
        }
        let request =
            |revision: &Revision| evaluate(&revision.spec, &revision.schemas, entry, path, query).0;
        let comparison = Comparison {
            old: request(&self.old),
            new: request(&self.new),
        };
        if !comparison.regressed() {
            return None;
        }
        let mut sanitized = samples::request(operation, &self.old.schemas);
        let bytes = entry.request_body.bytes();
        if !bytes.is_empty() {
            let body = serde_json::from_slice(&bytes).ok()?;
            let media_type = entry
                .request_headers
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
                .map_or_else(
                    || "application/json".to_owned(),
                    |(_, value)| suspect_ir::media_essence(value),
                );
            let media = operation.request_content.iter().find(|media| {
                suspect_ir::is_json_media_type(&media.media_type)
                    && suspect_ir::media_essence(&media.media_type) == media_type
            })?;
            let schema = self.old.schemas.get(media.schema.as_deref()?)?;
            sanitized
                .headers
                .push(("content-type".to_owned(), media_type));
            sanitized.body = Some(samples::anonymous(&body, schema, &self.old.schemas)?);
        }
        let mut proof = self.search(sanitized)?;
        if !comparison.new.reasons.contains(&proof.reason)
            || proof.operation != operation_label(operation)
        {
            return None;
        }
        proof.evidence = "observed".to_owned();
        proof.recording_id = Some(entry.id);
        Some(proof)
    }
}

fn operation_label(operation: &IrOperation) -> String {
    format!("{} {}", operation.method, operation.path)
}

/// Seek at most one verified witness per operation and direction.
/// Empty results are not evidence of compatibility.
///
/// # Errors
/// Propagates unreadable contracts and invalid cassettes.
pub fn prove(old: &Path, new: &Path, cassette: Option<&Path>) -> Result<Vec<Proof>> {
    let revisions = Revisions::load(old, new)?;
    let mut proofs = Vec::new();
    let mut observed = BTreeSet::new();
    if let Some(path) = cassette {
        let (_, entries) = read_cassette(File::open(path)?)?;
        let redactor = Redactor::default();
        for entry in &entries {
            if let Some(proof) = revisions.recorded(&redactor.cassette_entry(entry), &observed) {
                observed.insert(proof.operation.clone());
                proofs.push(proof);
            }
        }
    }
    for before in &revisions.old.spec.operations {
        let Some(after) = revisions
            .new
            .spec
            .operation(OpSelector::MethodPath(before.method, &before.path))
        else {
            continue;
        };
        if !observed.contains(&operation_label(before))
            && let Some(proof) = samples::requests(&revisions, before, after)
        {
            proofs.push(proof);
        }
        if let Some(proof) = samples::responses(&revisions, after, before) {
            proofs.push(proof);
        }
    }
    Ok(proofs)
}

const FORMAT: &str = "suspect.regressions.v1";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Regressions {
    format: String,
    cases: Vec<Example>,
}

/// Create an offline regression fixture. Existing files are never replaced.
///
/// # Errors
/// Fails for empty input, serialization errors, or an unavailable output path.
pub fn write_regressions(proofs: &[Proof], output: &Path) -> Result<()> {
    ensure!(!proofs.is_empty(), "no verified counterexamples to save");
    let suite = Regressions {
        format: FORMAT.to_owned(),
        cases: proofs.iter().map(|proof| proof.example.clone()).collect(),
    };
    let mut bytes = serde_json::to_vec_pretty(&suite)?;
    bytes.push(b'\n');
    File::create_new(output)
        .with_context(|| format!("create regression file {}", output.display()))?
        .write_all(&bytes)?;
    Ok(())
}

/// Re-check saved examples against both local revisions, returning only
/// incompatibilities that are still reproducible.
///
/// # Errors
/// Fails on invalid files, missing operations, unresolved contracts or
/// a changed baseline that no longer supports the original comparison.
pub fn check_regressions(old: &Path, new: &Path, input: &Path) -> Result<Vec<Proof>> {
    let suite: Regressions = serde_json::from_slice(&std::fs::read(input)?)?;
    ensure!(suite.format == FORMAT, "unsupported regression format");
    ensure!(!suite.cases.is_empty(), "no regression cases");
    let revisions = Revisions::load(old, new)?;
    let mut remaining = Vec::new();
    for (index, case) in suite.cases.into_iter().enumerate() {
        if let Some(proof) = revisions
            .proof(case, "regression")
            .with_context(|| format!("cannot check regression case {}", index + 1))?
        {
            remaining.push(proof);
        }
    }
    Ok(remaining)
}
