//! Compare canonical wire contracts and actual native SDK interfaces.
use crate::ReportFormat;
use anyhow::Result;
use clap::Args;
use serde_json::json;
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Arc,
};
use suspect_codegen::{
    compatibility,
    generation_session::{Input, SessionConfig},
};
use suspect_ir::contract::Contract;
use suspect_source::Uri;

/// Source/configuration pairs to compare, using the SDK session JSON format.
#[derive(Debug, Args)]
pub struct CompareArgs {
    /// Baseline SDK session configuration; its source is relative to this file.
    #[arg(value_name = "OLD")]
    pub old: PathBuf,
    /// Candidate SDK session configuration; its source is relative to this file.
    #[arg(value_name = "NEW")]
    pub new: PathBuf,
    /// Versioned report JSON or human-readable Markdown migration notes.
    #[arg(long, value_enum, default_value = "text")]
    pub format: ReportFormat,
}
fn load(input: &Input) -> Result<Arc<Contract>> {
    let (workspace, entry) = input.open()?;
    Ok(Arc::new(Contract::from_workspace(&workspace, &entry)?))
}

fn verify_revision(input: &Contract, path: &Path, side: &str) -> Result<()> {
    let entry = Uri::from_path(path)?;
    if input.entry() == &entry {
        return Ok(());
    }
    let expected = load(
        &Input::File {
            path: path.to_owned(),
        }
        .normalized()?,
    )?;
    let index = |contract: &Contract| -> Result<std::collections::BTreeMap<_, _>> {
        let entry_path = contract.entry().as_path().ok_or_else(|| {
            anyhow::anyhow!("{side} SDK session must reference the local revision")
        })?;
        let root = entry_path.parent().expect("absolute entry file");
        contract
            .documents()
            .map(|(uri, value)| {
                let document = uri
                    .as_path()
                    .ok_or_else(|| anyhow::anyhow!("{side}: expected a local document: {uri}"))?;
                let (levels, relative) = root
                    .ancestors()
                    .enumerate()
                    .find_map(|(levels, base)| {
                        document
                            .strip_prefix(base)
                            .ok()
                            .map(|tail| (levels, tail.to_owned()))
                    })
                    .ok_or_else(|| anyhow::anyhow!("{side}: unrelated document root: {uri}"))?;
                let key = if uri == contract.entry() {
                    None
                } else {
                    Some((levels, relative))
                };
                Ok((
                    key,
                    suspect_journal::sha256_hex(&serde_json::to_vec(value)?),
                ))
            })
            .collect()
    };
    anyhow::ensure!(
        index(input)? == index(&expected)?,
        "{side} SDK session does not match the reviewed contract and its references: {}",
        path.display()
    );
    Ok(())
}

pub(crate) fn compare_bound_sessions(
    before: &Path,
    after: &Path,
    old: &Path,
    new: &Path,
) -> Result<compatibility::CompatibilityReport> {
    compare_sessions(before, after, Some((old, new)))
}

fn compare_sessions(
    before: &Path,
    after: &Path,
    revisions: Option<(&Path, &Path)>,
) -> Result<compatibility::CompatibilityReport> {
    let (old_path, old) = super::codegen_session::read_config(before)?;
    let (new_path, new) = super::codegen_session::read_config(after)?;
    let old_contract = load(&old_path)?;
    let new_contract = load(&new_path)?;
    if let Some((previous, candidate)) = revisions {
        anyhow::ensure!(
            !old.targets.is_empty() || !new.targets.is_empty(),
            "no SDK targets in either session"
        );
        verify_revision(&old_contract, previous, "old")?;
        verify_revision(&new_contract, candidate, "new")?;
    }
    compare_configs(old_contract, new_contract, &old, &new)
}

pub(super) fn compare_configs(
    old_contract: Arc<Contract>,
    new_contract: Arc<Contract>,
    old: &SessionConfig,
    new: &SessionConfig,
) -> Result<compatibility::CompatibilityReport> {
    Ok(if old.operation_ids == new.operation_ids {
        compatibility::compare_with_options(
            old_contract,
            new_contract,
            &old.operation_ids,
            (&old.targets, &old.generation),
            (&new.targets, &new.generation),
        )?
    } else {
        let before = compatibility::snapshot_with_options(
            old_contract,
            &old.operation_ids,
            &old.targets,
            &old.generation,
        )?;
        let after = compatibility::snapshot_with_options(
            new_contract,
            &new.operation_ids,
            &new.targets,
            &new.generation,
        )?;
        compatibility::compare_snapshots(&before, &after)
    })
}

/// Emit a report; 0 means proved compatible within its recorded scope, 1 means
/// breaking/potentially breaking/unknown, and 2 means input/configuration failure.
///
/// # Errors
/// Propagates output failures. Input/comparison failures are structured results.
pub fn compare(args: CompareArgs) -> Result<i32> {
    let result = compare_sessions(&args.old, &args.new, None);
    let stdout = io::stdout();
    let mut stdout = stdout.lock();
    let exit = match result {
        Ok(report) => {
            let compatible = report.is_proven_compatible();
            if matches!(args.format, ReportFormat::Json) {
                serde_json::to_writer(&mut stdout, &report)?;
                writeln!(stdout)?;
            } else {
                stdout.write_all(report.migration_notes().as_bytes())?;
            }
            i32::from(!compatible)
        }
        Err(error) => {
            if matches!(args.format, ReportFormat::Json) {
                serde_json::to_writer(
                    &mut stdout,
                    &json!({"format":"suspect-sdk-compatibility-v1","success":false,"status":"comparison-error","diagnostics":[{"code":"sdk-compatibility","message":format!("{error:#}")}]}),
                )?;
                writeln!(stdout)?;
            } else {
                writeln!(stdout, "SDK comparison failed: {error:#}")?;
            }
            2
        }
    };
    stdout.flush()?;
    Ok(exit)
}
