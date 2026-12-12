//! Corpus validation suite over the fetched public example specifications.
//!
//! The corpus is the set of real-world and OAI-official specs that the wider
//! OpenAPI toolchain ecosystem (libopenapi, Spectral, Speakeasy) exercises,
//! joined from their original public homes — see `xtask fetch-corpus` for the
//! pinned upstream sources and their licenses.
//!
//! Tiers:
//! - every corpus spec runs the full pipeline (workspace -> semantic
//!   validation -> contract build) with a no-panic guarantee;
//! - the OAI official conformance examples additionally assert error-free
//!   semantic validation;
//! - a committed snapshot report (`fixtures/corpus-report.json`) makes
//!   per-spec diagnostic counts reviewable in PRs. Count drift is a visible
//!   hint, not a failure; file-set drift is a failure.
//!
//! `corpus/` is gitignored and absent on clean checkouts: fetch it first with
//! `cargo xtask fetch-corpus`. Without it the tests skip, unless
//! `SUSPECT_REQUIRE_CORPUS=1` (set by `cargo xtask ci corpus-validation`),
//! which turns a missing or incomplete corpus into a failure. Regenerate the
//! snapshot with
//! `SUSPECT_CORPUS_REPORT_WRITE=1 cargo test -p suspect-cli --test corpus_suite`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use suspect_ir::contract::Contract;
use suspect_oas::Session;
use suspect_ref::WorkspaceBuilder;
use suspect_validate::{Severity, validate_entry};

/// The OAI-published conformance examples: these must validate without a
/// single error-severity finding.
const OAI_OFFICIAL: &[&str] = &[
    "petstore.yaml",
    "petstore-expanded.yaml",
    "api-with-examples.yaml",
    "callback-example.yaml",
    "link-example.yaml",
    "uspto.yaml",
];

/// `SUSPECT_REQUIRE_CORPUS=1`: the corpus job, where skipping would pass a
/// gate that never ran.
fn corpus_required() -> bool {
    std::env::var_os("SUSPECT_REQUIRE_CORPUS").is_some_and(|v| !v.is_empty() && v != "0")
}

/// Skips (or, when the corpus is required, fails) with `what`.
fn skip_corpus(what: &str) {
    assert!(!corpus_required(), "SUSPECT_REQUIRE_CORPUS is set: {what}");
    eprintln!("skipped: {what}");
}

fn corpus_dir() -> Option<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    if dir.join("petstore-expanded.yaml").exists() {
        Some(dir)
    } else {
        skip_corpus("corpus/ is gitignored and absent — run `cargo xtask fetch-corpus`");
        None
    }
}

/// Every YAML/JSON spec currently fetched into the corpus, sorted.
fn corpus_specs(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("corpus dir is readable")
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let ext = path.extension()?.to_str()?;
            if matches!(ext, "yaml" | "yml" | "json") {
                path.file_name()?.to_str().map(String::from)
            } else {
                None
            }
        })
        .collect();
    names.sort();
    names
}

/// One full pipeline pass over a single spec: workspace, semantic validation,
/// and the source-addressed contract build. Never panics on spec content —
/// malformed documents surface as diagnostics, and families semantic
/// validation does not cover (Swagger 2.0) surface as a recorded refusal.
fn run_pipeline(dir: &Path, name: &str) -> SpecResult {
    let workspace = Arc::new(
        WorkspaceBuilder::new()
            .root(dir)
            .build()
            .expect("workspace builds"),
    );
    let session = Session::new(workspace.clone());
    let (errors, warnings, unsupported) = match validate_entry(&session, name) {
        Ok(diags) => (
            diags
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .count(),
            diags
                .iter()
                .filter(|d| d.severity == Severity::Warning)
                .count(),
            false,
        ),
        Err(_) => (0, 0, true),
    };
    let uri = workspace
        .uris()
        .into_iter()
        .find(|uri| uri.as_str().ends_with(name));
    let contract_built = uri.is_some_and(|uri| Contract::from_workspace(&workspace, &uri).is_ok());
    SpecResult {
        name: name.to_string(),
        semantic_errors: errors,
        semantic_warnings: warnings,
        unsupported,
        contract_built,
    }
}

