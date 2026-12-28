<script lang="ts">
	import { goto } from '$app/navigation';
	import { cliData, diagnostics, docHref, docsMeta } from '#lib/data.ts';

	let { open = $bindable(false) }: { open: boolean } = $props();

	let query = $state('');
	let activeIndex = $state(0);
	let inputEl: HTMLInputElement | undefined = $state();

	interface Hit {
		kind: 'Doc' | 'CLI' | 'Diagnostic';
		title: string;
		subtitle: string;
		href: string;
		tag?: string;
	}

	const quickLinks: Hit[] = [
		{
			kind: 'Doc',
			title: 'Contract testing & Arazzo workflows',
			subtitle: 'test run, coverage gates, sub-workflows, cassettes, CI',
			href: '/docs/guide/contract-testing'
		},
		{
			kind: 'Doc',
			title: 'Checking and linting',
			subtitle: 'check, rulesets, baselines, inline suppressions, Bun TS rules',
			href: '/docs/guide/linting'
		},
		{
			kind: 'Doc',
			title: 'SDK generation (12 native languages)',
			subtitle: 'TypeScript, Python, Go, Rust, Swift, Java, Kotlin, C#, Ruby, PHP, Dart, C++',
			href: '/docs/guide/sdk-generation'
		},
		{
			kind: 'Doc',
			title: 'Mock, proxy, record & replay gateway',
			subtitle: 'suspect traffic gateway --mode mock --enforce',
			href: '/docs/guide/gateway'
		},
		{
			kind: 'CLI',
			title: 'suspect gen arazzo',
			subtitle: 'Synthesize executable Arazzo 1.0.1 contract tests from OpenAPI',
			href: '/cli?q=arazzo'
		}
	];

	const results = $derived.by(() => {
		const q = query.trim().toLowerCase();
		if (!q) return quickLinks;
		const hits: { score: number; hit: Hit }[] = [];

		for (const p of docsMeta.pages) {
			const titleL = p.title.toLowerCase();
			const slugL = p.slug.toLowerCase();
			const excerptL = p.excerpt.toLowerCase();
			let score = 0;
			if (titleL === q || slugL === q) score = 100;
			else if (titleL.includes(q)) score = 75;
			else if (slugL.includes(q)) score = 60;
			else if (p.headings.some((h) => h.toLowerCase().includes(q))) score = 45;
			else if (excerptL.includes(q)) score = 20;
			if (score > 0) {
				hits.push({
					score,
					hit: {
						kind: 'Doc',
						title: p.title,
						subtitle: p.summary || p.slug,
						href: docHref(p.slug),
						tag: p.section
					}
				});
			}
		}

		for (const c of cliData.commands) {
			const cmdL = c.command.toLowerCase();
			const descL = c.description.toLowerCase();
			let score = 0;
			if (cmdL === q) score = 98;
			else if (cmdL.includes(q)) score = 70;
			else if (descL.includes(q)) score = 35;
			if (score > 0) {
				hits.push({
					score,
					hit: {
						kind: 'CLI',
						title: c.command,
						subtitle: c.description,
						href: `/cli?q=${encodeURIComponent(c.command)}`,
						tag: c.group
					}
				});
			}
		}

		for (const d of diagnostics) {
			const codeL = d.code.toLowerCase();
			const sumL = d.summary.toLowerCase();
			let score = 0;
			if (codeL === q) score = 96;
			else if (codeL.includes(q)) score = 65;
			else if (d.aliases.some((a) => a.toLowerCase().includes(q))) score = 55;
			else if (sumL.includes(q)) score = 25;
			if (score > 0) {
				hits.push({
					score,
					hit: {
						kind: 'Diagnostic',
						title: d.code,
						subtitle: d.summary,
						href: `/diagnostics?q=${encodeURIComponent(d.code)}`,
						tag: d.check
					}
				});
			}
		}

		hits.sort((a, b) => b.score - a.score);
		return hits.slice(0, 14).map((h) => h.hit);
	});

	$effect(() => {
		if (open) {
			activeIndex = 0;
			setTimeout(() => inputEl?.focus(), 10);
		} else {
			query = '';
		}
	});

	$effect(() => {
		query;
		activeIndex = 0;
	});

	function select(hit: Hit) {
		open = false;
		goto(hit.href);
	}

	function onKeydown(e: KeyboardEvent) {
		if (e.key === 'Escape') {
			open = false;
		} else if (e.key === 'ArrowDown') {
			e.preventDefault();
			activeIndex = Math.min(results.length - 1, activeIndex + 1);
		} else if (e.key === 'ArrowUp') {
			e.preventDefault();
			activeIndex = Math.max(0, activeIndex - 1);
		} else if (e.key === 'Enter' && results[activeIndex]) {
			e.preventDefault();
			select(results[activeIndex]);
		}
	}
