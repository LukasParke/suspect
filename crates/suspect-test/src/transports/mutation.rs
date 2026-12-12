//! Offline response mutation testing with the regular Arazzo executor.

use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use serde::Serialize;
use suspect_journal::{Body, CassetteEntry};
use suspect_low::{LowDoc, NodeRef, Pointer, ValueKind};
use suspect_source::{Source, Uri};

use super::ReplayTransport;
use crate::{
    ExecObserver, Plan, RunAuth, RunOpts, StepCx, StepSample, StepVerdict, run_plan_observed,
};

/// Whether a single change was caught by the tests.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// A previously passing suite now fails a check.
    Detected,
    /// The suite still passes with the changed response.
    Survived,
    /// The exchange was not exercised or the run hit a transport error.
    Inconclusive,
}

/// One counterfactual replay, identified without exposing cassette values.
#[derive(Debug, Serialize)]
pub struct Case {
    /// Sequence number in the input cassette.
    pub exchange: u64,
    /// One change to the response status, content type or JSON body.
    pub mutation: String,
    /// How the suite responded.
    pub verdict: Verdict,
}

/// Outcome of the unchanged replay and all attempted mutations.
#[derive(Debug, Serialize)]
pub struct Report {
    /// Whether the unmodified suite passed without transport failures.
    pub baseline_passed: bool,
    /// Number of different exchanges exercised by the baseline.
    pub exercised: usize,
    /// Recordings not reached by the baseline, excluded from mutation testing.
    pub unused: usize,
    /// A further candidate existed beyond the run budget.
    pub limited: bool,
    /// Number of changes that caused a check to fail.
    pub detected: usize,
    /// Number of changes the suite accepted.
    pub survived: usize,
    /// Number of changes without a reliable verdict.
    pub inconclusive: usize,
    /// Individual results in stable cassette and document order.
    pub cases: Vec<Case>,
}

#[derive(Default)]
struct TransportFailures(AtomicBool);

#[async_trait]
impl ExecObserver for TransportFailures {
    async fn on_step_done(&self, _cx: &StepCx<'_>, sample: &StepSample) {
        if matches!(sample.verdict, StepVerdict::Transport(_)) {
            self.0.store(true, Ordering::Relaxed);
        }
    }
}

async fn replay(plan: &Plan, opts: &RunOpts, transport: &ReplayTransport) -> Verdict {
    let observer = TransportFailures::default();
    let fresh = RunOpts {
        auth: Arc::new(RunAuth::new(opts.auth.config.clone())),
        ..opts.clone()
    };
    let summary = run_plan_observed(plan, &fresh, transport, &observer).await;
    if observer.0.load(Ordering::Relaxed) {
        Verdict::Inconclusive
    } else if summary.failed > 0 {
        Verdict::Detected
    } else {
        Verdict::Survived
    }
}

