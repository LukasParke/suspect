//! Guided, preview-first setup and the offline Petstore walkthrough.

mod demo;

use std::num::NonZeroU16;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, ensure};
use clap::Args;
use serde_json::json;
use suspect_artifact::{Artifact, ArtifactBatch, Change};
use suspect_ir::IrSpec;
use suspect_lsp::docs_gen;
use suspect_ref::Workspace;
use suspect_source::{Source, Uri};
use suspect_test::arazzo_gen::{self, ArazzoGenOpts};

use super::{check, gateway, project};
pub use demo::{DemoArgs, demo};

const SUITE: &str = "tests/suspect.arazzo.yaml";
const DOCS: &str = "suspect-api.html";
const PUBLISHED: &str = "suspect.published.yaml";
const ACTION: &str = ".github/workflows/suspect.yml";

/// Guided project setup for an existing OpenAPI description.
#[derive(Debug, Args)]
pub struct InitArgs {
    /// OpenAPI 3.x entry document. Project files go beside it.
    #[arg(long, value_name = "SPEC")]
    pub from: PathBuf,
    /// Include a read-only GitHub Actions check at the Git root.
    #[arg(long)]
    pub github_actions: bool,
    /// Start a contract-enforcing local mock after writing. Ctrl-C stops it.
    #[arg(long)]
    pub mock: bool,
    /// Local mock port for the generated tests (defaults to the configured gateway port).
    #[arg(short = 'p', long)]
    pub port: Option<NonZeroU16>,
    /// Write the previewed files. Never replaces different existing content.
    #[arg(long)]
    pub yes: bool,
}

/// Checks an entry and previews or creates the starter project.
///
/// # Errors
/// An unreadable input, unsupported description, unsafe target or conflicting file.
pub fn init(args: &InitArgs) -> anyhow::Result<i32> {
    let entry = std::path::absolute(&args.from)?;
    ensure!(
        entry.symlink_metadata()?.is_file(),
        "expected a regular file, not a symlink or directory: {}",
        entry.display()
    );
    let dir = entry.parent().context("expected a file path")?;
    let filename = entry
        .file_name()
        .and_then(|name| name.to_str())
        .context("expected a UTF-8 spec filename")?;
    ensure!(
        !filename.eq_ignore_ascii_case(PUBLISHED),
        "rename the source: {PUBLISHED} is reserved for project builds"
    );
    let uri = Uri::from_path(&entry.canonicalize()?)?;
    let resolved = crate::settings::resolve_one(&entry, suspect_config::Layer::flags())?;
    let options = check::Options::new(&resolved, None, Some(false), None);
    let result = check::run(std::slice::from_ref(&entry), &resolved, &options)?;
    let baseline = resolved
        .settings
        .check
        .baseline
        .as_deref()
        .map(check::baseline::Baseline::read)
        .transpose()?;
    let shown = check::Shown::new(&result, baseline.as_ref());
    let (errors, other) = shown.counts();
    println!("Built-in checks: {errors} error(s), {other} other finding(s).");
    if errors + other > 0 {
        if errors > 0 {
            check::print(&result, &shown, crate::FindingsFormat::Text)?;
        }
        println!("Inspect findings: suspect check {}", quoted(&args.from));
        if shown
            .new_findings()
            .any(|finding| finding.document == uri && super::fix::can_propose(finding))
        {
            println!("Preview safe edits: suspect fix {}", quoted(&args.from));
        }
    }
    if errors > 0 {
        println!("Resolve the errors before setup. No files written.");
        return Ok(1);
    }

    let workspace = result.documents.workspace(&uri)?;
    let handle = workspace.get(&uri).context("missing checked spec")?;
    let spec = IrSpec::from_workspace(workspace, &uri).map_err(anyhow::Error::msg)?;
    ensure!(
        !spec.operations.is_empty(),
        "no HTTP operations to test in {}",
        entry.display()
    );
    let (suite, count) = starter_suite(&spec, &uri, workspace)?;
    println!(
        "{}: {} operations, {} schemas, {count} contract workflow(s) compiled.",
        spec.title,
        spec.operations.len(),
        spec.schemas.len()
    );

    let port = args
        .port
        .map_or(resolved.settings.gateway.port, NonZeroU16::get);
    ensure!(
        port != 0,
        "use --port to choose a nonzero port for the generated tests"
    );
    let base_url = format!("http://127.0.0.1:{port}");
    let mut manifest = json!({
        "version": 1,
        "name": spec.title,
        "entry": filename,
        "publish": { "output": PUBLISHED },
        "docs": { "style": "html", "output": DOCS },
        "tests": { "arazzo": [SUITE], "base_url": base_url }
    });

    let root = if args.github_actions {
        dir.ancestors()
            .find(|ancestor| ancestor.join(".git").exists())
            .unwrap_or(dir)
    } else {
        dir
    };
    let project_dir = dir.strip_prefix(root)?;
    let target = |name: &str| {
        let path = project_dir.join(name);
        #[cfg(windows)]
        let path = PathBuf::from(path.to_string_lossy().replace('\\', "/"));
        path
    };
    let mut files = Vec::new();
    if let Some(config) = suspect_config::discover::discover(&entry).config {
        println!("Keep settings: {}", config.display());
        if config == dir.join(project::SETTINGS_FILE) {
            manifest["config"] = project::SETTINGS_FILE.into();
        }
    } else {
        manifest["config"] = project::SETTINGS_FILE.into();
        files.push((
            target(project::SETTINGS_FILE),
            project::SETTINGS_TEMPLATE.to_owned(),
        ));
    }
    files.extend([
        (
            target(suspect_config::MANIFEST_NAME),
            format!("{}\n", serde_json::to_string_pretty(&manifest)?),
        ),
        (target(SUITE), suite),
        (
            target(DOCS),
            docs_gen::render_html(&docs_gen::extract(handle.doc())),
        ),
        (
            target(PUBLISHED),
            suspect_overlay::Value::from_node(handle.doc().root()).to_yaml(),
        ),
    ]);
    if args.github_actions {
        files.push((
            ACTION.into(),
            include_str!("onboarding/workflow.yml").to_owned(),
        ));
    }
    if args.mock {
        println!("Local mock: {base_url} (foreground, Ctrl-C to stop).");
    }
    apply(root, &files, args.yes)?;
    if !args.yes {
        return Ok(0);
    }

    println!("Open {} for the API reference.", dir.join(DOCS).display());
    println!("From {}:", dir.display());
    println!("  suspect project check");
    if !args.mock {
        println!(
            "  suspect traffic gateway {} --mode mock --enforce -p {port}",
            quoted(Path::new(filename))
        );
    }
    println!("In a second terminal, from the same directory:");
    println!("  suspect test run {SUITE} --base-url {base_url} --coverage");
    if args.mock {
        return gateway::gateway(
            &entry,
            port,
            "mock",
            None,
            None,
            true,
            0,
            0,
            None,
            0,
            None,
            None,
            &[],
            &[],
        );
    }
    Ok(0)
}

