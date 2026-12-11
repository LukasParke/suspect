<script lang="ts">
	import { browser } from '$app/environment';
	import { page } from '$app/stores';
	import { diagnostics, type DiagnosticRule } from '$lib/data';

	let search = $state('');
	let selectedCheck = $state('all');
	let selectedSeverity = $state('all');
	let selectedClass = $state('all');
	let expandedCode = $state<string | null>(null);
	let copiedSnippet = $state<string | null>(null);

	$effect(() => {
		if (!browser) return;
		const q = $page.url.searchParams.get('q');
		if (q) search = q;
	});

	const checks = $derived(['all', ...Array.from(new Set(diagnostics.map((d) => d.check)))]);
	const severities = ['all', 'error', 'warning', 'info', 'hint'];
	const classes = ['all', 'document', 'design', 'sdk'];

	const filtered = $derived.by(() => {
		const q = search.trim().toLowerCase();
		return diagnostics.filter((d) => {
			if (selectedCheck !== 'all' && d.check !== selectedCheck) return false;
			if (selectedSeverity !== 'all' && d.severity !== selectedSeverity) return false;
			if (selectedClass !== 'all' && d.class !== selectedClass) return false;
			if (!q) return true;
			return (
				d.code.toLowerCase().includes(q) ||
				d.summary.toLowerCase().includes(q) ||
				d.howToFix.toLowerCase().includes(q) ||
				d.check.toLowerCase().includes(q) ||
				d.aliases.some((a) => a.toLowerCase().includes(q))
			);
		});
	});

	function sevBadge(sev: string): string {
		if (sev === 'error') return 'badge-err';
		if (sev === 'warning') return 'badge-warn';
		if (sev === 'info') return 'badge-info';
		return '';
	}

	function copyText(id: string, text: string) {
		navigator.clipboard?.writeText(text);
		copiedSnippet = id;
		setTimeout(() => {
			if (copiedSnippet === id) copiedSnippet = null;
		}, 1300);
	}

	function configSnippet(rule: DiagnosticRule): string {
		return `# .suspect.yaml\nlint:\n  rules:\n    ${rule.code}: warning  # error | warning | info | hint | off`;
	}

	function ignoreSnippet(rule: DiagnosticRule): string {
		return `# suspect-ignore-next-line ${rule.code}`;
	}
</script>

<svelte:head>
	<title>Diagnostic & Lint Rules ({diagnostics.length}) — suspect.dev</title>
	<meta
		name="description"
		content="Search and filter every OpenAPI, Swagger, Arazzo, Overlay, Spectral lint, and SDK admission diagnostic code in suspect."
	/>
	<link rel="canonical" href="https://suspect.dev/diagnostics" />
</svelte:head>

