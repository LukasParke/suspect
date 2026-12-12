//! OpenAPI contract coverage reporting for contract, stateful, and fuzz test
//! runs.
//!
//! Tracks every declared `(method, path)` operation and every declared response
//! status across the loaded OpenAPI source descriptions, records which ones
//! were exercised and whether their response bodies were schema-validated, and
//! produces aligned console tables and machine-readable JSON reports.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use suspect_ir::{IrOperation, IrResponse, IrSpec};

use crate::exec::{ExecObserver, StepCx};
use crate::plan::{OpKey, Plan};

/// One operation's coverage record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationCoverage {
    /// URI of the OpenAPI document in workflow runs, omitted for standalone IR.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// `operationId` when declared.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operation_id: Option<String>,
    /// Uppercase HTTP method.
    pub method: String,
    /// OpenAPI path template.
    pub path: String,
    /// Total exchanges observed for this operation.
    pub hits: usize,
    /// Exchanges where a response body was compared against its JSON Schema.
    pub schema_validated_hits: usize,
    /// Response keys declared in the OpenAPI document (`200`, `4XX`, `default`).
    pub declared_statuses: Vec<String>,
    /// Declared response keys that were exercised at least once.
    pub covered_statuses: Vec<String>,
    /// Declared response keys that were never exercised.
    pub uncovered_statuses: Vec<String>,
    /// Distinct actual HTTP status codes observed (including undeclared ones).
    pub observed_statuses: Vec<u16>,
}

/// Complete contract coverage report across one or more OpenAPI descriptions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct CoverageReport {
    /// Total operations declared across the source descriptions.
    pub operations_total: usize,
    /// Declared operations exercised at least once.
    pub operations_covered: usize,
    /// Operation coverage percentage (`0.0..=100.0`).
    pub operation_coverage_pct: f64,
    /// Total declared response entries (`200`, `404`, `4XX`, `default`) across
    /// all operations.
    pub statuses_total: usize,
    /// Declared response entries matched by at least one reply.
    pub statuses_covered: usize,
    /// Declared response coverage percentage (`0.0..=100.0`).
    pub status_coverage_pct: f64,
    /// Total exchanges observed across all operations.
    pub total_exchanges: usize,
    /// Total exchanges where a response body was schema-validated.
    pub schema_validated_exchanges: usize,
    /// Per-operation breakdown in canonical `(path, method)` order.
    pub operations: Vec<OperationCoverage>,
    /// Operations declared in the spec that were never exercised.
    pub uncovered_operations: Vec<String>,
}

impl CoverageReport {
    /// Renders an aligned console summary table.
    #[must_use]
    pub fn render_console(&self) -> String {
        let mut out = String::from("\ncontract coverage\n=================\n");
        out.push_str(&format!(
            "operations: {}/{} ({:.1}%) | declared responses: {}/{} ({:.1}%) | schema-validated exchanges: {}/{}\n",
            self.operations_covered,
            self.operations_total,
            self.operation_coverage_pct,
            self.statuses_covered,
            self.statuses_total,
            self.status_coverage_pct,
            self.schema_validated_exchanges,
            self.total_exchanges,
        ));
        if !self.uncovered_operations.is_empty() {
            out.push_str("uncovered operations:\n");
            for op in &self.uncovered_operations {
                out.push_str(&format!("  - {op}\n"));
            }
        }
        out
    }
}

/// Internal per-operation state.
#[derive(Debug, Clone)]
struct OpState {
    operation_id: Option<String>,
    method: String,
    path: String,
    responses: Vec<IrResponse>,
    hits: usize,
    schema_validated_hits: usize,
    covered_keys: BTreeSet<String>,
    observed_statuses: BTreeSet<u16>,
}

/// Thread-safe contract coverage collector. Implements [`ExecObserver`] so it
/// can observe [`crate::exec::run_plan_observed`] directly or sit alongside an
/// [`crate::exec::EventObserver`] via [`TeeObserver`].
#[derive(Debug, Default)]
pub struct CoverageTracker {
    sources: Vec<String>,
    ops: Mutex<BTreeMap<(String, String, String), OpState>>,
}

