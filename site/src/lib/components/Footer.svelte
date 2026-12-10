<script lang="ts">
	import BrandMark from './BrandMark.svelte';
</script>

<footer class="footer">
	<div class="container footer-grid">
		<div class="brand-col">
			<a href="/" class="brand">
				<BrandMark size={24} />
				<span>suspect<span class="accent">.dev</span></span>
			</a>
			<p class="desc">
				All-in-one Rust toolkit for OpenAPI 3.0–3.2, Swagger 2.0, Arazzo 1.0/1.1, and Overlay 1.0.
				Parse once, reuse everywhere.
			</p>
			<div class="meta">MIT OR Apache-2.0 · Zero AGPL lineage · Built in Rust</div>
		</div>

		<div class="col">
			<h4>Platform</h4>
			<a href="/docs/guide/contract-testing">Contract Testing & Arazzo</a>
			<a href="/docs/guide/linting">Validation & Spectral Lint</a>
			<a href="/docs/guide/gateway">Mock & Replay Gateway</a>
			<a href="/docs/guide/load-testing">Arazzo Load Testing</a>
			<a href="/sdks">12-Language Native SDKs</a>
		</div>

		<div class="col">
			<h4>Explorers</h4>
			<a href="/playground">Interactive Playground</a>
			<a href="/diagnostics">Diagnostics & Lint Rules</a>
			<a href="/cli">CLI Command Reference</a>
			<a href="/benchmarks">Corpus Benchmarks</a>
			<a href="/docs/adr">Architecture Decisions (ADRs)</a>
		</div>

		<div class="col">
			<h4>Project</h4>
			<a href="/docs">Documentation Home</a>
			<a href="/docs/guide/editors">VS Code, Zed & Neovim LSP</a>
			<a href="/changelog">Changelog</a>
			<a href="https://github.com/LukasParke/suspect" target="_blank" rel="noopener noreferrer">
				GitHub Repository ↗
			</a>
			<a
				href="https://github.com/LukasParke/suspect/releases"
				target="_blank"
				rel="noopener noreferrer"
			>
				Releases & Binaries ↗
			</a>
		</div>
	</div>
</footer>

<style>
	.footer {
		border-top: 1px solid var(--border);
		background: var(--bg-elev);
		padding: 48px 0 56px;
		margin-top: 72px;
	}

	.footer-grid {
		display: grid;
		grid-template-columns: 1.5fr repeat(3, 1fr);
		gap: 32px;
	}

	.brand {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		color: var(--ink);
		font-weight: 800;
		font-size: 1rem;
		letter-spacing: -0.02em;
	}

	.brand:hover {
		text-decoration: none;
	}

	.accent {
		color: var(--accent);
		font-family: var(--font-mono);
	}

	.desc {
		margin: 12px 0 14px;
		font-size: 0.86rem;
		color: var(--ink-muted);
		max-width: 34ch;
	}

	.meta {
		font-family: var(--font-mono);
		font-size: 0.74rem;
		color: var(--ink-dim);
	}

	.col {
		display: flex;
		flex-direction: column;
		gap: 8px;
	}

	.col h4 {
		margin: 0 0 6px;
		font-size: 0.78rem;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		color: var(--ink-dim);
		font-family: var(--font-mono);
	}

	.col a {
		font-size: 0.86rem;
		color: var(--ink-muted);
	}

	.col a:hover {
		color: var(--ink);
		text-decoration: none;
	}

	@media (max-width: 820px) {
		.footer-grid {
			grid-template-columns: 1fr 1fr;
		}
		.brand-col {
			grid-column: 1 / -1;
		}
	}

	@media (max-width: 520px) {
		.footer-grid {
			grid-template-columns: 1fr;
		}
	}
</style>
