<script lang="ts">
	import type { PageData } from './$types';

	let { data }: { data: PageData } = $props();
	const benchmarks = $derived(data.benchmarks);

	let activeSuite = $state(0);
	const current = $derived(benchmarks.suites[activeSuite] ?? benchmarks.suites[0]);

	const maxMs = $derived(
		current
			? Math.max(
					...current.rows.map((r) => (typeof r.ms === 'number' && r.ms > 0 ? r.ms : 0)),
					1
				)
			: 1
	);
</script>

<svelte:head>
	<title>Benchmarks & Corpus Telemetry — suspect.dev</title>
	<meta
		name="description"
		content="Criterion micro-benchmarks and real-world corpus numbers for suspect on Stripe, GitHub, Kubernetes, and DigitalOcean OpenAPI specs."
	/>
	<link rel="canonical" href="https://suspect.dev/benchmarks" />
</svelte:head>

<section class="container page">
	<div class="head">
		<span class="badge badge-ok">Criterion · release profile (thin LTO) · real-world corpus</span>
		<h1>Performance &amp; Corpus Benchmarks</h1>
		<p>
			Every number below is synced directly from <code>BENCHMARKS.md</code> in the repository.
			Measured on real-world Stripe (6.4–11.1 MB), GitHub REST (9.4 MB), Kubernetes (4.4 MB), and
			Petstore specifications.
		</p>
	</div>

	{#if benchmarks.suites.length > 0}
		<div class="viz-panel">
			<div class="suite-tabs" role="tablist" aria-label="Benchmark suites">
				{#each benchmarks.suites as suite, i}
					<button
						type="button"
						role="tab"
						aria-selected={i === activeSuite}
						class="s-tab"
						class:active={i === activeSuite}
						onclick={() => (activeSuite = i)}
					>
						{suite.title}
					</button>
				{/each}
			</div>

			{#if current}
				<div class="bars">
					{#each current.rows as row}
						{@const pct = row.ms ? Math.max(2, Math.round((row.ms / maxMs) * 100)) : 5}
						<div class="bar-row">
							<div class="bar-top">
								<code class="bar-name">{row.name}</code>
								<span class="bar-val tabular">{row.median}</span>
							</div>
							<div class="track">
								<div class="fill" style={`width: ${pct}%`}></div>
							</div>
							{#if row.note && row.note !== '—'}
								<div class="note">{row.note}</div>
							{/if}
						</div>
					{/each}
				</div>
			{/if}
		</div>
	{/if}

	<div class="prose full-report">
		{@html benchmarks.html}
	</div>
</section>

<style>
	.page {
		padding-top: 38px;
		padding-bottom: 56px;
	}

	.head {
		max-width: 780px;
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

	.viz-panel {
		border: 1px solid var(--border-strong);
		border-radius: 12px;
		background: var(--bg-elev);
		overflow: hidden;
		margin-bottom: 42px;
	}

	.suite-tabs {
		display: flex;
		flex-wrap: wrap;
		gap: 4px;
		padding: 10px 12px 0;
		background: var(--bg-subtle);
		border-bottom: 1px solid var(--border);
	}

	.s-tab {
		padding: 7px 12px;
		border: none;
		border-bottom: 2px solid transparent;
		background: transparent;
		color: var(--ink-muted);
		font-size: 0.8rem;
		font-weight: 600;
		cursor: pointer;
	}

	.s-tab.active {
		color: var(--accent);
		border-bottom-color: var(--accent);
	}

	.bars {
		padding: 20px;
		display: flex;
		flex-direction: column;
		gap: 14px;
	}

	.bar-top {
		display: flex;
		justify-content: space-between;
		gap: 12px;
		margin-bottom: 6px;
		flex-wrap: wrap;
	}

	.bar-name {
		font-size: 0.82rem;
		color: var(--ink);
	}

	.bar-val {
		font-family: var(--font-mono);
		font-size: 0.82rem;
		font-weight: 700;
		color: var(--accent);
	}

	.track {
		height: 9px;
		border-radius: 999px;
		background: var(--bg-subtle);
		overflow: hidden;
	}

	.fill {
		height: 100%;
		border-radius: 999px;
		background: linear-gradient(90deg, var(--ok), var(--accent));
	}

	.note {
		margin-top: 4px;
		font-size: 0.76rem;
		color: var(--ink-dim);
	}

	.full-report {
		max-width: 900px;
	}
</style>
