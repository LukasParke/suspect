//! CLI and editor comparisons use the same isolated Git snapshot.

use std::path::Path;

use suspect_config::{Layer, Raw};
pub use suspect_lsp::commands::baseline::{BaselineError, Snapshot, materialize};

/// Resolve the Git revision consistently for breaking checks, review and release.
///
/// # Errors
/// Returns an error for rejected settings or an absent baseline.
pub fn resolve_ref(
    input: &Path,
    value: Option<String>,
    flag: &'static str,
) -> anyhow::Result<String> {
    let flags = Layer::flags().set("diff.baseline", value.map(Raw::Str), flag);
    crate::settings::resolve_one(input, flags)?
        .settings
        .diff
        .baseline
        .ok_or_else(|| anyhow::anyhow!("provide {flag} REF or configure diff.baseline"))
}
