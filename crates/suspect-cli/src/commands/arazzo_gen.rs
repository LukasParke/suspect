//! `suspect gen arazzo` — synthesize an executable Arazzo 1.0.1 contract test
//! suite from an OpenAPI 3.x description.

use std::path::{Path, PathBuf};

use clap::Args;
use suspect_ir::IrSpec;
use suspect_source::Uri;
use suspect_test::arazzo_gen::{ArazzoGenOpts, generate_arazzo, generate_arazzo_yaml};

use crate::DocFormat;

/// Arguments for `suspect gen arazzo`.
#[derive(Debug, Args)]
pub struct ArazzoGenArgs {
    /// Entry OpenAPI 3.x document.
    #[arg(required = true)]
    pub spec: PathBuf,
    /// Write the Arazzo document here instead of stdout.
    #[arg(short = 'o', long = "output", value_name = "FILE")]
    pub output: Option<PathBuf>,
    /// Output serialization [default: inferred from `--output`, else yaml].
    #[arg(long = "to", value_enum)]
    pub to: Option<DocFormat>,
    /// `sourceDescriptions[0].name` (default: spec file stem).
    #[arg(long = "source-name", value_name = "NAME")]
    pub source_name: Option<String>,
    /// `sourceDescriptions[0].url` (default: path relative to `--output`, else
    /// spec filename).
    #[arg(long = "source-url", value_name = "URL")]
    pub source_url: Option<String>,
    /// Override `info.title` on the generated Arazzo document.
    #[arg(long)]
    pub title: Option<String>,
    /// Verify that `--output` matches the generated document without writing;
    /// exit 1 when it drifts or does not exist.
    #[arg(long, requires = "output")]
    pub check: bool,
}

/// Generates (or verifies) an Arazzo 1.0.1 contract test suite from an OpenAPI
/// description.
///
/// # Errors
/// Propagates workspace loading, IR compilation, and IO failures.
pub fn arazzo_gen(args: &ArazzoGenArgs) -> anyhow::Result<i32> {
    let ws = super::workspace_for_entry(&args.spec)?;
    let uri = Uri::from_path(&args.spec)?;
    let ir = IrSpec::from_workspace(&ws, &uri)
        .map_err(|e| anyhow::anyhow!("IR compilation failed: {e}"))?;

    let source_name = args.source_name.clone().unwrap_or_else(|| {
        args.spec
            .file_stem()
            .map(|s| s.to_string_lossy().replace('.', "_"))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "api".to_owned())
    });
    let source_url = args
        .source_url
        .clone()
        .unwrap_or_else(|| relative_source_url(&args.spec, args.output.as_deref()));

    let opts = ArazzoGenOpts {
        source_name,
        source_url,
        title: args.title.clone(),
    };

    let format = args.to.unwrap_or_else(|| {
        if args
            .output
            .as_deref()
            .and_then(Path::extension)
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        {
            DocFormat::Json
        } else {
            DocFormat::Yaml
        }
    });

    let rendered = match format {
        DocFormat::Json => format!(
            "{}\n",
            serde_json::to_string_pretty(&generate_arazzo(&ir, &opts))?
        ),
        DocFormat::Yaml => generate_arazzo_yaml(&ir, &opts),
    };

    if args.check {
        let Some(path) = &args.output else {
            anyhow::bail!("--check requires --output <FILE>");
        };
        let existing = std::fs::read_to_string(path).unwrap_or_default();
        if existing.trim() == rendered.trim() {
            eprintln!("arazzo suite up to date: {}", path.display());
            return Ok(0);
        }
        eprintln!(
            "stale: {} differs from generated Arazzo suite (run `suspect gen arazzo` to refresh)",
            path.display()
        );
        return Ok(1);
    }

    match &args.output {
        Some(path) => {
            crate::args::write_report(path, &rendered)?;
            eprintln!("arazzo → {} ({} bytes)", path.display(), rendered.len());
        }
        None => print!("{rendered}"),
    }
    Ok(0)
}

/// Computes a clean relative URL from `output`'s parent directory to `spec`,
/// falling back to `spec`'s file name when stdout is targeted or paths cannot
/// be relativized.
fn relative_source_url(spec: &Path, output: Option<&Path>) -> String {
    let fallback = || {
        spec.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| spec.display().to_string())
    };
    let Some(out) = output else {
        return fallback();
    };
    let Ok(abs_spec) = spec.canonicalize() else {
        return fallback();
    };
    let out_dir = out.parent().unwrap_or(Path::new("."));
    let abs_dir = if out_dir.as_os_str().is_empty() {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    } else {
        out_dir
            .canonicalize()
            .unwrap_or_else(|_| out_dir.to_path_buf())
    };
    diff_paths(&abs_spec, &abs_dir)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(fallback)
}

/// Pure relative-path computation (`target` relative to `base`).
fn diff_paths(target: &Path, base: &Path) -> Option<PathBuf> {
    let t: Vec<_> = target.components().collect();
    let b: Vec<_> = base.components().collect();
    if t.first() != b.first() {
        return None;
    }
    let common = t.iter().zip(&b).take_while(|(a, b)| a == b).count();
    let mut out = PathBuf::new();
    for _ in common..b.len() {
        out.push("..");
    }
    for comp in &t[common..] {
        out.push(comp.as_os_str());
    }
    Some(out)
}
