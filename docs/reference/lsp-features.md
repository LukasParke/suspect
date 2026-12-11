# LSP feature matrix

LSP 3.17 capabilities implemented by `suspect lsp` (`suspect-lsp`), serving
OpenAPI (3.0, 3.1, 3.2, and Swagger 2.0), Arazzo 1.0/1.1, Overlay 1.0/1.1,
load profiles (`*.load.yaml`), and `.suspect.yaml` / `suspect.project.json`
configuration files.

Non-API YAML and JSON files are left alone: the server sniffs document family
from content and skips ordinary workspace files. See the
[editors guide](../guide/editors.md) for VS Code, Zed, Neovim, Helix, and Emacs
setup.

## Document synchronization and workspace

| Method | Status | Behavior |
|---|---|---|
| `textDocument/didOpen`, `didChange`, `didSave`, `didClose` | Supported | Incremental text sync backed by tree-sitter incremental reparsing (~1.5 ms for 1 KB edits on multi-MB specs); `didClose` clears cached state and diagnostics. |
| `workspace/didChangeWatchedFiles` | Supported | Reloads `.suspect.yaml`, `suspect.project.json`, referenced spec fragments, and custom rulesets on disk changes. |
| `workspace/didChangeConfiguration` | Supported | Re-resolves editor settings over `.suspect.yaml` and environment variables, then republishes diagnostics. |
| `workspace/didChangeWorkspaceFolders` | Supported | Updates workspace roots and invalidates stale workspace caches. |
| `workspace/willCreateFiles`, `didCreateFiles`, `willRenameFiles`, `didRenameFiles`, `willDeleteFiles`, `didDeleteFiles` | Supported | Updates cross-file `$ref` caches and tracks YAML/JSON file moves and deletions. |
| `workspace/symbol`, `workspaceSymbol/resolve` | Supported | Searches operations, paths, schemas, responses, parameters, and Arazzo workflows across the workspace. |
| `workspace/executeCommand` | Supported | Executes server commands (`suspect.showRefs`, `suspect.addOperationId`, `suspect.generateExample`, `suspect.extractSchema`, `suspect.inlineSchema`, `suspect.renderPreview`, etc.); omits command IDs already claimed by the client via `experimental.suspect`. |

## Diagnostics

| Method | Status | Behavior |
|---|---|---|
| `textDocument/publishDiagnostics` | Supported | Runs the shared `suspect-check` pass (syntax, `$ref`, semantic validation, Swagger 2.0, Arazzo, Overlay, load profiles, built-in and custom lint rules, Markdown, vendor extensions, config schemas, and SDK readiness when codegen is configured). Respects `.suspect.yaml`, inline `# suspect-disable` comments, and editor severity floor. |
| `textDocument/diagnostic` | Supported | Pull diagnostics with result-ID caching keyed by document version and active policy. When a client advertises pull diagnostics, push is suppressed to avoid duplicates. |
| `workspace/diagnostic` | Supported | Workspace-wide pull diagnostics applying the same policy and severity floor. |

## Navigation and editing

| Method | Status | Behavior |
|---|---|---|
| `textDocument/definition` | Supported | Jumps from `$ref` targets, `operationId` references, Arazzo `sourceDescriptions`/`operationId`, and security scheme names across local and split files. |
| `textDocument/declaration`, `typeDefinition`, `implementation` | Supported | Resolves schema declarations, parameter/response type targets, and implementing operations/workflows. |
| `textDocument/references` | Supported | Finds all `$ref`, `operationId`, tag, and security scheme usages across the workspace. |
| `textDocument/hover` | Supported | Renders Markdown documentation for OpenAPI/Arazzo/Overlay keywords, resolved `$ref` schemas, JSON Schema keywords, and `.suspect.yaml` keys. |
| `textDocument/completion`, `completionItem/resolve` | Supported | Context-aware completions for OpenAPI/Arazzo/Overlay keys, `$ref` targets across workspace files, HTTP status codes, media types, security schemes, and `.suspect.yaml` keys. |
| `textDocument/prepareRename`, `rename` | Supported | Safely renames component schemas/parameters/responses, tags, security schemes, and `operationId`s across all referencing files. |
| `textDocument/codeAction`, `codeAction/resolve` | Supported | Quick fixes (`quickfix`) and `source.fixAll.suspect` actions, including adding missing `operationId`s, extracting/inlining `$ref`s, and generating examples. |
| `textDocument/formatting`, `rangeFormatting` | Supported | Canonical YAML/JSON formatting with optional OpenAPI key ordering (`format.sort_keys`). |
| `textDocument/documentSymbol` | Supported | Structured outline of info, servers, paths/operations, components, tags, and Arazzo workflows/steps. |
| `textDocument/foldingRange` | Supported | Folding ranges for paths, operations, components, schemas, and multiline description blocks. |
| `textDocument/documentHighlight` | Supported | Highlights matching keys, `$ref` targets, and identifiers in the active document. |
| `textDocument/selectionRange` | Supported | Syntax-aware expand/shrink selection over CST nodes. |
| `textDocument/linkedEditingRange` | Supported | Synchronized editing of linked template parameters (for example `{petId}` in path templates and parameter `name`). |
| `textDocument/documentLink`, `documentLink/resolve` | Supported | Clickable links for external `$ref` files and `externalDocs.url` entries. |

## Rich visual and hierarchy features

| Method | Status | Behavior |
|---|---|---|
| `textDocument/semanticTokens/full`, `full/delta`, `range` | Supported | Semantic highlighting for embedded Markdown in `description` fields (headings, emphasis, strong, links, inline/fenced code) and OpenAPI constructs. |
| `textDocument/inlayHint`, `inlayHint/resolve` | Supported | Inline `$ref` resolution hints (`editor.inlay_hints.refs`) and property type annotations (`editor.inlay_hints.properties`). |
| `textDocument/codeLens`, `codeLens/resolve` | Supported | Reference counts on components, Arazzo workflow run lenses, and documentation preview lenses. |
| `textDocument/documentColor`, `colorPresentation` | Supported | Color previews and pickers for color-formatted schema examples and vendor theme values. |
| `textDocument/prepareCallHierarchy`, `callHierarchy/incomingCalls`, `outgoingCalls` | Supported | Traces Arazzo workflow step calls to OpenAPI operations and `$ref` call chains. |
| `textDocument/prepareTypeHierarchy`, `typeHierarchy/supertypes`, `subtypes` | Supported | Inspects `allOf` / `oneOf` / `anyOf` schema composition relationships. |
| `textDocument/moniker` | Supported | Emits cross-workspace monikers for operations and component schemas. |

## Custom protocol extensions

Advertised under `InitializeResult.capabilities.experimental.suspect`:

| Request | Purpose |
|---|---|
| `suspect/explainConfig` | Returns every effective `.suspect.yaml` setting, its layer, and its override trace (used by VS Code's **Explain Configuration** command). |
| `suspect/documentKind` | Reports the detected document family (`openapi`, `arazzo`, `overlay`, `fragment`, `config`, or `other`) for context-sensitive editor UI. |
| `suspect/runWorkflow` | Executes an Arazzo workflow or single step and returns structured step verdicts and ranges. |
| `suspect/generationContract` | Queries available SDK backends, profiles, and target defaults for editor previews. |
| `suspect/renderSdk` | Renders an in-memory read-only SDK preview for the active document. |
