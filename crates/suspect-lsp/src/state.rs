//! Shared server state: open documents and the lazily built ref workspace.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use suspect_low::{LowDoc, SpecFamily};
use suspect_ref::{ParsedRef, Workspace, WorkspaceBuilder};
use suspect_source::{LineIndex, Source, Uri};
use tower_lsp::lsp_types::{
    CodeLens, ColorInformation, Diagnostic, DocumentLink, DocumentSymbol, FoldingRange,
    WorkspaceDocumentDiagnosticReport,
};
use tower_lsp::lsp_types::{Position, Range, SemanticToken};

/// Whole-document responses cached per document, invalidated together by
/// the content epoch.
///
/// Each field is computed on first request and reused while the content is
/// unchanged. `Option` rather than pre-computed because a session that never
/// asks for colours should not pay for them.
#[derive(Debug, Default, Clone)]
pub struct DocCache {
    /// `textDocument/documentLink`
    pub links: Option<Arc<Vec<DocumentLink>>>,
    /// `textDocument/documentColor`
    pub colors: Option<Arc<Vec<ColorInformation>>>,
    /// `textDocument/codeLens`
    pub lenses: Option<Arc<Vec<CodeLens>>>,
    /// `textDocument/foldingRange`
    pub folds: Option<Arc<Vec<FoldingRange>>>,
    /// `textDocument/documentSymbol`
    pub symbols: Option<Arc<Vec<DocumentSymbol>>>,
}

/// What a document is, as far as the server's features are concerned.
///
/// The spec families come from [`LowDoc::sniff_family`], `Config` from the
/// file name. `Fragment` is a document with no family of its own that
/// belongs to a loaded spec (see [`FragmentIndex`]); navigation and hover
/// keep working there. `None` is everything else (`docker-compose.yml`,
/// `package.json`): the server leaves it alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocKind {
    /// OpenAPI 3.x.
    OpenApi,
    /// Swagger 2.0.
    Swagger,
    /// Arazzo 1.x.
    Arazzo,
    /// Overlay 1.x.
    Overlay,
    /// A `suspect test load` profile.
    Load,
    /// `.suspect.yaml` or `suspect.project.json`.
    Config,
    /// Part of a spec without a family of its own.
    Fragment,
    /// Not a document the server has features for.
    None,
}

impl DocKind {
    /// The kind a document has on its own: by file name, then by family.
    /// Never `Fragment`, which needs the workspace
    /// ([`FragmentIndex::kind_of`]).
    #[must_use]
    pub fn of(uri: &Uri, low: &LowDoc) -> DocKind {
        let config = uri
            .as_path()
            .and_then(|p| p.file_name()?.to_str().map(crate::config_schema::kind_of))
            .flatten();
        if config.is_some() {
            return DocKind::Config;
        }
        Self::of_family(low.sniff_family())
    }

    /// The kind for a spec family; `Unknown` is `None`.
    #[must_use]
    pub fn of_family(family: SpecFamily) -> DocKind {
        match family {
            SpecFamily::Oas30 | SpecFamily::Oas31 | SpecFamily::Oas32 => DocKind::OpenApi,
            SpecFamily::Oas2 => DocKind::Swagger,
            SpecFamily::Arazzo10 => DocKind::Arazzo,
            SpecFamily::Overlay10 => DocKind::Overlay,
            SpecFamily::Load10 => DocKind::Load,
            SpecFamily::Unknown => DocKind::None,
        }
    }

    /// The name `suspect/documentKind` reports.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            DocKind::OpenApi => "openapi",
            DocKind::Swagger => "swagger",
            DocKind::Arazzo => "arazzo",
            DocKind::Overlay => "overlay",
            DocKind::Load => "load",
            DocKind::Config => "config",
            DocKind::Fragment => "fragment",
            DocKind::None => "none",
        }
    }

    /// Whether the server's document features answer for this kind.
    #[must_use]
    pub fn is_served(self) -> bool {
        self != DocKind::None
    }
}

/// The `major.minor` release of a spec family (`"3.1"`, `"1.0"`).
#[must_use]
pub fn family_version(family: SpecFamily) -> Option<&'static str> {
    match family {
        SpecFamily::Oas2 => Some("2.0"),
        SpecFamily::Oas30 => Some("3.0"),
        SpecFamily::Oas31 => Some("3.1"),
        SpecFamily::Oas32 => Some("3.2"),
        SpecFamily::Arazzo10 | SpecFamily::Overlay10 | SpecFamily::Load10 => Some("1.0"),
        SpecFamily::Unknown => None,
    }
}

