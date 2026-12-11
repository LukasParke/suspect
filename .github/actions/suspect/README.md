# Suspect GitHub Action

Composite GitHub Action installing a SHA-256-verified `suspect` CLI release
binary (or building from source with `version: source`) and optionally running
`check`, `test` (`suspect test run`), or `gen` (`suspect gen template`).

Full input/output tables, runner matrix, and workflow recipes:
[docs/reference/github-action.md](../../../docs/reference/github-action.md).

## Quick example

```yaml
- uses: LukasParke/suspect/.github/actions/suspect@v0.1.0
  with:
    command: check
    paths: specs/openapi.yaml
```

Omit `command` to install `suspect` onto `PATH` for subsequent shell steps
(`suspect ci`, `suspect diff breaking`, `suspect test load`, etc.).