</script>

{#if open}
	<div
		class="backdrop"
		role="dialog"
		aria-modal="true"
		aria-label="Search suspect.dev"
		tabindex="-1"
		onclick={(e) => {
			if (e.target === e.currentTarget) open = false;
		}}
		onkeydown={onKeydown}
	>
		<div class="modal">
			<div class="input-row">
				<svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2">
					<circle cx="11" cy="11" r="7" />
					<path d="M21 21l-4.35-4.35" stroke-linecap="round" />
				</svg>
				<input
					bind:this={inputEl}
					bind:value={query}
					type="search"
					placeholder={`Search ${docsMeta.pages.length} docs, ${diagnostics.length} diagnostic codes, ${cliData.commands.length} CLI commands…`}
					aria-label="Search query"
				/>
				<kbd>ESC</kbd>
			</div>

			<div class="results">
				{#if results.length === 0}
					<div class="empty">No results for “{query}”. Try `arazzo`, `coverage`, `sdk`, or `oas-`.</div>
				{:else}
					{#each results as hit, idx}
						<button
							type="button"
							class="row"
							class:selected={idx === activeIndex}
							onmouseenter={() => (activeIndex = idx)}
							onclick={() => select(hit)}
						>
							<div class="row-top">
								<span class="kind" data-kind={hit.kind}>{hit.kind}</span>
								<span class="title" class:mono={hit.kind !== 'Doc'}>{hit.title}</span>
								{#if hit.tag}
									<span class="tag">{hit.tag}</span>
								{/if}
							</div>
							<div class="sub">{hit.subtitle}</div>
						</button>
					{/each}
				{/if}
			</div>

			<div class="hint-bar">
				<span><kbd>↑</kbd><kbd>↓</kbd> navigate</span>
				<span><kbd>↵</kbd> open</span>
				<span><kbd>ESC</kbd> close</span>
			</div>
		</div>
	</div>
{/if}

<style>
	.backdrop {
		position: fixed;
		inset: 0;
		z-index: 100;
		background: rgba(5, 7, 10, 0.72);
		backdrop-filter: blur(4px);
		display: flex;
		align-items: flex-start;
		justify-content: center;
		padding: 10vh 16px 24px;
	}

	.modal {
		width: 100%;
		max-width: 640px;
		background: var(--bg-elev);
		border: 1px solid var(--border-strong);
		border-radius: 12px;
		box-shadow: var(--shadow);
		overflow: hidden;
	}

	.input-row {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 13px 16px;
		border-bottom: 1px solid var(--border);
		color: var(--ink-muted);
	}

	.input-row input {
		flex: 1;
		border: none;
		outline: none;
		background: transparent;
		color: var(--ink);
		font-size: 0.96rem;
		font-family: var(--font-sans);
	}

	.input-row kbd,
	.hint-bar kbd {
		font-size: 0.7rem;
		padding: 2px 5px;
		border-radius: 4px;
		border: 1px solid var(--border-strong);
		background: var(--bg-subtle);
		color: var(--ink-dim);
	}

	.results {
		max-height: 55vh;
		overflow-y: auto;
		padding: 6px;
	}

	.row {
		display: block;
		width: 100%;
		text-align: left;
		padding: 10px 12px;
		border-radius: 8px;
		border: none;
		background: transparent;
		cursor: pointer;
		color: var(--ink);
	}

	.row.selected {
		background: var(--bg-subtle);
	}

	.row-top {
		display: flex;
		align-items: center;
		gap: 8px;
		flex-wrap: wrap;
	}

	.kind {
		font-family: var(--font-mono);
		font-size: 0.68rem;
		font-weight: 700;
		text-transform: uppercase;
		padding: 2px 6px;
		border-radius: 4px;
		background: var(--accent-soft);
		color: var(--accent);
	}

	.kind[data-kind='CLI'] {
		background: var(--ok-soft);
		color: var(--ok);
	}

	.kind[data-kind='Diagnostic'] {
		background: var(--info-soft);
		color: var(--info);
	}

	.title {
		font-weight: 600;
		font-size: 0.9rem;
	}

	.tag {
		margin-left: auto;
		font-family: var(--font-mono);
		font-size: 0.7rem;
		color: var(--ink-dim);
	}

	.sub {
		margin-top: 3px;
		font-size: 0.8rem;
		color: var(--ink-muted);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.empty {
		padding: 28px 16px;
		text-align: center;
		color: var(--ink-muted);
		font-size: 0.88rem;
	}

	.hint-bar {
		display: flex;
		gap: 16px;
		padding: 8px 14px;
		border-top: 1px solid var(--border);
		background: var(--bg-subtle);
		font-size: 0.74rem;
		color: var(--ink-dim);
	}

	.hint-bar span {
		display: inline-flex;
		align-items: center;
		gap: 4px;
	}
</style>
