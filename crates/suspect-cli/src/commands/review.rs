#![doc = "One local change review, joining compatibility, runtime proofs, traffic and consumers."]

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use serde::Serialize;
use suspect_codegen::backend::{Backend, TargetConfig};
use suspect_codegen::compatibility::{Change, CompatibilityReport, Impact, Location};
use suspect_codegen::generation_session::SessionConfig;
use suspect_lsp::consumers::{self, ConsumerReport};
use suspect_source::Uri;

use super::{breaking, codegen_compare, impact, project, proof, release, sdk};
use crate::baseline::{self, Snapshot};

#[doc = "Review two local OpenAPI revisions or compare a project against Git."]
#[derive(Debug, clap::Args)]
pub struct ReviewArgs {
    #[arg(requires = "new", help = "Previous OpenAPI document (file mode)")]
    old: Option<PathBuf>,
    #[arg(requires = "old", help = "Candidate OpenAPI document (file mode)")]
    new: Option<PathBuf>,
    #[arg(long, conflicts_with_all = ["old", "new"], value_name = "REF", help = "Git baseline; defaults to diff.baseline")]
    base: Option<String>,
    #[arg(long, conflicts_with_all = ["old", "new"], value_name = "SPEC", help = "Working copy to compare with Git (default: project entry)")]
    current: Option<PathBuf>,
    #[arg(
        long,
        value_name = "FILE",
        help = "Check recorded requests and replies against both revisions"
    )]
    cassette: Option<PathBuf>,
    #[arg(
        long,
        requires = "new_sdk",
        value_name = "SESSION",
        help = "Previous SDK session configuration"
    )]
    old_sdk: Option<PathBuf>,
    #[arg(
        long,
        requires = "old_sdk",
        value_name = "SESSION",
        help = "Candidate SDK session configuration"
    )]
    new_sdk: Option<PathBuf>,
    #[arg(
        long,
        value_name = "DIR",
        help = "Find affected TypeScript calls, workflow steps and SDK versions"
    )]
    consumers: Option<PathBuf>,
    #[arg(
        long,
        requires = "consumers",
        value_name = "FILE",
        help = "Create a review-only migration patch for bound renames"
    )]
    patch_out: Option<PathBuf>,
    #[arg(
        long,
        conflicts_with = "check_regressions",
        value_name = "FILE",
        help = "Save verified counterexamples as a new offline regression suite"
    )]
    regressions_out: Option<PathBuf>,
    #[arg(
        long,
        value_name = "FILE",
        help = "Replay saved examples instead of searching for new ones"
    )]
    check_regressions: Option<PathBuf>,
    #[command(flatten)]
    report: crate::Report,
}

#[derive(Debug, Serialize, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "kebab-case")]
enum Verdict {
    #[default]
    Passed,
    ReviewRequired,
    Breaking,
}

impl Verdict {
    fn record(&mut self, impact: Impact) {
        let verdict = match impact {
            Impact::Compatible => Self::Passed,
            Impact::PotentiallyBreaking | Impact::Unknown => Self::ReviewRequired,
            Impact::Breaking => Self::Breaking,
        };
        if verdict > *self {
            *self = verdict;
        }
    }
}

#[derive(Serialize)]
struct Review {
    format: &'static str,
    verdict: Verdict,
    baseline: String,
    candidate: PathBuf,
    limitations: Vec<String>,
    findings: Vec<breaking::BreakFinding>,
    wire: Vec<Change>,
    proofs: Vec<proof::Proof>,
    replayed: bool,
    traffic: Option<impact::ImpactReport>,
    sdk: Option<Vec<release::SdkRecommendation>>,
    consumers: Option<ConsumerReport>,
}

impl Review {
    fn include_sdk(&mut self, report: CompatibilityReport) {
        for change in report
            .wire
            .iter()
            .chain(report.native.iter().flat_map(|target| &target.changes))
        {
            self.verdict.record(change.impact);
        }
        let packages = release::sdk_recommendations(&report);
        if packages.iter().any(|package| package.review_required) {
            self.verdict.record(Impact::Unknown);
        }
        self.sdk.get_or_insert_default().extend(packages);
    }