/// Which family-less documents of a workspace are fragments, computed once
/// per workspace state rather than per request.
///
/// A document is a fragment when a loaded document `$ref`s it, or when it
/// sits in the directory of a loaded spec or below it, so a new
/// `schemas/Foo.yaml` that nothing references yet still counts. A spec at
/// the workspace root does not claim the whole tree that way: there the
/// root's `package.json` and `.github/` would all become fragments, so only
/// `$ref` targets count.
#[derive(Debug, Default)]
pub struct FragmentIndex {
    targets: std::collections::HashSet<Uri>,
    spec_dirs: Vec<PathBuf>,
}

impl FragmentIndex {
    /// Scans every loaded document's `$ref` edges and family.
    #[must_use]
    pub fn build(ws: &Workspace, root: Option<&std::path::Path>) -> FragmentIndex {
        let mut index = FragmentIndex::default();
        for uri in ws.uris() {
            let Some(handle) = ws.get(&uri) else {
                continue;
            };
            for edge in handle.edges().iter() {
                if let ParsedRef::External { uri, .. } | ParsedRef::ExternalAnchor { uri, .. } =
                    &edge.parsed
                {
                    index.targets.insert(uri.clone());
                }
            }
            if handle.doc().sniff_family() != SpecFamily::Unknown
                && let Some(dir) = uri.as_path().and_then(|p| p.parent().map(PathBuf::from))
                && root.is_none_or(|root| dir != root)
                && !index.spec_dirs.contains(&dir)
            {
                index.spec_dirs.push(dir);
            }
        }
        index
    }

    /// `own` (from [`DocKind::of`]) refined: a family-less document that
    /// belongs to a loaded spec is a `Fragment`.
    #[must_use]
    pub fn kind_of(&self, uri: &Uri, own: DocKind) -> DocKind {
        if own != DocKind::None {
            return own;
        }
        let referenced = self.targets.contains(uri);
        let beside_spec = || {
            uri.as_path()
                .is_some_and(|p| self.spec_dirs.iter().any(|dir| p.starts_with(dir)))
        };
        if referenced || beside_spec() {
            DocKind::Fragment
        } else {
            DocKind::None
        }
    }
}

/// One editor-open document: the live buffer text plus the `LowDoc` parsed
/// from it. The line index lives inside the parsed document
/// (`SourceDoc::line_index`), so no separate copy is kept.
pub struct OpenDoc {
    /// Raw buffer text as last reported by the editor.
    pub text: String,
    /// [`LowDoc`] parsed from [`OpenDoc::text`]; carries the line index.
    pub low: LowDoc,
    /// The document's own kind, computed once per parse. `None` may still
    /// be a fragment ([`FragmentIndex::kind_of`]).
    pub kind: DocKind,
}

/// A snapshot of the per-document workspace-report cache plus the keying
/// data a pull needs, safe to carry into a blocking task: which workspace
/// the reports are computed against (its identity) and each open
/// document's own content version.
pub struct WsDiagCacheView {
    cache: std::sync::Arc<std::sync::Mutex<HashMap<Uri, WsDocDiagEntry>>>,
    identity: usize,
    doc_versions: HashMap<Uri, u64>,
}

impl WsDiagCacheView {
    /// Snapshots the cache and its keys for one pull.
    #[must_use]
    pub fn new(
        cache: std::sync::Arc<std::sync::Mutex<HashMap<Uri, WsDocDiagEntry>>>,
        identity: usize,
        doc_versions: HashMap<Uri, u64>,
    ) -> Self {
        Self {
            cache,
            identity,
            doc_versions,
        }
    }

    fn key(&self, uri: &Uri) -> (usize, u64) {
        (
            self.identity,
            self.doc_versions.get(uri).copied().unwrap_or(0),
        )
    }

    /// The cached report for `uri`, when neither the workspace nor the
    /// document's content moved since it was computed.
    #[must_use]
    pub fn get(&self, uri: &Uri) -> Option<Vec<Diagnostic>> {
        let (identity, version) = self.key(uri);
        let cache = self.cache.lock().ok()?;
        let entry = cache.get(uri)?;
        (entry.identity == identity && entry.version == version).then(|| entry.diagnostics.clone())
    }

