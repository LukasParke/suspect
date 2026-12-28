<script lang="ts">
	import { docHref } from '#lib/data.ts';
	import type { PageData } from './$types';

	let { data }: { data: PageData } = $props();
	const doc = $derived(data.doc);
</script>

<svelte:head>
	<title>{doc.title} — suspect.dev</title>
	<meta name="description" content={doc.summary || `${doc.title} — suspect documentation`} />
	<link rel="canonical" href={`https://suspect.dev${docHref(doc.slug)}`} />
</svelte:head>

<div class="article-grid">
	<article class="article-main">
		<div class="crumb-row">
			<div class="crumbs">
				<a href="/docs">Docs</a>
				<span>/</span>
				<span class="sec">{doc.section}</span>
			</div>
			<div class="meta-pills">
				<span class="badge">{doc.readingMinutes} min read</span>
				<a
					class="edit-link"
					href={`https://github.com/LukasParke/suspect/blob/main/${doc.sourcePath}`}
					target="_blank"
					rel="noopener noreferrer"
				>
					Source ↗
				</a>
			</div>
		</div>

		<div class="prose">
			{@html doc.html}
		</div>

		<nav class="pager" aria-label="Adjacent documentation pages">
			{#if doc.prev}
				<a href={docHref(doc.prev.slug)} class="pager-card">
					<span class="pager-lbl">← Previous</span>
					<span class="pager-title">{doc.prev.title}</span>
				</a>
			{:else}
				<div></div>
			{/if}
			{#if doc.next}
				<a href={docHref(doc.next.slug)} class="pager-card next">
					<span class="pager-lbl">Next →</span>
					<span class="pager-title">{doc.next.title}</span>
				</a>
			{/if}
		</nav>
	</article>

	{#if doc.toc.length > 0}
		<aside class="toc" aria-label="On this page">
			<div class="toc-title">On this page</div>
			<ul>
				{#each doc.toc as h}
					<li class:depth3={h.depth === 3}>
						<a href={`#${h.id}`}>{h.text}</a>
					</li>
				{/each}
			</ul>
		</aside>
	{/if}
</div>

<style>
	.article-grid {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 210px;
		gap: 32px;
		align-items: start;
	}

	.article-main {
		min-width: 0;
	}

	.crumb-row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		margin-bottom: 18px;
		flex-wrap: wrap;
	}

	.crumbs {
		display: flex;
		align-items: center;
		gap: 8px;
		font-family: var(--font-mono);
		font-size: 0.78rem;
		color: var(--ink-dim);
	}

	.crumbs .sec {
		text-transform: capitalize;
		color: var(--ink-muted);
	}

	.meta-pills {
		display: flex;
		align-items: center;
		gap: 10px;
	}

	.edit-link {
		font-family: var(--font-mono);
		font-size: 0.76rem;
		color: var(--ink-muted);
	}

	.toc {
		position: sticky;
		top: calc(var(--header-h) + 20px);
		max-height: calc(100dvh - var(--header-h) - 40px);
		overflow-y: auto;
		padding-left: 14px;
		border-left: 1px solid var(--border);
	}

	.toc-title {
		font-family: var(--font-mono);
		font-size: 0.72rem;
		font-weight: 700;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		color: var(--ink-dim);
		margin-bottom: 10px;
	}

	.toc ul {
		list-style: none;
		padding: 0;
		margin: 0;
		display: flex;
		flex-direction: column;
		gap: 6px;
	}

	.toc li a {
		display: block;
		font-size: 0.78rem;
		color: var(--ink-muted);
		line-height: 1.35;
	}

	.toc li.depth3 a {
		padding-left: 12px;
		font-size: 0.75rem;
		color: var(--ink-dim);
	}

	.toc li a:hover {
		color: var(--accent);
		text-decoration: none;
	}

	.pager {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 14px;
		margin-top: 48px;
		padding-top: 24px;
		border-top: 1px solid var(--border);
	}

	.pager-card {
		padding: 14px 16px;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--bg-elev);
		display: flex;
		flex-direction: column;
		gap: 4px;
		text-decoration: none;
	}

	.pager-card:hover {
		border-color: var(--accent);
		text-decoration: none;
	}

	.pager-card.next {
		text-align: right;
	}

	.pager-lbl {
		font-family: var(--font-mono);
		font-size: 0.72rem;
		color: var(--ink-dim);
	}

	.pager-title {
		font-size: 0.9rem;
		font-weight: 600;
		color: var(--ink);
	}

	@media (max-width: 1180px) {
		.article-grid {
			grid-template-columns: minmax(0, 1fr);
		}
		.toc {
			display: none;
		}
	}

	@media (max-width: 600px) {
		.pager {
			grid-template-columns: 1fr;
		}
	}
</style>
