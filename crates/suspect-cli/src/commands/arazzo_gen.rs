//! `suspect gen arazzo` — synthesize an executable Arazzo 1.0.1 contract test
//! suite from an OpenAPI 3.x description.

use std::path::{Path, PathBuf};

use clap::Args;
use suspect_artifact::{Artifact, ArtifactBatch};
use suspect_ir::IrSpec;
use suspect_source::Uri;
use suspect_test::arazzo_gen::{ArazzoGenOpts, generate_arazzo, render_yaml};

use crate::DocFormat;

mod recording;
pub(crate) use recording::bind_recording;

/// Arguments for `suspect gen arazzo`.
#[derive(Debug, Args)]
pub struct ArazzoGenArgs {
    /// Entry OpenAPI 3.x document.
    #[arg(required = true)]
    pub spec: PathBuf,
    /// Turn recorded exchanges into ordered steps with parameterized inputs.
    #[arg(long, value_name = "FILE")]
    pub cassette: Option<PathBuf>,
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
        .unwrap_or_else(|| relative_source_url(&args.spec, &uri, args.output.as_deref()));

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

    let document = match &args.cassette {
        Some(path) => recording::generate(&ir, &opts, path)?,
        None => generate_arazzo(&ir, &opts),
    };
    let rendered = match format {
        DocFormat::Json => format!("{}\n", serde_json::to_string_pretty(&document)?),
        DocFormat::Yaml => render_yaml(&document),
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
            if let Some(cassette) = &args.cassette {
                write_recording(path, &rendered, [&args.spec, cassette])?;
            } else {
                crate::args::write_report(path, &rendered)?;
            }
            eprintln!("arazzo → {} ({} bytes)", path.display(), rendered.len());
        }
        None => print!("{rendered}"),
    }
    Ok(0)
}

fn write_recording(output: &Path, text: &str, sources: [&Path; 2]) -> anyhow::Result<()> {
    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let root = match parent.canonicalize() {
        Ok(path) => path,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => parent.to_owned(),
        Err(error) => return Err(error.into()),
    };
    let name = output
        .file_name()
        .ok_or_else(|| anyhow::anyhow!("--output must name a file"))?;
    let batch = ArtifactBatch::prepare(
        &root,
        [Artifact {
            path: Path::new(name),
            content: text.as_bytes(),
        }],
    )?;
    if output.try_exists()? {
        for source in sources {
            if same_file(output, source)? {
                anyhow::bail!("--output would overwrite an input: {}", source.display());
            }
        }
    }
    batch.commit()?;
    Ok(())
}

fn same_file(output: &Path, source: &Path) -> std::io::Result<bool> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let output = output.metadata()?;
        let source = source.metadata()?;
        Ok(output.dev() == source.dev() && output.ino() == source.ino())
    }
    #[cfg(not(unix))]
    {
        Ok(output.canonicalize()? == source.canonicalize()?)
    }
}

/// Computes a clean relative URL from `output`'s parent directory to `spec`.
///
/// When stdout is targeted (`output == None`), uses `spec`'s file name. When
/// `output` is given on a different root/drive so no relative path exists (for
/// example `D:\...` vs `C:\...` on Windows), falls back to `spec_uri` so the
/// emitted Arazzo suite remains directly runnable.
pub(super) fn relative_source_url(spec: &Path, spec_uri: &Uri, output: Option<&Path>) -> String {
    let Some(out) = output else {
        return spec
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| spec.display().to_string());
    };
    let out_dir = out.parent().unwrap_or(Path::new("."));
    let abs_spec = canonicalize_or_ancestor(spec);
    let abs_dir = canonicalize_or_ancestor(if out_dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        out_dir
    });
    resolve_source_url(diff_paths(&abs_spec, &abs_dir).as_deref(), spec_uri)
}

/// Converts a computed relative path to a POSIX-style URI reference, or falls
/// back to the spec's canonical `file://` URI when no relative path exists.
fn resolve_source_url(relative: Option<&Path>, spec_uri: &Uri) -> String {
    relative
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|| spec_uri.as_str().to_owned())
}

/// Canonicalizes `path`, or canonicalizes its longest existing ancestor and
/// appends the remaining lexical tail when `path` does not exist yet.
///
/// Using the same canonicalization strategy for both `spec` and `output`'s
/// directory keeps Windows verbatim prefixes (`\\?\D:\...`) and Unix symlinks
/// (`/var` -> `/private/var`) consistent so `diff_paths` finds common roots.
fn canonicalize_or_ancestor(path: &Path) -> PathBuf {
    let abs = if path.is_absolute() {
        normalize_path(path)
    } else {
        std::env::current_dir()
            .map(|cwd| normalize_path(&cwd.join(path)))
            .unwrap_or_else(|_| normalize_path(path))
    };
    if let Ok(canon) = abs.canonicalize() {
        return canon;
    }
    let mut tail = Vec::new();
    let mut cursor = abs.as_path();
    while let Some(parent) = cursor.parent() {
        if let Some(name) = cursor.file_name() {
            tail.push(name.to_os_string());
        }
        if let Ok(mut canon) = parent.canonicalize() {
            for part in tail.into_iter().rev() {
                canon.push(part);
            }
            return canon;
        }
        cursor = parent;
    }
    abs
}

/// Lexically resolves `.` and `..` without touching the filesystem.
fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::with_capacity(path.as_os_str().len());
    for component in path.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stdout_mode_uses_spec_filename() {
        let dir = tempfile::tempdir().expect("tempdir");
        let spec = dir.path().join("petstore.openapi.yaml");
        std::fs::write(&spec, "openapi: 3.1.0\n").expect("write");
        let uri = Uri::from_path(&spec).expect("uri");
        assert_eq!(
            relative_source_url(&spec, &uri, None),
            "petstore.openapi.yaml"
        );
    }

    #[test]
    fn nested_nonexistent_output_dir_keeps_relative_path() {
        let dir = tempfile::tempdir().expect("tempdir");
        let spec = dir.path().join("specs").join("petstore.openapi.yaml");
        std::fs::create_dir_all(spec.parent().expect("parent")).expect("mkdir");
        std::fs::write(&spec, "openapi: 3.1.0\n").expect("write");
        let uri = Uri::from_path(&spec).expect("uri");
        let output = dir
            .path()
            .join("new-dir")
            .join("suites")
            .join("generated.arazzo.yaml");
        assert_eq!(
            relative_source_url(&spec, &uri, Some(&output)),
            "../../specs/petstore.openapi.yaml"
        );
    }

    #[test]
    fn unrelativeable_paths_fall_back_to_spec_uri() {
        let dir = tempfile::tempdir().expect("tempdir");
        let spec = dir.path().join("petstore.openapi.yaml");
        std::fs::write(&spec, "openapi: 3.1.0\n").expect("write");
        let spec_uri = Uri::from_path(&spec).expect("uri");

        // `diff_paths` returns None when roots differ (e.g. Windows drives).
        assert!(diff_paths(Path::new("/a/spec.yaml"), Path::new("relative/dir")).is_none());

        let fallback = resolve_source_url(None, &spec_uri);
        assert_eq!(fallback, spec_uri.as_str());

        let other_dir = tempfile::tempdir().expect("other tempdir");
        let out_uri = Uri::from_path(&other_dir.path().join("generated.arazzo.yaml")).expect("uri");
        assert_eq!(out_uri.join(&fallback).expect("join"), spec_uri);
    }
}