    /// Stores the report computed for `uri` under its current keys.
    pub fn store(&self, uri: Uri, diagnostics: Vec<Diagnostic>) {
        let (identity, version) = self.key(&uri);
        let result_id = crate::pull::diagnostics_result_id(&diagnostics);
        if let Ok(mut cache) = self.cache.lock() {
            cache.insert(
                uri,
                WsDocDiagEntry {
                    identity,
                    version,
                    result_id,
                    diagnostics,
                },
            );
        }
    }
}

/// One cached per-document workspace report.
#[derive(Clone)]
pub struct WsDocDiagEntry {
    /// The workspace the report was computed against (its pointer).
    pub identity: usize,
    /// The document's own content version when computed.
    pub version: u64,
    /// The stable result id for the report.
    pub result_id: String,
    /// The findings themselves.
    pub diagnostics: Vec<Diagnostic>,
}

impl OpenDoc {
    /// Parses the buffer text into a [`LowDoc`] (which carries the line
    /// index) and keeps the raw text alongside it.
    pub fn parse(uri: Uri, text: String) -> OpenDoc {
        let low = LowDoc::parse(uri.clone(), Source::from_vec(text.clone().into_bytes()));
        let kind = DocKind::of(&uri, &low);
        OpenDoc { text, low, kind }
    }

    /// Reparses after ranged edits, reusing unchanged subtrees. The
    /// incremental path is an optimization, never a different tree: a
    /// reparse equals a from-scratch parse of `text` (pinned by
    /// `suspect-low`'s equivalence tests), and keeps didChange off the
    /// whole-file reparse path that dominated editing latency on large
    /// specifications.
    pub fn reparse(previous: &OpenDoc, text: String, edits: &[suspect_syntax::Edit]) -> OpenDoc {
        let low = previous
            .low
            .reparse(Source::from_vec(text.clone().into_bytes()), edits);
        let kind = DocKind::of(low.uri(), &low);
        OpenDoc { text, low, kind }
    }
}

/// The content epoch and the policy epoch a diagnostics cache entry was
/// computed under; see [`State::cache_epoch`].
pub type CacheEpoch = (u64, u64);