impl CoverageTracker {
    /// Builds a tracker pre-populated with every operation from every OpenAPI
    /// source description compiled into `plan`.
    #[must_use]
    pub fn from_plan(plan: &Plan) -> Self {
        let mut tracker = Self::default();
        for (source, operations) in &plan.spec_operations {
            tracker.sources.push(source.clone());
            tracker.register_source(source, operations);
        }
        tracker
    }

    /// Builds a tracker pre-populated with every operation of `spec`.
    #[must_use]
    pub fn from_spec(spec: &IrSpec) -> Self {
        let tracker = Self::default();
        tracker.register_operations(&spec.operations);
        tracker
    }

    /// Registers additional operations (idempotent by `(method, path)`).
    pub fn register_operations(&self, operations: &[IrOperation]) {
        self.register_source("", operations);
    }

    fn register_source(&self, source: &str, operations: &[IrOperation]) {
        let mut ops = self.ops.lock().expect("coverage lock");
        for op in operations {
            let method = op.method.as_str().to_owned();
            let key = (op.path.clone(), method.clone(), source.to_owned());
            ops.entry(key).or_insert_with(|| OpState {
                operation_id: op.id.clone(),
                method,
                path: op.path.clone(),
                responses: op.responses.clone(),
                hits: 0,
                schema_validated_hits: 0,
                covered_keys: BTreeSet::new(),
                observed_statuses: BTreeSet::new(),
            });
        }
    }

    /// Merges another tracker's declared operations and observations into this
    /// one (used when `suspect test run` runs several Arazzo documents as one
    /// gate).
    pub fn merge_from(&self, other: &Self) {
        let src = other.ops.lock().expect("coverage lock");
        let mut dst = self.ops.lock().expect("coverage lock");
        for (key, state) in src.iter() {
            let entry = dst.entry(key.clone()).or_insert_with(|| OpState {
                operation_id: state.operation_id.clone(),
                method: state.method.clone(),
                path: state.path.clone(),
                responses: state.responses.clone(),
                hits: 0,
                schema_validated_hits: 0,
                covered_keys: BTreeSet::new(),
                observed_statuses: BTreeSet::new(),
            });
            entry.hits += state.hits;
            entry.schema_validated_hits += state.schema_validated_hits;
            entry
                .covered_keys
                .extend(state.covered_keys.iter().cloned());
            entry
                .observed_statuses
                .extend(state.observed_statuses.iter().copied());
        }
    }

    /// Records one HTTP exchange against `(method, path)`.
    pub fn record(&self, method: &str, path: &str, status: u16, schema_validated: bool) {
        let source = match self.sources.as_slice() {
            [] => "",
            [source] => source,
            _ => return,
        };
        self.record_source(source, method, path, status, schema_validated);
    }

    fn record_source(
        &self,
        source: &str,
        method: &str,
        path: &str,
        status: u16,
        schema_validated: bool,
    ) {
        let method = method.to_ascii_uppercase();
        let mut ops = self.ops.lock().expect("coverage lock");
        if let Some(state) = ops.get_mut(&(path.to_owned(), method, source.to_owned())) {
            state.hits += 1;
            if schema_validated {
                state.schema_validated_hits += 1;
            }
            state.observed_statuses.insert(status);
            if let Some(matched) = suspect_ir::response_for(&state.responses, status) {
                state.covered_keys.insert(matched.key());
            }
        }
    }

