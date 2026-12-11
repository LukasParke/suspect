# suspect.dev

SvelteKit 2 + Svelte 5 documentation and project site for [suspect](../README.md), built from the checked-in repository documentation (`docs/`, `BENCHMARKS.md`, `CHANGELOG.md`) with dual-theme Shiki syntax highlighting and full static prerendering.

## Development

```sh
cd site
npm install
npm run dev
```

`npm run sync` regenerates `src/lib/generated/` and `static/sitemap.xml` from `../docs/`, `../BENCHMARKS.md`, and `../CHANGELOG.md` before `dev`, `check`, and `build`.

## Verification and Build

```sh
npm run check
npm run build
npm run preview
```

The static build outputs precompressed assets to `site/build/` with strict prerender link and heading-anchor verification (`handleHttpError: 'fail'`, `handleMissingId: 'fail'`).

## Deployment to `suspect.dev`

- **Cloudflare Workers Static Assets** (`wrangler.jsonc`): run `npx wrangler@4 deploy` from `site/`, or configure `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID` in GitHub repository secrets so `.github/workflows/site.yml` deploys automatically on push to `main`.
- **Static hosting / GitHub Pages**: serve `site/build/` directly (`static/CNAME` sets `suspect.dev`, `404.html` handles missing routes).