/// Everything the backend knows, guarded by one async `RwLock`.
#[derive(Default)]
pub struct State {
    /// Workspace root directory (from `initialize`), if any.
    pub root: Option<PathBuf>,
    /// Lazily built `$ref` workspace; dropped on
    /// `workspace/didChangeWatchedFiles` so the next query reloads from disk.
    pub workspace: Option<Arc<Workspace>>,
    /// Per-open-document cache keyed by canonical URI.
    pub docs: HashMap<Uri, Arc<OpenDoc>>,
    /// Per-document edit counters: a debounce task publishes only when its
    /// captured generation still matches the document's current one.
    pub generations: HashMap<Uri, u64>,
    /// Bumped whenever a document opens, changes, or closes. The index
    /// cache is keyed on it.
    content_epoch: u64,
    /// Per-document semantic-token caches for `semanticTokens/full/delta`:
    /// the content epoch they were computed for, the result id handed to the
    /// client, and the encoded tokens. The epoch matters because the delta
    /// path used to recompute every token on each request — 272ms on a
    /// 63k-line specification — with no way to tell whether the cache was
    /// still current.
    pub token_cache: HashMap<Uri, (u64, String, Vec<SemanticToken>)>,
    /// Whole-document responses that are pure functions of the content:
    /// links, colours, lenses, folds. Each costs 30-270ms to rebuild from an
    /// unchanged document, and an editor re-requests them whenever a tab
    /// regains focus or a request repeats.
    pub doc_cache: HashMap<Uri, (u64, DocCache)>,
    /// Per-document diagnostics cache: the content epoch it was computed
    /// for, the result id, and the findings.
    ///
    /// Diagnostics are both pushed and pulled, so an editor that opens a file
    /// asks for the same lint pass twice — once the server pushes it 150ms
    /// after the open, and once because the editor pulls. On a 63k-line
    /// specification that pass costs seconds, and the second one is what a
    /// hover queued behind. Keyed on the content epoch, so any edit
    /// invalidates it.
    pub diag_cache: HashMap<Uri, (CacheEpoch, String, Vec<Diagnostic>)>,
    /// Whole-workspace diagnostics cache: the content epoch and the policy
    /// epoch they were computed for, the result id, and the reports.
    ///
    /// `workspace/diagnostic` re-lints every document in the project on
    /// every request, which on a 63k-line specification is about four
    /// seconds — and an editor asks for it as part of the same burst that
    /// asks for hover, symbols and links. Measured on that burst: seven
    /// cheap requests finish in 290ms; adding this one takes it to 4.4s.
    pub ws_diag_cache: Option<(
        CacheEpoch,
        u64,
        String,
        Vec<WorkspaceDocumentDiagnosticReport>,
    )>,
    /// Per-document content versions: a document's own epoch bumps only
    /// when THAT document changes, so caches keyed on it survive edits to
    /// every other file. Absent means "never opened" (disk state).
    pub doc_epoch: HashMap<Uri, u64>,
    /// Whole-workspace diagnostic reports, cached PER DOCUMENT: an edit to
    /// one file re-lints that file, not the whole project. Keys carry the
    /// workspace identity (pointer) so a workspace rebuild invalidates the
    /// disk-only documents whose own epoch never moves.
    pub ws_doc_diag: std::sync::Arc<std::sync::Mutex<HashMap<Uri, WsDocDiagEntry>>>,
    /// Identity of the currently cached workspace; changes when the
    /// workspace is dropped and rebuilt (saves, watched-file events).
    pub ws_identity: usize,
    /// Raw initialization options captured in `initialize` for later merge.
    pub pending_init_options: Option<serde_json::Value>,
    /// The client's last `suspect` settings section (from
    /// `workspace/configuration`, or a `didChangeConfiguration` payload when
    /// the client cannot be asked). Kept so a configuration file changing
    /// on disk can be re-merged under it without another round trip.
    pub client_settings: Option<serde_json::Value>,
    /// The effective configuration per document: `.suspect.yaml`
    /// discovered from each document's
    /// directory, the environment, then initialization options and the
    /// client section on top — the layers `suspect lint` reads, plus the
    /// editor's. Replaced whenever client settings or a config file change.
    pub resolved: std::sync::Arc<crate::config_files::ResolvedCache>,
    /// Client capabilities from `initialize`, consulted when a feature can
    /// degrade (e.g. deferring work to `codeAction/resolve` needs
    /// `codeAction.resolveSupport`).
    pub client_caps: Option<tower_lsp::lsp_types::ClientCapabilities>,
    /// Bumped whenever the effective policy (config, severity floor)
    /// changes. Diagnostics caches key on it alongside the content epoch,
    /// so a report computed under the old policy — even one that finishes
    /// after the change cleared the caches — is never served again.
    pub policy_epoch: u64,
    /// The workspace reference index, cached per document generation.
    ///
    /// Rebuilding it walks every document and every `$ref`; doing that per
    /// hover made a large specification take the better part of a second
    /// per cursor move. The generation is bumped whenever any open
    /// document changes, which is exactly when the index goes stale.
    pub index_cache: Option<(u64, std::sync::Arc<crate::meaning::Index>)>,
    pub(crate) impact_cache: Option<(u64, Arc<crate::impact::Evidence>)>,
    /// The fragment index, keyed on the workspace it was built from (its
    /// pointer) and that workspace's document count, which grows as
    /// documents load.
    pub fragment_cache: Option<((usize, usize), Arc<FragmentIndex>)>,
    /// The TypeScript rule runtime (`rules.enabled`), started on first
    /// use. Its own lock, held across a TS run, never the state lock.
    pub rule_host: Arc<tokio::sync::Mutex<crate::rule_host::RuleSlot>>,
}

impl State {
    /// Whether the client asked for pull diagnostics
    /// (`textDocument.diagnostic` in its capabilities). Such a client gets
    /// diagnostics only by pulling; pushing as well duplicates them.
    pub fn client_pulls_diagnostics(&self) -> bool {
        self.client_caps
            .as_ref()
            .and_then(|caps| caps.text_document.as_ref())
            .is_some_and(|text| text.diagnostic.is_some())
    }

    /// The workspace root, when the client declared one.
    #[must_use]
    pub fn workspace_root(&self) -> Option<std::path::PathBuf> {
        self.workspace.as_ref().and_then(super::workspace_root)
    }