    /// Computes the immutable [`CoverageReport`] snapshot.
    #[must_use]
    pub fn report(&self) -> CoverageReport {
        let ops = self.ops.lock().expect("coverage lock");
        let mut report = CoverageReport::default();
        for ((_, _, source), state) in ops.iter() {
            let declared_statuses: Vec<String> =
                state.responses.iter().map(IrResponse::key).collect();
            let covered_statuses: Vec<String> = declared_statuses
                .iter()
                .filter(|k| state.covered_keys.contains(*k))
                .cloned()
                .collect();
            let uncovered_statuses: Vec<String> = declared_statuses
                .iter()
                .filter(|k| !state.covered_keys.contains(*k))
                .cloned()
                .collect();

            report.operations_total += 1;
            if state.hits > 0 {
                report.operations_covered += 1;
            } else {
                let mut label = match &state.operation_id {
                    Some(id) => format!("{} {} ({id})", state.method, state.path),
                    None => format!("{} {}", state.method, state.path),
                };
                if !source.is_empty() {
                    label.push_str(&format!(" [{source}]"));
                }
                report.uncovered_operations.push(label);
            }
            report.statuses_total += declared_statuses.len();
            report.statuses_covered += covered_statuses.len();
            report.total_exchanges += state.hits;
            report.schema_validated_exchanges += state.schema_validated_hits;

            report.operations.push(OperationCoverage {
                source: (!source.is_empty()).then(|| source.clone()),
                operation_id: state.operation_id.clone(),
                method: state.method.clone(),
                path: state.path.clone(),
                hits: state.hits,
                schema_validated_hits: state.schema_validated_hits,
                declared_statuses,
                covered_statuses,
                uncovered_statuses,
                observed_statuses: state.observed_statuses.iter().copied().collect(),
            });
        }
        report.operation_coverage_pct =
            percentage(report.operations_covered, report.operations_total);
        report.status_coverage_pct = percentage(report.statuses_covered, report.statuses_total);
        report
    }
}

fn percentage(covered: usize, total: usize) -> f64 {
    if total == 0 {
        100.0
    } else {
        ((covered as f64 / total as f64) * 1000.0).round() / 10.0
    }
}

#[async_trait]
impl ExecObserver for CoverageTracker {
    async fn on_contract_hit(
        &self,
        contract: Option<usize>,
        operation: &OpKey,
        status: u16,
        schema_validated: bool,
    ) {
        if self.sources.is_empty() {
            self.record(
                operation.method.as_str(),
                &operation.path,
                status,
                schema_validated,
            );
        } else if let Some(source) = contract.and_then(|index| self.sources.get(index)) {
            self.record_source(
                source,
                operation.method.as_str(),
                &operation.path,
                status,
                schema_validated,
            );
        }
    }

    async fn on_operation_hit(&self, op: &OpKey, status: u16, schema_validated: bool) {
        self.record(op.method.as_str(), &op.path, status, schema_validated);
    }
}

/// Forwards every [`ExecObserver`] event to two inner observers.
pub struct TeeObserver<'a> {
    /// First observer (e.g. [`crate::exec::EventObserver`]).
    pub first: &'a dyn ExecObserver,
    /// Second observer (e.g. [`CoverageTracker`]).
    pub second: &'a dyn ExecObserver,
}

