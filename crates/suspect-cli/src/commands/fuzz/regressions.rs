use super::{
    AuthBinding, HttpClient, HttpRequest, Judge, Mutant, OpPlan, Place, Tally, Verdict,
    build_evolved_request, build_request, classify, inject_auth, leaves_the_route, print_examples,
};
use anyhow::{Context, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use suspect_journal::sha256_hex;
use suspect_test::CoverageTracker;
use suspect_test::auth::{AuthConfig, AuthState};
use suspect_test::fuzz::{MUTANT_KINDS, MutantKind, json_reductions, mutant_value};

const FORMAT: &str = "suspect.fuzz-regressions.v1";
const MAX_ATTEMPTS: usize = 128;

/// Opt-in capture, live input reduction and focused reruns.
#[derive(Debug, Default, clap::Args)]
pub struct RegressionArgs {
    /// Save a replay recipe for each operation's first crash and first violation.
    #[arg(long, value_name = "FILE")]
    regressions_out: Option<PathBuf>,
    /// Retry smaller inputs live before saving. Can repeat state-changing requests.
    #[arg(long, requires = "regressions_out")]
    shrink: bool,
    /// Maximum extra live test requests for the entire run (1–128, default 32).
    #[arg(long, requires = "shrink", value_name = "N", value_parser = clap::value_parser!(u32).range(1..=128))]
    shrink_limit: Option<u32>,
    /// Run saved cases against the live server instead of generating new mutants.
    #[arg(long, value_name = "FILE", conflicts_with_all = [
        "regressions_out", "filter", "runs", "negative_auth", "protocol_probes", "evolved",
        "rounds", "per_round"
    ])]
    pub(super) check_regressions: Option<PathBuf>,
}

impl RegressionArgs {
    pub(super) fn capturing(&self) -> bool {
        self.regressions_out.is_some()
    }