    /// The reference index for the current generation, building it once
    /// and reusing it until a document changes.
    /// The index for `generation`, if one is already built.
    ///
    /// Separate from building so the caller can do it *without* the lock:
    /// `Index::build` walks the whole workspace, and doing that under the
    /// write lock blocks every other request behind it. On a 63k-line
    /// specification that turned an eleven-request burst into one long
    /// queue, with each request waiting seconds for the build ahead of it.
    #[must_use]
    pub fn cached_index(&self, generation: u64) -> Option<std::sync::Arc<crate::meaning::Index>> {
        match &self.index_cache {
            Some((cached, index)) if *cached == generation => Some(index.clone()),
            _ => None,
        }
    }

    /// The fragment index for `ws`, if one is already built for its
    /// current contents. Built outside the lock, like the reference index.
    #[must_use]
    pub fn cached_fragments(&self, ws: &Arc<Workspace>) -> Option<Arc<FragmentIndex>> {
        match &self.fragment_cache {
            Some((key, index)) if *key == fragment_key(ws) => Some(index.clone()),
            _ => None,
        }
    }

    /// Records a fragment index built for `ws`.
    pub fn store_fragments(&mut self, ws: &Arc<Workspace>, index: Arc<FragmentIndex>) {
        self.fragment_cache = Some((fragment_key(ws), index));
    }

    /// Records an index built outside the lock.
    pub fn store_index(&mut self, generation: u64, index: std::sync::Arc<crate::meaning::Index>) {
        self.index_cache = Some((generation, index));
    }

    /// A counter that changes whenever any open document does.
    pub fn generation(&self) -> u64 {
        self.content_epoch
    }

    /// The key diagnostics caches are valid for: the content epoch and the
    /// policy epoch. Capture it when a computation starts, not when its
    /// result is stored.
    pub fn cache_epoch(&self) -> CacheEpoch {
        (self.content_epoch, self.policy_epoch)
    }

    /// Forgets the disk-backed workspace, and with it the index built
    /// from it: both describe the tree as it was, not as it is.
    pub fn drop_workspace(&mut self) {
        self.ws_identity = self.ws_identity.wrapping_add(1);
        self.workspace = None;
        self.index_cache = None;
        self.impact_cache = None;
        self.fragment_cache = None;
        self.ws_diag_cache = None;
        self.content_epoch = self.content_epoch.wrapping_add(1);
    }

    /// Drops a closed document's cache and generation entry.
    pub fn close_doc(&mut self, uri: &Uri) {
        self.docs.remove(uri);
        self.generations.remove(uri);
        self.content_epoch = self.content_epoch.wrapping_add(1);
    }

    /// Inserts or replaces a document and reparses it.
    pub fn open_doc(&mut self, uri: Uri, text: String) {
        self.docs
            .insert(uri.clone(), Arc::new(OpenDoc::parse(uri.clone(), text)));
        self.content_epoch = self.content_epoch.wrapping_add(1);
        *self.doc_epoch.entry(uri).or_insert(0) += 1;
    }

    /// Replaces an already-open document with a reparsed one, bumping the
    /// content epoch the caches key on. Reparse vs. parse is invisible
    /// here: only the cost differs, never the tree.
    pub fn replace_doc(&mut self, uri: Uri, doc: Arc<OpenDoc>) {
        self.docs.insert(uri.clone(), doc);
        self.content_epoch = self.content_epoch.wrapping_add(1);
        *self.doc_epoch.entry(uri).or_insert(0) += 1;
    }

    /// Returns the cached workspace, building it against the workspace root
    /// on first use.
    pub fn ensure_workspace(&mut self) -> Option<Arc<Workspace>> {
        if let Some(ws) = &self.workspace {
            return Some(Arc::clone(ws));
        }
        let root = self.root.clone()?;
        match WorkspaceBuilder::new().root(root).build() {
            Ok(ws) => {
                let arc = Arc::new(ws);
                self.workspace = Some(Arc::clone(&arc));
                Some(arc)
            }
            Err(_) => None,
        }
    }
}

fn fragment_key(ws: &Arc<Workspace>) -> (usize, usize) {
    (Arc::as_ptr(ws) as usize, ws.len())
}

