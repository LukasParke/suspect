# Suspect for VS Code

Language support and API workflows for OpenAPI (3.0, 3.1, 3.2, and Swagger 2.0),
Arazzo 1.0/1.1, Overlay 1.0/1.1, and load profiles powered by the `suspect`
Rust language server.

## Features

- **Real-time diagnostics**: structure, semantic validation, JSON Schema 2020-12,
  Spectral-compatible linting, Markdown checks, and TypeScript custom rules —
  matching `suspect check` and CI.
- **Navigation and editing**: cross-file `$ref` go-to-definition, find
  references, hover documentation, schema-aware completion, symbol outline,
  rename, formatting, semantic Markdown highlighting, inlay hints, and quick
  fixes.
- **Contract testing**: run Arazzo workflows from the Testing view or open them
  as interactive notebooks against a live server or recorded cassettes.
- **Mock gateway**: start and stop a contract-enforcing mock server from the
  Command Palette or status bar.
- **SDK and documentation generation**: live SDK preview, drift checks, and
  documentation previews for twelve target languages.

## Configuration

The extension reads your workspace's `.suspect.yaml` and `suspect.project.json`
with full JSON Schema validation. Any VS Code `suspect.*` setting overrides the
committed config file when set (leave at `null` to defer to `.suspect.yaml`).
Run **Suspect: Explain Configuration** to see every active setting and where it
came from.

## Binary

Platform-specific VSIX builds bundle the matching `suspect` binary. The
universal VSIX resolves `suspect` from `PATH` or the `suspect.basePath` setting.

## Documentation

Full guides and references live in the
[suspect repository](https://github.com/LukasParke/suspect).
