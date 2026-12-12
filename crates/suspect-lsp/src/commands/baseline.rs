//! Isolated, revision-pinned source snapshots shared by CLI and editor comparisons.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use suspect_arazzo::ArazzoDoc;
use suspect_ir::contract::Contract;
use suspect_low::SpecFamily;
use suspect_ref::{ParsedRef, WorkspaceBuilder};
use suspect_source::Uri;

const MAX_DOCUMENTS: usize = 10_000;
const MAX_DOCUMENT_BYTES: usize = 64 << 20;
const MAX_SNAPSHOT_BYTES: usize = 256 << 20;

/// A baseline resolution failure. Only an absent entry is a new API; missing
/// documents *referenced* by an existing entry invalidate the comparison.
#[derive(Debug, thiserror::Error)]
pub enum BaselineError {
    /// Git could not be run.
    #[error("baseline resolution needs git: {0}")]
    GitUnavailable(String),
    /// The entry did not exist at the requested revision.
    #[error("{path} did not exist at `{git_ref}`")]
    MissingAtRef {
        /// The requested revision.
        git_ref: String,
        /// The entry's repository-relative path.
        path: String,
    },
    /// Git rejected a revision or could not read an object.
    #[error("git failed for baseline `{git_ref}`: {message}")]
    GitFailed {
        /// The requested revision.
        git_ref: String,
        /// Git's error message.
        message: String,
    },
    /// The requested closure cannot be staged safely.
    #[error("invalid baseline: {0}")]
    Invalid(String),
    /// The snapshot directory could not be created or written.
    #[error("baseline snapshot: {0}")]
    Io(#[from] std::io::Error),
    /// A source address is malformed.
    #[error("baseline source: {0}")]
    Uri(#[from] suspect_source::UriError),
    /// A snapshot document could not be opened.
    #[error("baseline workspace: {0}")]
    Workspace(#[from] suspect_ref::WorkspaceError),
    /// The baseline could not be compiled.
    #[error("baseline contract: {0}")]
    Contract(#[from] suspect_ir::contract::ContractError),
}

/// Owns the private directory containing the entry and its old dependencies.
/// Borrow it as a path while comparing; dropping it removes the entire snapshot.
#[derive(Debug)]
pub struct Snapshot {
    directory: tempfile::TempDir,
    entry: PathBuf,
    revision: Revision,
}

impl Snapshot {
    /// The staged repository root, for displaying repository-relative paths.
    #[must_use]
    pub fn root(&self) -> &Path {
        self.directory.path()
    }

    /// Read a related working-tree path (for example, the project manifest)
    /// from the same pinned tree without adding the file to the snapshot.
    /// Returns `None` only when the path was absent at that revision.
    ///
    /// # Errors
    /// Rejects paths outside the repository, non-regular Git entries, oversized
    /// files, and objects unavailable in the local repository.
    pub fn related(&self, working_path: &Path) -> Result<Option<Vec<u8>>, BaselineError> {
        let relative = self.revision.relative_path(working_path)?;
        match self.revision.read(&relative, MAX_DOCUMENT_BYTES) {
            Err(BaselineError::MissingAtRef { .. }) => Ok(None),
            result => result.map(Some),
        }
    }
}

impl std::ops::Deref for Snapshot {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.entry
    }
}

impl AsRef<Path> for Snapshot {
    fn as_ref(&self) -> &Path {
        &self.entry
    }
}

fn git(root: &Path, git_ref: &str, args: &[&str]) -> Result<Vec<u8>, BaselineError> {
    let output = Command::new("git")
        .current_dir(root)
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .arg("--literal-pathspecs")
        .args(args)
        .output()
        .map_err(|error| BaselineError::GitUnavailable(error.to_string()))?;
    if !output.status.success() {
        return Err(BaselineError::GitFailed {
            git_ref: git_ref.to_owned(),
            message: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }
    Ok(output.stdout)
}

fn text(bytes: &[u8]) -> Result<&str, BaselineError> {
    std::str::from_utf8(bytes)
        .map_err(|_| BaselineError::Invalid("non-UTF-8 Git path or metadata".into()))
}

#[derive(Debug)]
struct Revision {
    root: PathBuf,
    git_ref: String,
    tree: String,
}

impl Revision {
    /// Resolve aliases of the repository root, but never follow working-tree
    /// symlinks inside it to select historical paths.
    fn relative_path(&self, path: &Path) -> Result<PathBuf, BaselineError> {
        let absolute = Uri::from_path(path)?.as_path().ok_or_else(|| {
            BaselineError::Invalid(format!("expected a local file: {}", path.display()))
        })?;
        let ancestors: Vec<_> = absolute.ancestors().skip(1).collect();
        for parent in ancestors.into_iter().rev() {
            if parent == self.root || parent.canonicalize().is_ok_and(|root| root == self.root) {
                return Ok(absolute
                    .strip_prefix(parent)
                    .expect("ancestor of the file")
                    .to_owned());
            }
        }
        Err(BaselineError::Invalid(format!(
            "{} is outside the repository",
            path.display()
        )))
    }

    fn read(&self, path: &Path, remaining: usize) -> Result<Vec<u8>, BaselineError> {
        let mut parts = Vec::new();
        for component in path.components() {
            let Component::Normal(name) = component else {
                return Err(BaselineError::Invalid(format!(
                    "unsafe path: {}",
                    path.display()
                )));
            };
            parts.push(text(name.as_encoded_bytes())?);
        }
        let relative = parts.join("/");
        if relative.is_empty() {
            return Err(BaselineError::Invalid("expected a file path".into()));
        }
        let listing = git(
            &self.root,
            &self.git_ref,
            &["ls-tree", "-lz", &self.tree, "--", &relative],
        )?;
        if listing.is_empty() {
            return Err(BaselineError::MissingAtRef {
                git_ref: self.git_ref.to_owned(),
                path: relative,
            });
        }
        let Some((metadata, name)) = text(&listing)?.trim_end_matches('\0').split_once('\t') else {
            return Err(BaselineError::Invalid("invalid git ls-tree record".into()));
        };
        let fields: Vec<_> = metadata.split_ascii_whitespace().collect();
        let ["100644" | "100755", "blob", hash, size] = fields.as_slice() else {
            return Err(BaselineError::Invalid(format!(
                "{relative} is not a regular file"
            )));
        };
        let size = size
            .parse::<usize>()
            .map_err(|_| BaselineError::Invalid(format!("size unavailable for {relative}")))?;
        if name != relative || size > MAX_DOCUMENT_BYTES || size > remaining {
            return Err(BaselineError::Invalid(format!(
                "unexpected path or size limit exceeded for {relative}"
            )));
        }
        let bytes = git(&self.root, &self.git_ref, &["cat-file", "blob", hash])?;
        if bytes.len() != size {
            return Err(BaselineError::Invalid(format!(
                "unexpected blob size for {relative}"
            )));
        }
        Ok(bytes)
    }
}

/// Ask the actual contract compiler for missing dependencies in a closed
/// workspace. This honors schema bases and ignores literal `$ref` example data.
fn dependencies(
    entry: &Uri,
    staged: &BTreeSet<Uri>,
    absent: &BTreeMap<Uri, String>,
) -> Result<BTreeSet<Uri>, BaselineError> {
    let workspace = Arc::new(
        WorkspaceBuilder::new()
            .allowed_documents(staged.iter().cloned())
            .build()?,
    );
    let mut roots = vec![entry.clone()];
    let mut visited = BTreeSet::new();
    let mut needed = BTreeSet::new();
    let mut aliases = BTreeSet::new();
    while let Some(uri) = roots.pop() {
        if !visited.insert(uri.clone()) {
            continue;
        }
        if !staged.contains(&uri) {
            needed.insert(uri);
            continue;
        }
        let handle = workspace.open(uri.as_str())?;
        match handle.doc().sniff_family() {
            SpecFamily::Oas30 | SpecFamily::Oas31 | SpecFamily::Oas32 => {
                let contract = Contract::from_workspace(&workspace, &uri)?;
                if !absent.is_empty() {
                    for alias in contract.resources().flat_map(|resource| resource.aliases()) {
                        if let Ok(uri) = Uri::parse(alias)
                            && absent.contains_key(&uri)
                        {
                            aliases.insert(uri);
                        }
                    }
                }
                continue;
            }
            SpecFamily::Arazzo10 => {
                for source in ArazzoDoc::new(handle.doc()).source_descriptions() {
                    roots.push(uri.join(source.url)?);
                }
            }
            _ => {}
        }
        for edge in handle.edges().iter() {
            if let ParsedRef::External { uri, .. } | ParsedRef::ExternalAnchor { uri, .. } =
                &edge.parsed
            {
                roots.push(uri.clone());
            }
        }
    }
    needed.extend(
        workspace
            .failed_document_uris()
            .into_iter()
            .filter(|uri| !aliases.contains(uri)),
    );
    Ok(needed)
}

/// Stage only the entry and its transitive dependencies from one immutable
/// Git tree, retaining their repository-relative locations. No checkout,
/// filters, network fetches, or writes beside the current source are needed.
///
/// # Errors
/// Returns an error for unknown revisions, incomplete or escaping closures,
/// non-regular Git entries and snapshots exceeding the configured bounds.
pub fn materialize(git_ref: &str, path: &Path) -> Result<Snapshot, BaselineError> {
    let absolute = std::path::absolute(path)?;
    let Some(parent) = absolute.parent() else {
        return Err(BaselineError::Invalid("expected an entry file".into()));
    };
    let top = git(parent, git_ref, &["rev-parse", "--show-toplevel"])?;
    let root = Path::new(text(&top)?.trim_end_matches(['\n', '\r'])).canonicalize()?;
    let tree = git(
        &root,
        git_ref,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{git_ref}^{{tree}}"),
        ],
    )?;
    let revision = Revision {
        root,
        git_ref: git_ref.to_owned(),
        tree: text(&tree)?.trim().to_owned(),
    };
    let relative = revision.relative_path(&absolute)?;
    let mut remaining = MAX_SNAPSHOT_BYTES;
    let directory = tempfile::tempdir()?;
    let entry = directory.path().join(relative);
    let entry_uri = Uri::from_path(&entry)?;
    let mut staged = BTreeSet::new();
    let mut files = BTreeSet::new();
    let mut absent = BTreeMap::new();
    let mut pending = BTreeSet::from([entry_uri.clone()]);
    for _ in 0..=256 {
        if staged.len() + pending.len() + absent.len() > MAX_DOCUMENTS {
            return Err(BaselineError::Invalid("too many referenced files".into()));
        }
        for uri in pending {
            let target = uri.as_path().ok_or_else(|| {
                BaselineError::Invalid(format!("reference is not a local Git file: {uri}"))
            })?;
            let relative = target.strip_prefix(directory.path()).map_err(|_| {
                BaselineError::Invalid(format!("reference outside the baseline repository: {uri}"))
            })?;
            if !files.contains(&target) {
                let bytes = match revision.read(relative, remaining) {
                    Err(BaselineError::MissingAtRef { path, .. }) if uri != entry_uri => {
                        absent.insert(uri, path);
                        continue;
                    }
                    result => result?,
                };
                remaining -= bytes.len();
                fs::create_dir_all(target.parent().expect("a file beneath the snapshot"))?;
                fs::File::create_new(&target)?.write_all(&bytes)?;
                files.insert(target);
            }
            staged.insert(uri);
        }
        pending = dependencies(&entry_uri, &staged, &absent)?;
        if pending.is_empty() {
            return Ok(Snapshot {
                directory,
                entry,
                revision,
            });
        }
        if pending.iter().all(|uri| absent.contains_key(uri)) {
            let path = &absent[pending.first().expect("nonempty frontier")];
            return Err(BaselineError::Invalid(format!(
                "referenced file {path} did not exist at `{git_ref}`"
            )));
        }
        pending.retain(|uri| !absent.contains_key(uri));
    }
    Err(BaselineError::Invalid(
        "reference depth limit exceeded".into(),
    ))
}