/// Byte offset for an LSP position (UTF-16 line/column). Columns that land
/// mid-character round down to the containing character's start; positions
/// past the end of a line clamp to the line end.
#[must_use]
pub fn offset_of_utf16(bytes: &[u8], li: &LineIndex, line: u32, col_utf16: u32) -> Option<usize> {
    let r = li.line_range(bytes, line)?;
    let text = std::str::from_utf8(&bytes[r.start..r.end]).ok()?;
    let mut seen = 0u32;
    for (i, ch) in text.char_indices() {
        let width = u32::try_from(ch.len_utf16()).ok()?;
        if seen + width > col_utf16 {
            // `col_utf16` is at or inside this character: round to its start.
            return Some(r.start + i);
        }
        seen += width;
    }
    Some(r.start + text.len())
}

/// Converts a byte range into an LSP range with UTF-16 positions.
#[must_use]
pub fn lsp_range(bytes: &[u8], li: &LineIndex, range: std::ops::Range<usize>) -> Range {
    let (sl, sc) = li.line_col_utf16(bytes, range.start);
    let (el, ec) = li.line_col_utf16(bytes, range.end);
    Range {
        start: Position::new(sl, sc),
        end: Position::new(el, ec),
    }
}

/// Applies LSP content changes sequentially, returning the new buffer.
///
/// Range-less changes replace the whole text (full-sync fallback);
/// ranged edits splice against the *current* intermediate state per the
/// spec — a fresh [`LineIndex`] maps each UTF-16 range to byte offsets
/// because prior edits in the same notification shift the lines. Returns
/// `None` when a range falls outside the document (protocol violation;
/// callers keep the previous buffer rather than corrupting it).
#[must_use]
pub fn apply_content_changes(
    current: &str,
    changes: &[tower_lsp::lsp_types::TextDocumentContentChangeEvent],
) -> Option<String> {
    let mut text = current.to_owned();
    for change in changes {
        match change.range {
            None => text = change.text.clone(),
            Some(range) => {
                let bytes = text.as_bytes();
                let li = LineIndex::new(bytes);
                let start = offset_of_utf16(bytes, &li, range.start.line, range.start.character)?;
                let end = offset_of_utf16(bytes, &li, range.end.line, range.end.character)?;
                if end < start || end > text.len() {
                    return None;
                }
                text.replace_range(start..end, &change.text);
            }
        }
    }
    Some(text)
}