<section class="container page">
	<div class="head">
		<span class="badge badge-accent">{diagnostics.length} built-in codes · auto-synced from registry</span>
		<h1>Diagnostic &amp; Lint Rule Explorer</h1>
		<p>
			Every code emitted by <code>suspect check</code>, <code>validate</code>, <code>lint</code>,
			and <code>suspect lsp</code>. Click any code to inspect remediation guidance, aliases, and
			copyable <code>.suspect.yaml</code> overrides or inline suppressions.
		</p>
	</div>

	<div class="controls">
		<input
			type="search"
			bind:value={search}
			placeholder="Filter by code, alias, summary, or fix (e.g. arazzo-, security-, nullable, operationId)…"
			class="search-input"
			aria-label="Filter diagnostics"
		/>

		<div class="filter-row">
			<div class="chip-group">
				<span class="chip-lbl">Severity:</span>
				{#each severities as sev}
					<button
						type="button"
						class="chip"
						class:active={selectedSeverity === sev}
						onclick={() => (selectedSeverity = sev)}
					>
						{sev}
					</button>
				{/each}
			</div>

			<div class="chip-group">
				<span class="chip-lbl">Class:</span>
				{#each classes as cls}
					<button
						type="button"
						class="chip"
						class:active={selectedClass === cls}
						onclick={() => (selectedClass = cls)}
					>
						{cls}
					</button>
				{/each}
			</div>
		</div>

		<div class="chip-group wrap">
			<span class="chip-lbl">Check:</span>
			{#each checks as chk}
				<button
					type="button"
					class="chip mono"
					class:active={selectedCheck === chk}
					onclick={() => (selectedCheck = chk)}
				>
					{chk}
				</button>
			{/each}
		</div>
	</div>

	<div class="result-bar">
		<span class="tabular">Showing <strong>{filtered.length}</strong> of {diagnostics.length} rules</span>
		{#if search || selectedCheck !== 'all' || selectedSeverity !== 'all' || selectedClass !== 'all'}
			<button
				type="button"
				class="reset-btn"
				onclick={() => {
					search = '';
					selectedCheck = 'all';
					selectedSeverity = 'all';
					selectedClass = 'all';
				}}
			>
				Reset filters
			</button>
		{/if}
	</div>

	<div class="rule-list">
		{#each filtered as rule (rule.check + ':' + rule.code)}
			{@const key = rule.check + ':' + rule.code}
			{@const isOpen = expandedCode === key}
			<div class="rule-card" class:open={isOpen}>
				<button
					type="button"
					class="rule-summary"
					aria-expanded={isOpen}
					onclick={() => (expandedCode = isOpen ? null : key)}
				>
					<div class="rule-left">
						<code class="rule-code">{rule.code}</code>
						<span class={`badge ${sevBadge(rule.severity)}`}>{rule.severity}</span>
						<span class="badge">{rule.check}</span>
						{#if rule.class !== 'document'}
							<span class="badge badge-accent">{rule.class}</span>
						{/if}
					</div>
					<div class="rule-desc">{rule.summary}</div>
					<span class="chev">{isOpen ? '▾' : '▸'}</span>
				</button>

				{#if isOpen}
					<div class="rule-detail">
						{#if rule.howToFix}
							<div class="fix-box">
								<span class="lbl">How to fix</span>
								<p>{rule.howToFix}</p>
							</div>
						{/if}
						{#if rule.aliases.length > 0}
							<div class="alias-row">
								<span class="lbl">Spectral / Legacy Aliases:</span>
								{#each rule.aliases as alias}
									<code class="alias-pill">{alias}</code>
								{/each}
							</div>
						{/if}
						<div class="snippet-grid">
							<div class="snippet">
								<div class="snip-bar">
									<span>.suspect.yaml override</span>
									<button
										type="button"
										onclick={() => copyText(key + ':cfg', configSnippet(rule))}
									>
										{copiedSnippet === key + ':cfg' ? 'Copied' : 'Copy'}
									</button>
								</div>
								<pre><code>{configSnippet(rule)}</code></pre>
							</div>
							<div class="snippet">
								<div class="snip-bar">
									<span>Inline suppression</span>
									<button
										type="button"
										onclick={() => copyText(key + ':ign', ignoreSnippet(rule))}
									>
										{copiedSnippet === key + ':ign' ? 'Copied' : 'Copy'}
									</button>
								</div>
								<pre><code>{ignoreSnippet(rule)}</code></pre>
							</div>
						</div>
					</div>
				{/if}
			</div>
		{/each}
	</div>
</section>

<style>
	.page {
		padding-top: 38px;
		padding-bottom: 56px;
	}

	.head {
		max-width: 760px;
		margin-bottom: 26px;
	}

	.head h1 {
		margin: 12px 0 10px;
		font-size: clamp(1.85rem, 3.2vw, 2.5rem);
		font-weight: 800;
		letter-spacing: -0.03em;
	}

	.head p {
		margin: 0;
		color: var(--ink-muted);
	}

	.controls {
		display: flex;
		flex-direction: column;
		gap: 12px;
		padding: 16px;
		border: 1px solid var(--border);
		border-radius: 12px;
		background: var(--bg-elev);
		margin-bottom: 18px;
	}

	.search-input {
		width: 100%;
		padding: 10px 14px;
		border-radius: 8px;
		border: 1px solid var(--border-strong);
		background: var(--bg);
		color: var(--ink);
		font-size: 0.92rem;
	}

	.search-input:focus {
		outline: none;
		border-color: var(--accent);
	}

	.filter-row {
		display: flex;
		flex-wrap: wrap;
		gap: 16px;
	}

	.chip-group {
		display: flex;
		align-items: center;
		gap: 6px;
		flex-wrap: wrap;
	}

	.chip-lbl {
		font-family: var(--font-mono);
		font-size: 0.72rem;
		text-transform: uppercase;
		color: var(--ink-dim);
		margin-right: 4px;
	}

	.chip {
		padding: 4px 10px;
		border-radius: 999px;
		border: 1px solid var(--border);
		background: var(--bg-subtle);
		color: var(--ink-muted);
		font-size: 0.76rem;
		font-weight: 600;
		cursor: pointer;
	}

	.chip.active {
		background: var(--accent-soft);
		border-color: var(--accent-border);
		color: var(--accent);
	}

	.result-bar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		margin-bottom: 12px;
		font-size: 0.84rem;
		color: var(--ink-muted);
	}

	.reset-btn {
		border: none;
		background: transparent;
		color: var(--accent);
		font-weight: 600;
		cursor: pointer;
	}

	.rule-list {
		display: flex;
		flex-direction: column;
		gap: 8px;
	}

	.rule-card {
		border: 1px solid var(--border);
		border-radius: 10px;
		background: var(--bg-elev);
		overflow: hidden;
	}

	.rule-card.open {
		border-color: var(--accent-border);
	}

	.rule-summary {
		width: 100%;
		display: grid;
		grid-template-columns: minmax(280px, 1.15fr) minmax(0, 1.5fr) 24px;
		gap: 12px;
		align-items: center;
		text-align: left;
		padding: 12px 16px;
		border: none;
		background: transparent;
		color: var(--ink);
		cursor: pointer;
	}

	.rule-summary:hover {
		background: var(--bg-subtle);
	}

	.rule-left {
		display: flex;
		align-items: center;
		gap: 8px;
		flex-wrap: wrap;
	}

	.rule-code {
		font-weight: 700;
		font-size: 0.86rem;
		color: var(--ink);
	}

	.rule-desc {
		font-size: 0.85rem;
		color: var(--ink-muted);
	}

	.chev {
		color: var(--ink-dim);
		text-align: right;
	}

	.rule-detail {
		padding: 14px 16px 16px;
		border-top: 1px solid var(--border);
		background: var(--bg);
		display: flex;
		flex-direction: column;
		gap: 12px;
	}

	.lbl {
		display: block;
		font-family: var(--font-mono);
		font-size: 0.72rem;
		text-transform: uppercase;
		letter-spacing: 0.05em;
		color: var(--ink-dim);
		margin-bottom: 4px;
	}

	.fix-box p {
		margin: 0;
		font-size: 0.88rem;
		color: var(--ink);
	}

	.alias-row {
		display: flex;
		align-items: center;
		gap: 8px;
		flex-wrap: wrap;
	}

	.alias-pill {
		font-size: 0.78rem;
		padding: 2px 8px;
		border-radius: 4px;
		background: var(--bg-subtle);
		border: 1px solid var(--border);
	}

	.snippet-grid {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 12px;
	}

	.snippet {
		border: 1px solid var(--border);
		border-radius: 8px;
		background: var(--bg-code);
		overflow: hidden;
	}

	.snip-bar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		padding: 5px 10px;
		background: var(--bg-subtle);
		border-bottom: 1px solid var(--border);
		font-family: var(--font-mono);
		font-size: 0.72rem;
		color: var(--ink-dim);
	}

	.snip-bar button {
		border: 1px solid var(--border-strong);
		background: var(--bg-elev);
		color: var(--ink-muted);
		font-family: var(--font-mono);
		font-size: 0.7rem;
		padding: 2px 8px;
		border-radius: 4px;
		cursor: pointer;
	}

	.snippet pre {
		margin: 0;
		padding: 10px 12px;
		font-size: 0.78rem;
		overflow-x: auto;
	}

	@media (max-width: 780px) {
		.rule-summary {
			grid-template-columns: 1fr 20px;
		}
		.rule-desc {
			grid-column: 1 / -1;
		}
		.snippet-grid {
			grid-template-columns: 1fr;
		}
	}
</style>
