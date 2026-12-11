# LSP screenshot capture harness

Generates the nine VS Code LSP screenshots under [`docs/images/`](../images/)
from live `suspect-lsp` responses for [`docs/demo/petstore.yaml`](../demo/petstore.yaml)
(also mirrored into `site/static/images/` by `site/scripts/sync-docs.mjs`).

## Files

- `showcase_data.json` — captured real server responses (diagnostics, hover,
  code actions, completion, go-to-definition, semantic tokens, inlay hints,
  workspace symbols, rename) produced by `cargo run --example showcase -p suspect-lsp`.
- `render.py` — builds VS Code Dark Modern HTML views from `showcase_data.json`,
  captures each view at 2x scale in headless Chrome/Chromium, and crops the
  output with Pillow.

## Regenerating screenshots

Requires Google Chrome (or `CHROME=/path/to/chromium`) and Python Pillow:

```sh
cargo run --example showcase -p suspect-lsp
python3 docs/capture/render.py --out docs/images
```

Pass `--keep-html` to retain intermediate HTML files for debugging layout
changes.