    fn print(&self) -> Result<()> {
        let verdict = match self.verdict {
            Verdict::Passed => "PASS within the checked scope",
            Verdict::ReviewRequired => "REVIEW REQUIRED",
            Verdict::Breaking => "BREAKING",
        };
        println!(
            "{verdict}  {} → {}",
            self.baseline,
            self.candidate.display()
        );
        for finding in &self.findings {
            println!(
                "  {}:{}:{}  [{}] {}",
                finding.file, finding.line, finding.col, finding.severity, finding.message
            );
        }
        for limitation in &self.limitations {
            println!("  Not assessed: {limitation}");
        }
        for change in self
            .wire
            .iter()
            .filter(|change| change.impact == Impact::Compatible)
        {
            let before = change.operation_id_before.as_deref();
            let after = change.operation_id_after.as_deref();
            match (before, after) {
                (Some(previous), Some(current)) if previous != current => {
                    println!("  Wire compatible: operationId {previous} → {current}");
                }
                _ => println!(
                    "  Wire compatible: {} · {}: {}",
                    after.or(before).unwrap_or(&change.code),
                    change.subject,
                    change.message
                ),
            }
        }
        let guidance = self
            .wire
            .iter()
            .filter(|change| !change.migration.is_empty())
            .map(|change| change.migration.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        for action in guidance {
            println!("  → {action}");
        }
        if self.proofs.is_empty() {
            if self.replayed {
                println!("No saved counterexample still fails.");
            } else {
                println!("No verified counterexample found. The search is bounded.");
            }
        }
        for proof in &self.proofs {
            let direction = if proof.direction == "request" {
                "old request rejected by candidate"
            } else {
                "candidate response rejected by old contract"
            };
            let evidence = match proof.recording_id {
                Some(id) => format!("observed #{id}, anonymized"),
                None => proof.evidence.clone(),
            };
            println!("\n{}  [{evidence}, {direction}]", proof.operation);
            println!("  {}", serde_json::to_string(&proof.example)?);
            println!("  {}", proof.reason);
        }
        if let Some(traffic) = &self.traffic {
            println!(
                "\nTraffic: {} exchanges, {} new request rejection(s), {} historical response mismatch(es), {} already failing, {} unknown",
                traffic.evaluated,
                traffic.request_breaks,
                traffic.response_mismatches,
                traffic.already_failing,
                traffic.unknown
            );
            for (consumer, exchanges) in &traffic.by_consumer {
                println!(
                    "  {}: {} affected exchange(s)",
                    consumer.escape_default(),
                    exchanges.len()
                );
            }
        } else {
            println!("Traffic: not checked (supply --cassette).");
        }
        if let Some(packages) = &self.sdk {
            for package in packages {
                println!(
                    "{} · {}: {}",
                    package.backend, package.package_name, package.semver
                );
                for action in &package.migrations {
                    println!("  → {action}");
                }
            }
        } else {
            println!("SDKs: not checked (supply --old-sdk and --new-sdk).");
        }
        if let Some(consumers) = &self.consumers {
            println!("Local consumer evidence (not a compatibility proof):");
            print!("{}", consumers.summary());
        } else {
            println!("Consumer code: not checked (supply --consumers).");
        }
        Ok(())
    }
}

fn sdk_sessions(targets: &[project::CodegenTarget]) -> Result<BTreeMap<&str, SessionConfig>> {
    let mut sessions = BTreeMap::new();
    for config in targets {
        let backend = Backend::ALL
            .iter()
            .copied()
            .find(|backend| backend.name() == config.profile)
            .with_context(|| format!("unknown project SDK profile: {}", config.profile))?;
        let target = TargetConfig {
            backend,
            package_name: config.package_name.clone(),
            package_version: config.package_version.clone(),
            import_name: config.import_name.clone(),
        };
        let session = SessionConfig {
            targets: vec![target],
            operation_ids: config.operation_id.clone(),
            generation: config.generation.clone(),
            ..SessionConfig::default()
        };
        ensure!(
            sessions.insert(config.name.as_str(), session).is_none(),
            "duplicate project codegen name: {}",
            config.name
        );
    }
    Ok(sessions)
}

fn project_review(
    review: &mut Review,
    snapshot: &Snapshot,
    current: &project::ProjectManifest,
) -> Result<()> {
    let manifest = current.root.join(suspect_config::MANIFEST_NAME);
    let previous = snapshot
        .related(&manifest)?
        .map(|bytes| project::parse_manifest_text(&manifest, std::str::from_utf8(&bytes)?))
        .transpose()?;
    if previous
        .as_ref()
        .is_some_and(|old| old.entry != current.entry)
    {
        review
            .limitations
            .push("the project entry changed; compare both entry documents explicitly".into());
    }
    if previous
        .iter()
        .chain([current])
        .any(|project| !project.overlays.is_empty() || !project.profiles.is_empty())
    {
        review.limitations.push(
            "project overlays and publication profiles; compare the published artifacts explicitly"
                .into(),
        );
    }
    if !review.limitations.is_empty() {
        review.verdict.record(Impact::Unknown);
        return Ok(());
    }
    if review.sdk.is_some() {
        return Ok(());
    }
    let mut old_sessions =
        sdk_sessions(previous.as_ref().map_or(&[], |old| old.codegen.as_slice()))?;
    let mut new_sessions = sdk_sessions(&current.codegen)?;
    if old_sessions.is_empty() && new_sessions.is_empty() {
        return Ok(());
    }
    let before = sdk::SharedSpec::compile(snapshot)?;
    let after = sdk::SharedSpec::compile(&current.entry)?;
    let names: std::collections::BTreeSet<_> = old_sessions
        .keys()
        .chain(new_sessions.keys())
        .copied()
        .collect();
    for name in names {
        let old = old_sessions.remove(name).unwrap_or_default();
        let new = new_sessions.remove(name).unwrap_or_default();
        review.include_sdk(codegen_compare::compare_configs(
            before.contract.clone(),
            after.contract.clone(),
            &old,
            &new,
        )?);
    }
    Ok(())
}

fn git_location(location: &mut Location, snapshot: &Snapshot, reference: &str) {
    if let Ok(uri) = Uri::parse(&location.document)
        && let Some(path) = uri.as_path()
        && let Ok(relative) = path.strip_prefix(snapshot.root())
    {
        location.document = format!("{reference}:{}", relative.display());
    }
}

fn inspect(args: &ReviewArgs, old: &Path, new: &Path, baseline: String) -> Result<Review> {
    let (findings, wire) = breaking::compare_revisions(old, new)?;
    ensure!(
        crate::load_doc(new)?.sniff_family() != suspect_low::SpecFamily::Oas2,
        "review needs OpenAPI 3.x; use suspect upgrade or diff breaking for Swagger 2.0"
    );
    let consumers = args
        .consumers
        .as_deref()
        .map(|root| consumers::analyze_changes(old, new, root, &wire).map_err(anyhow::Error::msg))
        .transpose()?;
    let mut verdict = Verdict::default();
    if consumers
        .as_ref()
        .is_some_and(|report| !report.warnings.is_empty() || report.migration_required)
    {
        verdict.record(Impact::Unknown);
    }
    for finding in &findings {
        verdict.record(finding.impact);
    }
    for change in &wire {
        verdict.record(change.impact);
    }
    let traffic = args
        .cassette
        .as_deref()
        .map(|path| impact::analyze(old, new, path))
        .transpose()?;
    if let Some(traffic) = &traffic {
        if traffic.request_breaks > 0 {
            verdict.record(Impact::Breaking);
        } else if traffic.fails() {
            verdict.record(Impact::Unknown);
        }
    }
    let proofs = if let Some(input) = &args.check_regressions {
        proof::check_regressions(old, new, input)?
    } else {
        proof::prove(old, new, args.cassette.as_deref())?
    };
    if !proofs.is_empty() {
        verdict.record(Impact::Breaking);
    }
    let mut review = Review {
        format: "suspect.review.v1",
        verdict,
        baseline,
        candidate: new.to_owned(),
        limitations: Vec::new(),
        findings,
        wire,
        proofs,
        replayed: args.check_regressions.is_some(),
        traffic,
        sdk: None,
        consumers,
    };
    if let (Some(before), Some(after)) = (&args.old_sdk, &args.new_sdk) {
        review.include_sdk(codegen_compare::compare_bound_sessions(
            before, after, old, new,
        )?);
    }
    Ok(review)
}

fn run(args: &ReviewArgs) -> Result<Review> {
    if let (Some(old), Some(new)) = (&args.old, &args.new) {
        return inspect(args, old, new, old.display().to_string());
    }
    let project = if args.current.is_none() {
        let manifest = suspect_config::discover::discover(Path::new(".")).manifest
            .context("provide OLD NEW or --current SPEC with --base REF, or run inside a Suspect project")?;
        Some(project::parse_manifest(&manifest)?)
    } else {
        None
    };
    let new = args
        .current
        .as_deref()
        .or_else(|| project.as_ref().map(|project| project.entry.as_path()))
        .context("missing current OpenAPI document")?;
    let reference = baseline::resolve_ref(new, args.base.clone(), "--base")?;
    let snapshot = baseline::materialize(&reference, new)?;
    let mut review = inspect(args, &snapshot, new, reference.clone())?;
    if let Some(project) = &project {
        project_review(&mut review, &snapshot, project)?;
    }
    for change in &mut review.wire {
        for location in change.source_before.iter_mut().chain(
            change
                .schema_deltas
                .iter_mut()
                .filter_map(|delta| delta.source_before.as_mut()),
        ) {
            git_location(location, &snapshot, &reference);
        }
    }
    if let Some(consumers) = &mut review.consumers {
        for location in consumers
            .operations
            .iter_mut()
            .flat_map(|item| &mut item.sources)
        {
            git_location(location, &snapshot, &reference);
        }
    }
    Ok(review)
}

#[doc = "Run a local change review. Returns 1 on demonstrated breaks or unresolved risks.\n\n# Errors\nInvalid inputs or an unavailable requested output."]
pub fn review(args: &ReviewArgs) -> Result<i32> {
    if let (Some(cases), Some(patch)) = (&args.regressions_out, &args.patch_out) {
        ensure!(
            Uri::from_path(cases)? != Uri::from_path(patch)?,
            "regression and migration outputs must be separate files"
        );
    }
    let review = run(args)?;
    let patch = args
        .patch_out
        .as_ref()
        .zip(review.consumers.as_ref())
        .map(|(path, consumers)| (path, consumers.migration_patch()));
    if let Some((path, text)) = &patch
        && !text.is_empty()
    {
        ensure!(
            !path.try_exists()?,
            "patch already exists: {}",
            path.display()
        );
    }
    if let Some(path) = &args.regressions_out
        && !review.proofs.is_empty()
    {
        proof::write_regressions(&review.proofs, path)?;
        eprintln!(
            "Wrote {} verified case(s) to {}",
            review.proofs.len(),
            path.display()
        );
    }
    if let Some((path, text)) = patch {
        if text.is_empty() {
            eprintln!("No unambiguous migration patch to save.");
        } else {
            std::fs::File::create_new(path)?.write_all(text.as_bytes())?;
            eprintln!("Wrote review-only migration patch to {}", path.display());
        }
    }
    if args.report.format.is_json() {
        println!("{}", serde_json::to_string_pretty(&review)?);
    } else {
        review.print()?;
    }
    Ok(i32::from(review.verdict != Verdict::Passed))
}
