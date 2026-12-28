<script lang="ts">
	import { docHref, docsMeta } from '#lib/data.ts';

	const featured = [
		{
			slug: 'guide/getting-started',
			badge: 'Start here',
			title: 'Getting Started with suspect',
			desc: 'Install suspect, configure .suspect.yaml, lint a spec, run the mock gateway, test workflows, and generate SDKs.'
		},
		{
			slug: 'guide/contract-testing',
			badge: 'Testing',
			title: 'Contract Testing & Arazzo Workflows',
			desc: 'Execute Arazzo 1.0/1.1 suites with strict schema checks, sub-workflows, coverage gates, and cassette replay.'
		},
		{
			slug: 'guide/linting',
			badge: 'Linting',
			title: 'Validation, Rulesets & Custom Rules',
			desc: 'Configure .suspect.yaml, baselines, inline suppressions, Spectral rulesets, and Bun-powered TypeScript rules.'
		},
		{
			slug: 'guide/projects-and-ci',
			badge: 'CI & Pipelines',
			title: 'Projects, Workspaces & CI Gates',
			desc: 'Wire overlays, publication profiles, contract packages, docs, SDKs, and GitHub Actions from one manifest.'
		},
		{
			slug: 'guide/sdk-generation',
			badge: 'Codegen',
			title: '12-Language Native SDK Generation',
			desc: 'Generate models, checked codecs, HTTP clients, pagination, OAuth, and docs across 12 languages.'
		},
		{
			slug: 'design/architecture',
			badge: 'Architecture',
			title: '25-Crate System Architecture',
			desc: 'Explore the parse-once pipeline from lossless tree-sitter CSTs through the shared contract runtime and LSP.'
		}
	];
</script>

<svelte:head>
	<title>Documentation — suspect.dev</title>
	<meta name="description" content="Complete guides, references, SDK notes, architecture specs, and ADRs for suspect." />
</svelte:head>

<div class="docs-home">
	<span class="badge badge-accent">{docsMeta.pages.length} pages · synced from repo</span>
	<h1>Documentation</h1>
	<p class="intro">
		Guides, generated CLI &amp; diagnostic references, per-language SDK backend docs, normative
		architecture specifications, and all 41 architecture decision records.
	</p>

	<div class="featured-grid">
		{#each featured as f}
			<a href={docHref(f.slug)} class="feat-card">
				<span class="badge">{f.badge}</span>
				<h3>{f.title}</h3>
				<p>{f.desc}</p>
			</a>
		{/each}
	</div>

	<div class="sec-grid">
		{#each docsMeta.sidebar as sec}
			<section class="sec-block">
				<div class="sec-bar">
					<h2>{sec.label}</h2>
					<span class="badge">{sec.items.length}</span>
				</div>
				<ul>
					{#each sec.items.filter((i) => !i.isNested).slice(0, 12) as item}
						<li><a href={docHref(item.slug)}>{item.title}</a></li>
					{/each}
					{#if sec.items.filter((i) => !i.isNested).length > 12}
						<li class="more">
							<a href={docHref(sec.items[0].slug)}>
								View all {sec.items.length} pages in {sec.label} →
							</a>
						</li>
					{/if}
				</ul>
			</section>
		{/each}
	</div>
</div>

<style>
	.docs-home h1 {
		margin: 12px 0 10px;
		font-size: 2.2rem;
		font-weight: 800;
		letter-spacing: -0.03em;
	}

	.intro {
		margin: 0 0 28px;
		color: var(--ink-muted);
		max-width: 66ch;
	}

	.featured-grid {
		display: grid;
		grid-template-columns: repeat(2, 1fr);
		gap: 14px;
		margin-bottom: 36px;
	}

	.feat-card {
		padding: 18px;
		border-radius: var(--radius);
		border: 1px solid var(--border);
		background: var(--bg-elev);
		color: var(--ink);
		text-decoration: none;
		transition: border-color 140ms ease;
	}

	.feat-card:hover {
		border-color: var(--accent);
		text-decoration: none;
	}

	.feat-card h3 {
		margin: 10px 0 6px;
		font-size: 1.02rem;
	}

	.feat-card p {
		margin: 0;
		font-size: 0.85rem;
		color: var(--ink-muted);
	}

	.sec-grid {
		display: grid;
		grid-template-columns: repeat(2, 1fr);
		gap: 20px;
	}

	.sec-block {
		padding: 18px;
		border-radius: var(--radius);
		border: 1px solid var(--border);
		background: var(--bg-elev);
	}

	.sec-bar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		margin-bottom: 12px;
	}

	.sec-bar h2 {
		margin: 0;
		font-size: 1rem;
		font-weight: 700;
	}

	.sec-block ul {
		list-style: none;
		padding: 0;
		margin: 0;
		display: flex;
		flex-direction: column;
		gap: 6px;
	}

	.sec-block li a {
		font-size: 0.86rem;
		color: var(--ink-muted);
	}

	.sec-block li a:hover {
		color: var(--accent);
	}

	.more a {
		color: var(--accent) !important;
		font-weight: 600;
	}

	@media (max-width: 680px) {
		.featured-grid,
		.sec-grid {
			grid-template-columns: 1fr;
		}
	}
</style>