#[async_trait]
impl ExecObserver for TeeObserver<'_> {
    async fn on_contract_hit(
        &self,
        contract: Option<usize>,
        operation: &OpKey,
        status: u16,
        schema_validated: bool,
    ) {
        self.first
            .on_contract_hit(contract, operation, status, schema_validated)
            .await;
        self.second
            .on_contract_hit(contract, operation, status, schema_validated)
            .await;
    }

    async fn on_workflow_started(&self, wf: &crate::plan::WfPlan, vu: crate::exec::VuId) {
        self.first.on_workflow_started(wf, vu).await;
        self.second.on_workflow_started(wf, vu).await;
    }

    async fn on_step_started(&self, cx: &StepCx<'_>) {
        self.first.on_step_started(cx).await;
        self.second.on_step_started(cx).await;
    }

    async fn on_request(&self, cx: &StepCx<'_>, req: &crate::exec::HttpRequest) {
        self.first.on_request(cx, req).await;
        self.second.on_request(cx, req).await;
    }

    async fn on_response(&self, cx: &StepCx<'_>, status: u16, latency: std::time::Duration) {
        self.first.on_response(cx, status, latency).await;
        self.second.on_response(cx, status, latency).await;
    }

    async fn on_response_validated(&self, cx: &StepCx<'_>, status: u16) {
        self.first.on_response_validated(cx, status).await;
        self.second.on_response_validated(cx, status).await;
    }

    async fn on_operation_hit(&self, op: &OpKey, status: u16, schema_validated: bool) {
        self.first
            .on_operation_hit(op, status, schema_validated)
            .await;
        self.second
            .on_operation_hit(op, status, schema_validated)
            .await;
    }

    async fn on_transport_error(
        &self,
        cx: &StepCx<'_>,
        error: &crate::exec::TransportError,
        latency: std::time::Duration,
    ) {
        self.first.on_transport_error(cx, error, latency).await;
        self.second.on_transport_error(cx, error, latency).await;
    }

    async fn on_check_failed(&self, cx: &StepCx<'_>, check: &str, expected: &str, actual: &str) {
        self.first
            .on_check_failed(cx, check, expected, actual)
            .await;
        self.second
            .on_check_failed(cx, check, expected, actual)
            .await;
    }

    async fn on_criterion(
        &self,
        cx: &StepCx<'_>,
        crit: &crate::plan::CriterionPlan,
        failure: Option<(&str, &str)>,
    ) {
        self.first.on_criterion(cx, crit, failure).await;
        self.second.on_criterion(cx, crit, failure).await;
    }

    async fn on_step_retry(
        &self,
        cx: &StepCx<'_>,
        attempt: u32,
        limit: u32,
        delay: std::time::Duration,
    ) {
        self.first.on_step_retry(cx, attempt, limit, delay).await;
        self.second.on_step_retry(cx, attempt, limit, delay).await;
    }

    async fn on_output(&self, cx: &StepCx<'_>, key: &str, value: &serde_json::Value) {
        self.first.on_output(cx, key, value).await;
        self.second.on_output(cx, key, value).await;
    }

    async fn on_step_done(&self, cx: &StepCx<'_>, sample: &crate::exec::StepSample) {
        self.first.on_step_done(cx, sample).await;
        self.second.on_step_done(cx, sample).await;
    }

    async fn on_workflow_done(
        &self,
        wf: &crate::plan::WfPlan,
        vu: crate::exec::VuId,
        outcome: &crate::exec::WfOutcome,
    ) {
        self.first.on_workflow_done(wf, vu, outcome).await;
        self.second.on_workflow_done(wf, vu, outcome).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use suspect_ir::Method;

    #[test]
    fn tracker_computes_operation_and_status_coverage() {
        let spec = IrSpec {
            operations: vec![
                IrOperation {
                    id: Some("listPets".into()),
                    method: Method::Get,
                    path: "/pets".into(),
                    responses: vec![
                        IrResponse {
                            status: Some(200),
                            ..Default::default()
                        },
                        IrResponse {
                            status: Some(400),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
                IrOperation {
                    id: Some("deletePet".into()),
                    method: Method::Delete,
                    path: "/pets/{petId}".into(),
                    responses: vec![IrResponse {
                        status: Some(204),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let tracker = CoverageTracker::from_spec(&spec);
        tracker.record("GET", "/pets", 200, true);
        let report = tracker.report();
        assert_eq!(report.operations_total, 2);
        assert_eq!(report.operations_covered, 1);
        assert_eq!(report.operation_coverage_pct, 50.0);
        assert_eq!(report.statuses_total, 3);
        assert_eq!(report.statuses_covered, 1);
        assert_eq!(report.schema_validated_exchanges, 1);
        assert_eq!(
            report.uncovered_operations,
            vec!["DELETE /pets/{petId} (deletePet)"]
        );
        let console = report.render_console();
        assert!(console.contains("operations: 1/2 (50.0%)"), "{console}");
        assert!(console.contains("DELETE /pets/{petId}"), "{console}");
    }
}
