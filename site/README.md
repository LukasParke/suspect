# suspect.dev

SvelteKit 2 + Svelte 5 documentation and project site for [suspect](../README.md), built from the checked-in repository documentation (`docs/`, `BENCHMARKS.md`, `CHANGELOG.md`) with dual-theme Shiki syntax highlighting and full static prerendering.

## Development

Use Node 24, the repository's Rust toolchain, and [Zig 0.15.2](https://ziglang.org/download/) on your `PATH`. Zig cross-compiles the tree-sitter C sources for WebAssembly. Run these commands from a POSIX shell:

```sh
cd site
rustup target add wasm32-wasip1
npm ci
npm run dev
```

`npm run sync` regenerates `src/lib/generated/` and `static/sitemap.xml` from `../docs/`, `../BENCHMARKS.md`, and `../CHANGELOG.md` before `dev`, `check`, and `build`.

## Response schema playground

`npm run validator` builds the standalone, locked Rust crate in `validator/` before `dev` and `build`. Restart the dev server after changing Rust code. Vite bundles the resulting Wasm module with the static site. Neither Rust nor Zig is needed to serve the output.

The playground runs the same `suspect_runtime::Schemas::validate_as` response check as the native tools, using JSON Schema 2020-12, response-direction requiredness, and the selected format policy. Only the module is fetched; the raw schema and body stay in a browser worker. The checker accepts up to 256 KiB of combined JSON. It reports unavailable, invalid or incomplete evaluations separately from a passing check, including unresolved external references. This is a standalone schema check, not a live HTTP exchange or an execution of the illustrated Arazzo workflow.

## Verification and Build

```sh
npm run test:validator
npm run check
npm run build
npm run preview
```

The static build outputs precompressed assets to `site/build/` with strict prerender link and heading-anchor verification (`handleHttpError: 'fail'`, `handleMissingId: 'fail'`).

## Deployment to `suspect.dev`

- **Cloudflare Workers Static Assets** (`wrangler.jsonc`): run `npx wrangler@4 deploy` from `site/`, or configure `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID` in GitHub repository secrets so `.github/workflows/site.yml` deploys automatically on push to `main`.
- **Static hosting / GitHub Pages**: serve `site/build/` directly (`static/CNAME` sets `suspect.dev`, `404.html` handles missing routes).