struct SpecResult {
    name: String,
    semantic_errors: usize,
    semantic_warnings: usize,
    /// Semantic validation declines this document's spec family (Swagger 2.0).
    unsupported: bool,
    contract_built: bool,
}

/// The always-on walker check: a tiny local fixture directory (no corpus
/// needed) exercises the same pipeline the corpus tiers use.
#[test]
fn local_fixture_pipeline_produces_located_results_without_panic() {
    let dir = std::env::temp_dir().join(format!(
        "suspect-corpus-suite-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("mini-valid.yaml"),
        "openapi: 3.0.0\ninfo: {title: t, version: '1'}\npaths:\n  /p:\n    get:\n      responses:\n        '200':\n          description: ok\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("mini-dangling-ref.yaml"),
        "openapi: 3.0.0\ninfo: {title: t, version: '1'}\npaths:\n  /p:\n    get:\n      responses:\n        '200':\n          description: ok\n          content:\n            application/json:\n              schema:\n                $ref: '#/components/schemas/Missing'\n",
    )
    .unwrap();

    let valid = run_pipeline(&dir, "mini-valid.yaml");
    assert_eq!(valid.semantic_errors, 0, "valid fixture must be error-free");
    assert!(valid.contract_built, "valid fixture must build a contract");

    let dangling = run_pipeline(&dir, "mini-dangling-ref.yaml");
    assert!(
        dangling.semantic_errors > 0,
        "a dangling ref must surface as an error diagnostic, not a panic"
    );

    std::fs::remove_dir_all(&dir).ok();
}

/// Tier 1: the full pipeline completes on every fetched corpus spec.
#[test]
fn corpus_pipeline_runs_on_every_spec_without_panics() {
    let Some(dir) = corpus_dir() else { return };
    let specs = corpus_specs(&dir);
    assert!(
        !specs.is_empty(),
        "corpus dir exists but holds no specs — re-run fetch-corpus"
    );
    for name in &specs {
        let result = run_pipeline(&dir, name);
        eprintln!(
            "{:<26} errors {:>4}  warnings {:>4}  contract {}{}",
            result.name,
            result.semantic_errors,
            result.semantic_warnings,
            result.contract_built,
            if result.unsupported {
                "  [unsupported family]"
            } else {
                ""
            }
        );
    }
}

/// Tier 2: the OAI-published conformance examples validate error-free.
#[test]
fn oai_official_examples_validate_without_errors() {
    let Some(dir) = corpus_dir() else { return };
    let present: Vec<_> = OAI_OFFICIAL
        .iter()
        .filter(|name| dir.join(name).exists())
        .collect();
    if present.len() < OAI_OFFICIAL.len() - 1 {
        // Tolerate one upstream fetch failure; more means a stale corpus.
        skip_corpus(&format!(
            "OAI example set incomplete ({}/6 present)",
            present.len()
        ));
        return;
    }
    for name in present {
        let result = run_pipeline(&dir, name);
        assert_eq!(
            result.semantic_errors, 0,
            "{name} is an OAI conformance example and must validate without errors"
        );
    }
}

#[test]
fn published_petstore_deletions_agree_across_editor_cli_and_release_plan() {
    let Some(dir) = corpus_dir() else { return };
    assert_petstore_deletions(&dir.join("petstore-expanded.yaml"), "3.0.0");
}

#[test]
fn bundled_petstore_deletions_agree_across_editor_cli_and_release_plan() {
    let old = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/contract-testing/petstore.openapi.yaml");
    assert_petstore_deletions(&old, "3.1.0");
}

fn assert_petstore_deletions(old: &Path, version: &str) {
    let root = tempfile::tempdir().unwrap();
    let new = root.path().join("empty.yaml");
    std::fs::write(
        &new,
        format!("openapi: {version}\ninfo: {{title: Petstore, version: '2'}}\npaths: {{}}\n"),
    )
    .unwrap();
    let workspace = Arc::new(WorkspaceBuilder::new().build().unwrap());
    let entry = suspect_source::Uri::from_path(&new).unwrap();
    let editor = suspect_lsp::commands::compare_revisions(old, &workspace, &entry).unwrap();
    let cli = suspect_cli::commands::breaking::break_findings(old, &new).unwrap();
    let release = suspect_cli::commands::release::plan(old, &new).unwrap();
    assert_eq!(release.semver, "major");
    assert!(cli.iter().any(|finding| {
        finding.severity == "error" && finding.message.contains("path '/pets' removed")
    }));
    assert_eq!(editor.len(), cli.len());
    assert_eq!(release.breaks.len(), cli.len());
    for ((change, finding), note) in editor.iter().zip(cli).zip(release.breaks) {
        assert_eq!(change.message, finding.message);
        assert_eq!(finding.message, note.message);
        assert_eq!(change.impact, note.impact);
    }
}

/// Tier 3: the committed snapshot covers exactly the current corpus file set.
/// Diagnostic-count drift prints a regeneration hint instead of failing, so
/// new rules stay visible without churning the suite.
#[test]
fn corpus_snapshot_report_covers_every_spec() {
    let Some(dir) = corpus_dir() else { return };
    let specs = corpus_specs(&dir);
    let report_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/corpus-report.json");

    if std::env::var("SUSPECT_CORPUS_REPORT_WRITE").is_ok_and(|v| v == "1") {
        let mut entries = serde_json::Map::new();
        for name in &specs {
            let r = run_pipeline(&dir, name);
            entries.insert(
                r.name.clone(),
                serde_json::json!({
                    "semantic_errors": r.semantic_errors,
                    "semantic_warnings": r.semantic_warnings,
                    "unsupported": r.unsupported,
                    "contract_built": r.contract_built,
                }),
            );
        }
        let report = serde_json::json!({
            "format": "suspect.corpus-validation-report.v1",
            "entries": entries,
        });
        std::fs::create_dir_all(report_path.parent().unwrap()).unwrap();
        std::fs::write(
            &report_path,
            serde_json::to_string_pretty(&report).unwrap() + "\n",
        )
        .unwrap();
        eprintln!("wrote {}", report_path.display());
        return;
    }

    let Ok(raw) = std::fs::read_to_string(&report_path) else {
        panic!(
            "snapshot {} is missing — regenerate with SUSPECT_CORPUS_REPORT_WRITE=1 \
             cargo test -p suspect-cli --test corpus_suite",
            report_path.display()
        );
    };
    let report: serde_json::Value = serde_json::from_str(&raw).expect("snapshot parses");
    let entries = report
        .get("entries")
        .and_then(|e| e.as_object())
        .expect("snapshot carries an entries object");

    let mut snapshot_names: Vec<&str> = entries.keys().map(String::as_str).collect();
    snapshot_names.sort_unstable();
    assert_eq!(
        snapshot_names, specs,
        "snapshot file-set drifted from the corpus — regenerate the report"
    );

    for name in &specs {
        let snapshot = &entries[name];
        let result = run_pipeline(&dir, name);
        let snap_errors = snapshot["semantic_errors"].as_u64().unwrap_or(0) as usize;
        let snap_warnings = snapshot["semantic_warnings"].as_u64().unwrap_or(0) as usize;
        if snap_errors != result.semantic_errors || snap_warnings != result.semantic_warnings {
            eprintln!(
                "hint: {name} now has {}/{} errors/warnings (snapshot {}/{}), \
                 consider regenerating the corpus report",
                result.semantic_errors, result.semantic_warnings, snap_errors, snap_warnings
            );
        }
    }
}
