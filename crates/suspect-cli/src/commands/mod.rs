//! Command implementations, one module per subcommand.

use suspect_ref::Workspace;
pub mod acquire;
pub mod acquire_cmd;
pub mod admission;
pub mod application_cmd;
pub mod arazzo_diff;
pub mod arazzo_gen;
pub mod audit;
pub mod auth;
pub mod bench;
pub mod breaking;
pub mod bridge;
pub mod check;
pub mod ci;
pub mod codegen_cmd;
pub mod codegen_compare;
pub mod codegen_session;
pub mod config_cmd;
pub mod config_migrate;
pub mod contract;
pub mod docs_gen_cmd;
pub mod drift;
pub mod evidence;
pub mod fix;
pub mod fmt;
pub mod fuzz;
pub mod gaps;
pub mod gateway;
pub mod generate;
pub mod har;
pub mod http;
pub mod impact;
pub mod inputs;
pub mod lint;
pub mod load;
pub mod mutate;
pub mod onboarding;
pub mod overlay;
pub mod project;
pub mod proof;
pub mod publish;
pub mod registries;
pub mod release;
pub mod release_workflow;
pub mod replay;
pub mod reverse;
pub mod review;
pub mod rules;
pub mod sdk;
pub mod sdk_profiles;
pub mod stateful;
pub mod stats;
pub mod structured;
pub mod stubs;
pub mod terraform_cmd;
pub mod test;
pub mod traffic_file;
pub mod upgrade;
pub mod validate;
pub mod watch;
pub mod why;

/// Opens the requested entry and the OpenAPI sources explicitly declared
/// by an Arazzo entry. References resolve on demand; neighboring files are
/// not workspace inputs merely because they share a directory.
///
/// # Errors
/// Propagates entry and declared-source URI or loading failures.
pub fn workspace_for_entry(spec: &std::path::Path) -> anyhow::Result<std::sync::Arc<Workspace>> {
    use anyhow::Context;
    use suspect_ref::WorkspaceBuilder;
    use suspect_source::Uri;

    // Use the same lexical identity as callers and preserve the requested
    // retrieval base for relative references, including symlink spellings.
    let uri = Uri::from_path(spec)?;
    let ws = WorkspaceBuilder::new().build()?;
    let entry = ws.open(uri.as_str())?;
    if entry.doc().sniff_family() == suspect_low::SpecFamily::Arazzo10 {
        let doc = suspect_arazzo::ArazzoDoc::new(entry.doc());
        for source in doc.source_descriptions() {
            // Arazzo 1.1 also names asyncapi descriptions, which carry the
            // channel/message metadata message steps compile against.
            if !matches!(
                source.kind,
                suspect_arazzo::SourceType::OpenApi | suspect_arazzo::SourceType::AsyncApi
            ) {
                continue;
            }
            let target = uri.join(source.url)?;
            ws.open(target.as_str()).with_context(|| {
                format!("load source description '{}' ({})", source.name, source.url)
            })?;
        }
    }
    Ok(std::sync::Arc::new(ws))
}

/// Builds the journal sink for a `--journal <file>` flag: append-to-file
/// when given, stdout otherwise.
///
/// # Errors
/// Propagates open failures for the journal file.
pub fn sink(journal: Option<&std::path::Path>) -> anyhow::Result<Box<dyn suspect_journal::Sink>> {
    match journal {
        Some(path) => {
            if let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
            {
                std::fs::create_dir_all(parent)?;
            }
            Ok(Box::new(suspect_journal::FileSink::open(path)?))
        }
        None => Ok(Box::new(suspect_journal::StdoutSink)),
    }
}

/// A journal sink that keeps nothing.
struct DiscardSink;

impl suspect_journal::Sink for DiscardSink {
    fn write_line(&mut self, _line: &str) -> std::io::Result<()> {
        Ok(())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The journal sink of a test run: the `--journal <file>` when given;
/// otherwise stdout when the command's own output is a machine-readable
/// stream the record belongs in, and nowhere when it is text for a person.
///
/// # Errors
/// Propagates open failures for the journal file.
pub fn run_sink(
    journal: Option<&std::path::Path>,
    machine_stream: bool,
) -> anyhow::Result<Box<dyn suspect_journal::Sink>> {
    match journal {
        Some(_) => sink(journal),
        None if machine_stream => Ok(Box::new(suspect_journal::StdoutSink)),
        None => Ok(Box::new(DiscardSink)),
    }
}

/// The conformance level a settings value names; unknown spellings were
/// rejected when the settings were read, so the strict default covers only
/// a value this build does not know.
#[must_use]
pub fn conformance(level: &str) -> suspect_test::Conformance {
    suspect_test::Conformance::parse(level).unwrap_or_default()
}