    pub(super) fn validate(&self, reports: [Option<&Path>; 4]) -> anyhow::Result<()> {
        if let Some(path) = &self.regressions_out {
            ensure!(
                !path.try_exists()?,
                "refusing to replace {}",
                path.display()
            );
        }
        if let Some(path) = self
            .regressions_out
            .as_ref()
            .or(self.check_regressions.as_ref())
        {
            let normalized =
                |file: &Path| file.canonicalize().or_else(|_| std::path::absolute(file));
            let archive = normalized(path)?;
            for report in reports.into_iter().flatten() {
                ensure!(
                    normalized(report)? != archive,
                    "regression file must not also be a report or journal"
                );
            }
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Archive {
    format: String,
    conformance: String,
    strict_format: bool,
    cases: Vec<Regression>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Regression {
    operation: String,
    method: String,
    seed: Seed,
    auth: Vec<AuthBinding>,
    reductions: Vec<usize>,
    request_sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Seed {
    Mutant { target: usize, kind: MutantKind },
    Evolved(Vec<(usize, MutantKind)>),
    NegativeAuth,
    MalformedJson,
    WrongContentType,
    ExtraField,
}

impl Seed {
    pub(super) fn evolved(plan: &OpPlan, payload: &Value) -> Self {
        let mut fields = Vec::new();
        for (index, target) in plan.targets.iter().enumerate() {
            let field = &target.field;
            if let Some(kind) = MUTANT_KINDS
                .into_iter()
                .find(|kind| payload.get(&field.name) == Some(&mutant_value(&field.schema, *kind)))
            {
                fields.push((index, kind));
            }
        }
        Self::Evolved(fields)
    }

    pub(super) fn request(&self, plan: &OpPlan) -> anyhow::Result<HttpRequest> {
        let target = |index: usize| plan.targets.get(index).context("missing fuzz target");
        match self {
            Self::Mutant {
                target: index,
                kind,
            } => {
                let field = target(*index)?;
                let mutant = Mutant {
                    field: field.field.name.clone(),
                    kind: *kind,
                    value: mutant_value(&field.field.schema, *kind),
                };
                ensure!(
                    !leaves_the_route(&mutant, field.place),
                    "invalid path mutant"
                );
                return Ok(build_request("", plan, &mutant, field.place));
            }
            Self::Evolved(mutations) => {
                let mut payload = serde_json::Map::new();
                for &(index, kind) in mutations {
                    let field = &target(index)?.field;
                    payload.insert(field.name.clone(), mutant_value(&field.schema, kind));
                }
                ensure!(
                    plan.targets
                        .iter()
                        .all(|field| payload.contains_key(&field.field.name)),
                    "cannot reproduce evolved inputs"
                );
                return Ok(build_evolved_request("", plan, &Value::Object(payload)));
            }
            Self::NegativeAuth => ensure!(!plan.security.is_empty(), "operation no longer secured"),
            _ => ensure!(!plan.body_fields.is_empty(), "missing request body fields"),
        }
        let benign = Mutant {
            field: String::new(),
            kind: MUTANT_KINDS[0],
            value: Value::Null,
        };
        let mut request = build_request("", plan, &benign, Place::Body);
        match self {
            Self::MalformedJson => {
                request.body = bytes::Bytes::from_static(b"{\"broken\": [1, 2, ")
            }
            Self::WrongContentType => {
                request
                    .headers
                    .retain(|(name, _)| !name.eq_ignore_ascii_case("content-type"));
                request
                    .headers
                    .push(("content-type".into(), "text/plain".into()));
            }
            Self::ExtraField => {
                let mut body: serde_json::Map<String, Value> =
                    serde_json::from_slice(&request.body)?;
                body.insert("__suspect_unexpected_field__".into(), Value::Bool(true));
                request.body = serde_json::to_vec(&body)?.into();
            }
            _ => {}
        }
        Ok(request)
    }
}

fn fingerprint(request: &HttpRequest, auth: &[AuthBinding]) -> anyhow::Result<String> {
    Ok(sha256_hex(&serde_json::to_vec(&(
        auth,
        &request.method,
        &request.url,
        &request.headers,
        sha256_hex(&request.body),
    ))?))
}

fn reductions<'a>(
    request: &'a HttpRequest,
    body: Option<&'a Value>,
) -> impl Iterator<Item = HttpRequest> + 'a {
    let query = request
        .url
        .split_once('?')
        .into_iter()
        .flat_map(move |(path, raw)| {
            let fields: Vec<_> = raw.split('&').collect();
            (0..fields.len()).flat_map(move |index| {
                let mut replacements = vec![None];
                if let Some((name, value)) = fields[index].split_once('=')
                    && !value.is_empty()
                    && value.is_ascii()
                    && !value.contains('%')
                {
                    let mut lengths = vec![0, value.len() / 2, value.len() - 1];
                    lengths.dedup();
                    replacements.extend(
                        lengths
                            .into_iter()
                            .map(|keep| Some(format!("{name}={}", &value[..keep]))),
                    );
                }
                let fields = fields.clone();
                replacements.into_iter().map(move |replacement| {
                    let mut candidate = request.clone();
                    let mut remaining = fields.clone();
                    match replacement.as_deref() {
                        Some(value) => remaining[index] = value,
                        None => {
                            remaining.remove(index);
                        }
                    }
                    candidate.url = if remaining.is_empty() {
                        path.to_owned()
                    } else {
                        format!("{path}?{}", remaining.join("&"))
                    };
                    candidate
                })
            })
        });
    let headers = request
        .headers
        .iter()
        .enumerate()
        .filter(|(_, (name, _))| !name.eq_ignore_ascii_case("content-type"))
        .map(|(index, _)| {
            let mut candidate = request.clone();
            candidate.headers.remove(index);
            candidate
        });
    let without_body = (!request.body.is_empty()).then(|| {
        let mut candidate = request.clone();
        candidate.body = bytes::Bytes::new();
        candidate
    });
    let smaller = body
        .into_iter()
        .flat_map(json_reductions)
        .filter_map(move |value| {
            let mut candidate = request.clone();
            candidate.body = serde_json::to_vec(&value).ok()?.into();
            Some(candidate)
        });
    query.chain(headers).chain(without_body).chain(smaller)
}

pub(super) struct Campaign<'a> {
    pub http: &'a dyn HttpClient,
    pub auth_state: &'a AuthState,
    pub auth_config: &'a AuthConfig,
    pub judge: Judge<'a>,
    pub strict_format: bool,
    pub base_url: &'a str,
}

impl Campaign<'_> {
    pub(super) async fn prepare(
        &self,
        plan: &OpPlan,
        seed: &Seed,
        request: &mut HttpRequest,
    ) -> Vec<AuthBinding> {
        request
            .url
            .insert_str(0, self.base_url.trim_end_matches('/'));
        if matches!(seed, Seed::NegativeAuth) {
            return Vec::new();
        }
        inject_auth(
            self.http,
            self.auth_state,
            self.auth_config,
            &plan.security,
            request,
        )
        .await
    }

    pub(super) async fn run(
        &self,
        plan: &OpPlan,
        seed: &Seed,
        request: HttpRequest,
        coverage: Option<&CoverageTracker>,
        authenticated_replay: bool,
    ) -> Verdict {
        let outcome = self.http.execute(request).await;
        if let (Some(tracker), Ok(response)) = (coverage, &outcome) {
            tracker.record(&plan.method, &plan.path, response.status, false);
        }
        if authenticated_replay
            && let Ok(response) = &outcome
            && matches!(response.status, 401 | 403)
        {
            return Verdict::Violation(format!(
                "regression not verified: authentication rejected with status {}",
                response.status
            ));
        }
        if matches!(seed, Seed::NegativeAuth)
            && let Ok(response) = &outcome
        {
            let status = response.status;
            return match status {
                500.. => {
                    Verdict::Crash(format!("unauthenticated request returned status {status}"))
                }
                200..300 => Verdict::Violation(format!(
                    "unauthenticated request to secured operation succeeded with status {status} (expected 401/403)"
                )),
                _ => Verdict::Survived,
            };
        }
        classify(outcome, plan, self.judge)
    }

    pub(super) async fn export(
        &self,
        args: &RegressionArgs,
        plans: &[OpPlan],
        tallies: &[(String, Tally)],
    ) -> anyhow::Result<()> {
        let Some(path) = &args.regressions_out else {
            return Ok(());
        };
        let limit = if args.shrink {
            args.shrink_limit.unwrap_or(32)
        } else {
            0
        };
        let mut attempts = 0;
        let mut sent = 0;
        let mut cases = Vec::new();
        for (plan, (_, tally)) in plans.iter().zip(tallies) {
            for (failure, seed, auth) in &tally.examples {
                let mut request = seed.request(plan)?;
                let mut edits = Vec::new();
                while attempts < limit {
                    let mut accepted = None;
                    let body = serde_json::from_slice(&request.body).ok();
                    for (index, candidate) in reductions(&request, body.as_ref()).enumerate() {
                        attempts += 1;
                        let mut live = candidate.clone();
                        if self.prepare(plan, seed, &mut live).await == *auth {
                            sent += 1;
                            if self.run(plan, seed, live, None, false).await == *failure {
                                accepted = Some((index, candidate));
                                break;
                            }
                        }
                        if attempts == limit {
                            break;
                        }
                    }
                    let Some((index, smaller)) = accepted else {
                        break;
                    };
                    edits.push(index);
                    request = smaller;
                }
                cases.push(Regression {
                    operation: plan.label.clone(),
                    method: plan.method.clone(),
                    seed: seed.clone(),
                    auth: auth.clone(),
                    reductions: edits,
                    request_sha256: fingerprint(&request, auth)?,
                });
            }
        }
        if cases.is_empty() {
            println!("No failures to save; no regression file written.");
            return Ok(());
        }
        let count = cases.len();
        let archive = Archive {
            format: FORMAT.to_owned(),
            conformance: self.judge.level.as_str().to_owned(),
            strict_format: self.strict_format,
            cases,
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let file = std::fs::File::create_new(path)
            .with_context(|| format!("create regression file {}", path.display()))?;
        serde_json::to_writer_pretty(file, &archive)?;
        println!(
            "Saved {count} fuzz regression(s) to {} ({sent} extra live requests).",
            path.display()
        );
        Ok(())
    }

    pub(super) async fn check(
        &self,
        file: &Path,
        plans: &[OpPlan],
        coverage: &CoverageTracker,
    ) -> anyhow::Result<Vec<(String, Tally)>> {
        let archive: Archive = serde_json::from_slice(&std::fs::read(file)?)?;
        ensure!(
            archive.format == FORMAT,
            "unsupported fuzz regression format"
        );
        ensure!(!archive.cases.is_empty(), "empty fuzz regression file");
        ensure!(
            archive.conformance == self.judge.level.as_str()
                && archive.strict_format == self.strict_format,
            "check requires the original conformance and strict-format settings"
        );
        let mut prepared = Vec::new();
        let mut remaining = MAX_ATTEMPTS;
        for case in archive.cases {
            let plan = plans
                .iter()
                .find(|plan| plan.label == case.operation && plan.method == case.method)
                .with_context(|| format!("unknown regression operation {}", case.operation))?;
            let mut request = case.seed.request(plan)?;
            for index in case.reductions {
                ensure!(index < remaining, "invalid regression reduction budget");
                remaining -= index + 1;
                let body = serde_json::from_slice(&request.body).ok();
                let smaller = reductions(&request, body.as_ref())
                    .nth(index)
                    .context("stale regression reduction")?;
                request = smaller;
            }
            ensure!(
                case.request_sha256 == fingerprint(&request, &case.auth)?,
                "cannot reproduce {}: generated request has changed",
                plan.label
            );
            prepared.push((plan, case.seed, case.auth, request));
        }
        for (plan, seed, expected, request) in &mut prepared {
            let actual = self.prepare(plan, seed, request).await;
            ensure!(
                actual == *expected,
                "cannot reproduce {}: credential injection changed; supply the original auth schemes and placements",
                plan.label
            );
        }
        let mut tallies = std::collections::BTreeMap::<String, Tally>::new();
        for (plan, seed, auth, request) in prepared {
            let verdict = self
                .run(plan, &seed, request, Some(coverage), !auth.is_empty())
                .await;
            tallies
                .entry(plan.label.clone())
                .or_default()
                .record(verdict, &auth, || seed);
        }
        for (label, tally) in &tallies {
            println!(
                "{:<44} crashes: {} violations: {}",
                label, tally.crashes, tally.violations
            );
            print_examples(tally);
        }
        Ok(tallies.into_iter().collect())
    }
}