fn starter_suite(
    spec: &IrSpec,
    uri: &Uri,
    workspace: &Arc<Workspace>,
) -> anyhow::Result<(String, usize)> {
    let opts = ArazzoGenOpts {
        source_url: format!(
            "../{}",
            uri.as_str()
                .rsplit('/')
                .next()
                .context("missing source filename")?
        ),
        ..Default::default()
    };
    let mut suite = arazzo_gen::generate_arazzo(spec, &opts);
    if suite["workflows"].as_array().is_some_and(Vec::is_empty) {
        let mut workflows = Vec::new();
        for (index, operation) in spec.operations.iter().enumerate() {
            if let Some(step) = arazzo_gen::standalone_step(spec, operation, &opts.source_name) {
                workflows.push(json!({
                    "workflowId": format!("operation-{}", index + 1),
                    "summary": format!("{} {}", operation.method, operation.path),
                    "steps": [step],
                }));
            }
        }
        suite["workflows"] = workflows.into();
    }
    let suite = arazzo_gen::render_yaml(&suite);
    let suite_doc = suspect_low::LowDoc::parse(
        uri.join(SUITE)?,
        Source::from_vec(suite.as_bytes().to_vec()),
    );
    let plan = suspect_test::compile_plan(&suite_doc, workspace)?;
    ensure!(
        !plan.workflows.is_empty(),
        "no executable workflows could be generated"
    );
    Ok((suite, plan.workflows.len()))
}

pub(super) fn quoted(path: &Path) -> String {
    let mut value = path.to_string_lossy();
    if value.starts_with('-') {
        value.to_mut().insert_str(0, "./");
    }
    if value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"._/-".contains(&byte))
    {
        value.into_owned()
    } else {
        let apostrophe = if cfg!(windows) { "''" } else { "'\\''" };
        format!("'{}'", value.replace('\'', apostrophe))
    }
}

fn apply(root: &Path, files: &[(PathBuf, String)], yes: bool) -> anyhow::Result<()> {
    let batch = ArtifactBatch::prepare(
        root,
        files.iter().map(|(path, content)| Artifact {
            path,
            content: content.as_bytes(),
        }),
    )?;
    println!("Project files in {}:", batch.root().display());
    for file in batch.files() {
        let status = match file.change() {
            Change::Changed => "CONFLICT",
            Change::Created => "create",
            Change::Unchanged => "keep",
        };
        println!("  {status:8} {}", file.path().display());
    }
    ensure!(
        batch
            .files()
            .iter()
            .all(|file| file.change() != Change::Changed),
        "refusing to overwrite existing files; no files written"
    );
    if yes {
        batch.commit()?;
    } else {
        println!("Preview only. Rerun with --yes to write these files.");
    }
    Ok(())
}