/// Applies one didChange batch to the live document, returning the new
/// text plus the byte-level [`suspect_syntax::Edit`]s that drive an
/// incremental reparse. Edits are built per change, in order, against the
/// buffer as it stands after the preceding change — the same sequential
/// contract `apply_content_changes` implements and editors follow.
///
/// Returns `None` on malformed ranges, exactly like the text-only path;
/// a range-less change (a full replacement) carries one whole-buffer edit.
pub fn apply_with_edits(
    current: &OpenDoc,
    changes: &[tower_lsp::lsp_types::TextDocumentContentChangeEvent],
) -> Option<(String, Vec<suspect_syntax::Edit>)> {
    let mut text = current.text.clone();
    let mut edits: Vec<suspect_syntax::Edit> = Vec::new();
    for change in changes {
        let (start, end): (usize, usize) = match change.range {
            None => (0, text.len()),
            Some(range) => {
                let bytes = text.as_bytes();
                let li = LineIndex::new(bytes);
                let start = offset_of_utf16(bytes, &li, range.start.line, range.start.character)?;
                let end = offset_of_utf16(bytes, &li, range.end.line, range.end.character)?;
                if end < start || end > text.len() {
                    return None;
                }
                (start, end)
            }
        };
        // Exact points: the new end point is computed from the replacement
        // itself, so line-count-changing replacements stay correct.
        let li = LineIndex::new(text.as_bytes());
        let edit = suspect_syntax::Edit::from_buffer(
            text.as_bytes(),
            &li,
            start,
            end,
            change.text.len(),
            change.text.as_bytes(),
        );
        edits.push(edit);
        text.replace_range(start..end, &change.text);
    }
    Some((text, edits))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(name: &str, text: &str) -> DocKind {
        let uri = Uri::parse(&format!("file:///w/{name}")).unwrap();
        OpenDoc::parse(uri, text.to_owned()).kind
    }

    #[test]
    fn doc_kind_by_family_and_file_name() {
        let table = [
            ("a.yaml", "openapi: 3.0.3\n", DocKind::OpenApi),
            ("a.yaml", "openapi: 3.1.0\n", DocKind::OpenApi),
            ("a.json", "{\"openapi\": \"3.2.0\"}", DocKind::OpenApi),
            ("a.yaml", "swagger: '2.0'\n", DocKind::Swagger),
            ("a.yaml", "arazzo: 1.0.1\n", DocKind::Arazzo),
            ("a.yaml", "overlay: 1.0.0\n", DocKind::Overlay),
            (
                "a.yaml",
                "suspectLoad: '1'\narazzo: x.yaml\n",
                DocKind::Load,
            ),
            (
                ".suspect.yaml",
                "lint:\n  min_severity: error\n",
                DocKind::Config,
            ),
            ("suspect.project.json", "{}", DocKind::Config),
            (
                "docker-compose.yml",
                "services:\n  web:\n    image: nginx\n",
                DocKind::None,
            ),
            ("package.json", "{\"name\": \"x\"}", DocKind::None),
            ("a.yaml", "", DocKind::None),
            ("a.yaml", "openapi: 4.0.0\n", DocKind::None),
        ];
        for (name, text, want) in table {
            assert_eq!(kind(name, text), want, "{name}: {text:?}");
        }
        assert_eq!(
            [DocKind::OpenApi, DocKind::Fragment, DocKind::None].map(DocKind::as_str),
            ["openapi", "fragment", "none"]
        );
        assert!(DocKind::Fragment.is_served() && !DocKind::None.is_served());
        assert_eq!(family_version(SpecFamily::Oas31), Some("3.1"));
        assert_eq!(family_version(SpecFamily::Unknown), None);
    }

    #[test]
    fn a_reparse_recomputes_the_kind() {
        let uri = Uri::parse("file:///w/a.yaml").unwrap();
        let before = OpenDoc::parse(uri, "info: {}\n".to_owned());
        assert_eq!(before.kind, DocKind::None);
        let change = tower_lsp::lsp_types::TextDocumentContentChangeEvent {
            range: Some(Range::new(Position::new(0, 0), Position::new(0, 0))),
            range_length: None,
            text: "openapi: 3.1.0\n".to_owned(),
        };
        let (text, edits) = apply_with_edits(&before, &[change]).unwrap();
        assert_eq!(
            OpenDoc::reparse(&before, text, &edits).kind,
            DocKind::OpenApi
        );
    }

    #[test]
    fn fragments_are_ref_targets_or_live_below_a_spec() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let api = root.join("api");
        std::fs::create_dir_all(api.join("schemas")).unwrap();
        std::fs::create_dir_all(root.join("shared")).unwrap();
        std::fs::write(
            api.join("openapi.yaml"),
            "openapi: 3.1.0\ninfo: {title: t, version: '1'}\npaths: {}\ncomponents:\n  schemas:\n    Pet: {$ref: '../shared/Pet.yaml'}\n",
        )
        .unwrap();
        std::fs::write(root.join("shared/Pet.yaml"), "type: object\n").unwrap();
        std::fs::write(api.join("schemas/Draft.yaml"), "type: string\n").unwrap();
        std::fs::write(root.join("flows.arazzo.yaml"), "arazzo: 1.0.1\n").unwrap();
        std::fs::write(root.join("docker-compose.yml"), "services: {}\n").unwrap();

        let ws = WorkspaceBuilder::new().root(&root).build().unwrap();
        ws.load_all(&api.join("openapi.yaml").to_string_lossy())
            .unwrap();
        ws.load_all(&root.join("flows.arazzo.yaml").to_string_lossy())
            .unwrap();
        let index = FragmentIndex::build(&ws, Some(&root));
        let uri = |p: &std::path::Path| Uri::from_path(p).unwrap();

        // Referenced from the spec, outside its directory.
        assert_eq!(
            index.kind_of(&uri(&root.join("shared/Pet.yaml")), DocKind::None),
            DocKind::Fragment
        );
        // Unreferenced, below the spec's directory.
        assert_eq!(
            index.kind_of(&uri(&api.join("schemas/Draft.yaml")), DocKind::None),
            DocKind::Fragment
        );
        // Beside a spec at the workspace root: not claimed.
        assert_eq!(
            index.kind_of(&uri(&root.join("docker-compose.yml")), DocKind::None),
            DocKind::None
        );
        // A document's own kind is kept.
        assert_eq!(
            index.kind_of(&uri(&api.join("openapi.yaml")), DocKind::OpenApi),
            DocKind::OpenApi
        );
    }

    #[test]
    fn utf16_offset_roundtrip() {
        // "aé😀\nxyz" — 😀 is 4 UTF-8 bytes, 2 UTF-16 units.
        let bytes = "aé😀\nxyz".as_bytes();
        let li = LineIndex::new(bytes);
        assert_eq!(offset_of_utf16(bytes, &li, 0, 0), Some(0));
        assert_eq!(offset_of_utf16(bytes, &li, 0, 1), Some(1));
        // Column 2 is the start of the 4-byte emoji; column 3 rounds down
        // to the same character start.
        assert_eq!(offset_of_utf16(bytes, &li, 0, 2), Some(3));
        assert_eq!(offset_of_utf16(bytes, &li, 0, 3), Some(3));
        assert_eq!(offset_of_utf16(bytes, &li, 0, 5), Some(7)); // end of line
        assert_eq!(offset_of_utf16(bytes, &li, 1, 1), Some(9));
        assert_eq!(offset_of_utf16(bytes, &li, 9, 0), None);
    }

    #[test]
    fn lsp_range_uses_utf16_columns() {
        let bytes = "aé😀: x\n".as_bytes();
        let li = LineIndex::new(bytes);
        let r = lsp_range(bytes, &li, 0..bytes.len() - 1);
        assert_eq!(r.start, Position::new(0, 0));
        assert_eq!(r.end, Position::new(0, 7)); // 1 + 1 + 2 + 3 UTF-16 units
    }

    #[test]
    fn incremental_edits_insert_delete_and_replace() {
        use tower_lsp::lsp_types::TextDocumentContentChangeEvent;
        let r = |sl: u32, sc: u32, el: u32, ec: u32| {
            Some(Range::new(Position::new(sl, sc), Position::new(el, ec)))
        };
        // Insert "world" after "hello ".
        let out = apply_content_changes(
            "hello \n",
            &[TextDocumentContentChangeEvent {
                range: r(0, 6, 0, 6),
                range_length: None,
                text: "world".to_owned(),
            }],
        );
        assert_eq!(out.as_deref(), Some("hello world\n"));
        // Delete " world" again (single-line delete).
        let out = apply_content_changes(
            "hello world\n",
            &[TextDocumentContentChangeEvent {
                range: r(0, 5, 0, 11),
                range_length: None,
                text: String::new(),
            }],
        );
        assert_eq!(out.as_deref(), Some("hello\n"));
        // Multi-line replace.
        let out = apply_content_changes(
            "a: 1\nb: 2\nc: 3\n",
            &[TextDocumentContentChangeEvent {
                range: r(0, 3, 2, 4),
                range_length: None,
                text: "x".to_owned(),
            }],
        );
        assert_eq!(out.as_deref(), Some("a: x\n"));
    }

    #[test]
    fn sequential_changes_apply_against_intermediate_state() {
        use tower_lsp::lsp_types::TextDocumentContentChangeEvent;
        let changes = vec![
            // Insert a line at the top; every later range shifts down one.
            TextDocumentContentChangeEvent {
                range: Some(Range::new(Position::new(0, 0), Position::new(0, 0))),
                range_length: None,
                text: "# header\n".to_owned(),
            },
            // Replace "1" in "a: 1", which shifted from line 0 to line 1.
            TextDocumentContentChangeEvent {
                range: Some(Range::new(Position::new(1, 3), Position::new(1, 4))),
                range_length: None,
                text: "9".to_owned(),
            },
        ];
        let out = apply_content_changes("a: 1\n", &changes);
        assert_eq!(out.as_deref(), Some("# header\na: 9\n"));
    }

    #[test]
    fn full_text_change_still_replaces_whole_buffer() {
        use tower_lsp::lsp_types::TextDocumentContentChangeEvent;
        let out = apply_content_changes(
            "old\n",
            &[TextDocumentContentChangeEvent {
                range: None,
                range_length: None,
                text: "brand new\n".to_owned(),
            }],
        );
        assert_eq!(out.as_deref(), Some("brand new\n"));
    }

    #[test]
    fn out_of_range_edit_is_rejected_not_corrupting() {
        use tower_lsp::lsp_types::TextDocumentContentChangeEvent;
        let out = apply_content_changes(
            "tiny\n",
            &[TextDocumentContentChangeEvent {
                range: Some(Range::new(Position::new(0, 0), Position::new(9, 0))),
                range_length: None,
                text: "x".to_owned(),
            }],
        );
        assert_eq!(out, None);
    }
}