fn served(transport: &mut ReplayTransport) -> &mut [bool] {
    transport
        .served
        .get_mut()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Replay unchanged first, then try up to the specified number of individual mutations.
/// A failing baseline produces no trials. Every trial has its own replay
/// cursor and authentication state; no network transport is involved.
pub async fn run(plan: &Plan, opts: &RunOpts, entries: Vec<CassetteEntry>, limit: usize) -> Report {
    let mut transport = ReplayTransport::new(entries).with_strict_query();
    let baseline = replay(plan, opts, &transport).await;
    let observed: Vec<_> = served(&mut transport)
        .iter()
        .enumerate()
        .filter_map(|(index, &used)| used.then_some(index))
        .collect();
    let mut report = Report {
        baseline_passed: baseline == Verdict::Survived,
        exercised: observed.len(),
        unused: transport.entries.len() - observed.len(),
        limited: false,
        detected: 0,
        survived: 0,
        inconclusive: 0,
        cases: Vec::new(),
    };
    if !report.baseline_passed {
        return report;
    }
    for index in observed {
        let original = transport.entries[index].entry.clone();
        let budget = limit - report.cases.len();
        let changes = mutations(&original, budget.saturating_add(1));
        report.limited = changes.len() > budget;
        for change in changes.into_iter().take(budget) {
            served(&mut transport).fill(false);
            change.apply(&mut transport.entries[index].entry);
            let mut verdict = replay(plan, opts, &transport).await;
            if !served(&mut transport)[index] {
                verdict = Verdict::Inconclusive;
            }
            transport.entries[index].entry.clone_from(&original);
            match verdict {
                Verdict::Detected => report.detected += 1,
                Verdict::Survived => report.survived += 1,
                Verdict::Inconclusive => report.inconclusive += 1,
            }
            report.cases.push(Case {
                exchange: original.id,
                mutation: change.description,
                verdict,
            });
        }
        if report.limited {
            break;
        }
    }
    report
}

struct Mutation {
    description: String,
    edit: Edit,
}

enum Edit {
    Status(u16),
    MediaType(&'static str),
    Body(Range<usize>, &'static str),
}

impl Mutation {
    fn apply(&self, entry: &mut CassetteEntry) {
        match &self.edit {
            Edit::Status(status) => entry.status = *status,
            Edit::MediaType(media) => {
                for (name, value) in &mut entry.response_headers {
                    if name.eq_ignore_ascii_case("content-type") {
                        *value = (*media).to_owned();
                    }
                }
            }
            Edit::Body(range, replacement) => {
                let mut bytes = entry.response_body.bytes();
                bytes.splice(range.clone(), replacement.bytes());
                entry.response_body = Body::from_bytes(&bytes);
            }
        }
    }
}

fn mutations(entry: &CassetteEntry, limit: usize) -> Vec<Mutation> {
    let status = if entry.status == 500 { 200 } else { 500 };
    let mut changes = vec![Mutation {
        description: format!("set status to {status}"),
        edit: Edit::Status(status),
    }];
    if changes.len() >= limit {
        return changes;
    }
    if let Some((_, content_type)) = entry
        .response_headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
    {
        let media = if suspect_ir::media_essence(content_type) == "text/plain" {
            "application/json"
        } else {
            "text/plain"
        };
        changes.push(Mutation {
            description: format!("set Content-Type to {media}"),
            edit: Edit::MediaType(media),
        });
        if !suspect_ir::is_json_media_type(content_type) || changes.len() >= limit {
            return changes;
        }
    }
    let bytes = entry.response_body.bytes();
    if serde_json::from_slice::<serde_json::Value>(&bytes).is_ok() {
        let uri = Uri::parse("mem://mutation/response.json").expect("constant URI");
        let doc = LowDoc::parse(uri, Source::from_vec(bytes));
        if doc.syntax_errors().is_empty() {
            body_changes(doc.root(), &Pointer::root(), &mut changes, limit);
        }
    }
    changes
}

fn body_changes(node: NodeRef<'_>, pointer: &Pointer, changes: &mut Vec<Mutation>, limit: usize) {
    if changes.len() >= limit {
        return;
    }
    let replacement = match node.kind() {
        ValueKind::Object => {
            let entries = node.entries();
            let mut previous_end = None;
            for (index, entry) in entries.iter().enumerate() {
                if changes.len() >= limit {
                    break;
                }
                let Some(value) = entry.value else { continue };
                let field =
                    pointer.push(&String::from_utf8_lossy(&entry.key_node.decoded_scalar()));
                let start = previous_end.unwrap_or_else(|| entry.key_node.byte_range().start);
                let end = if index == 0 && entries.len() > 1 {
                    entries[1].key_node.byte_range().start
                } else {
                    value.byte_range().end
                };
                previous_end = Some(value.byte_range().end);
                changes.push(Mutation {
                    description: format!("remove field #{field}"),
                    edit: Edit::Body(start..end, ""),
                });
                body_changes(value, &field, changes, limit);
            }
            return;
        }
        ValueKind::Array => {
            let items = node.items();
            if !items.is_empty() {
                changes.push(Mutation {
                    description: format!("empty array #{pointer}"),
                    edit: Edit::Body(node.byte_range(), "[]"),
                });
            }
            for (index, item) in items.into_iter().enumerate() {
                if changes.len() >= limit {
                    break;
                }
                body_changes(item, &pointer.push(&index.to_string()), changes, limit);
            }
            return;
        }
        ValueKind::Bool if node.as_bool() == Some(true) => "false",
        ValueKind::Null | ValueKind::Bool => "true",
        ValueKind::Str if node.decoded_scalar().as_ref() == b"mutated" => r#""changed""#,
        ValueKind::Str => r#""mutated""#,
        ValueKind::Int | ValueKind::Float => {
            if node
                .raw_text()
                .iter()
                .take_while(|&&byte| !matches!(byte, b'e' | b'E'))
                .any(|byte| matches!(byte, b'1'..=b'9'))
            {
                "0"
            } else {
                "1"
            }
        }
    };
    changes.push(Mutation {
        description: format!("set #{pointer} to {replacement}"),
        edit: Edit::Body(node.byte_range(), replacement),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_byte_range_changes_and_all_json_edits_are_valid() {
        let body = r#"{ "a/b~": [{"v": 0.00e5}],  "name":"mutated", "ok":false }"#;
        let original = CassetteEntry {
            id: 1,
            method: "GET".into(),
            url: "http://local/reports".into(),
            status: 200,
            request_headers: vec![],
            request_body: Body::from_bytes(b""),
            response_headers: vec![(
                "content-type".into(),
                "application/x+json; charset=utf-8".into(),
            )],
            response_body: Body::from_bytes(body.as_bytes()),
            duration_ms: 0.0,
        };
        let mut edits = std::collections::BTreeMap::new();
        for change in mutations(&original, 20) {
            if matches!(change.edit, Edit::Body(..)) {
                let mut trial = original.clone();
                change.apply(&mut trial);
                let edited = trial.response_body.text().unwrap();
                let before: serde_json::Value = serde_json::from_str(body).unwrap();
                let after: serde_json::Value = serde_json::from_str(edited).unwrap();
                assert_ne!(before, after);
                edits.insert(change.description, edited.to_owned());
            }
        }
        assert_eq!(edits.len(), 8);
        assert_eq!(
            edits["remove field #/a~1b~0"],
            r#"{ "name":"mutated", "ok":false }"#
        );
        assert_eq!(edits["set #/a~1b~0/0/v to 1"], body.replace("0.00e5", "1"));
        assert_eq!(
            edits["remove field #/name"],
            body.replace(r#",  "name":"mutated""#, "")
        );
        assert_eq!(
            edits["remove field #/ok"],
            body.replace(r#", "ok":false"#, "")
        );
    }
}
