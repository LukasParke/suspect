<script lang="ts">
	import { browser } from '$app/environment';
	import { page } from '$app/stores';
	import { cliData } from '$lib/data';

	let search = $state('');
	let selectedGroup = $state('All');
	let expanded = $state<string | null>('suspect test run');
	let copied = $state<string | null>(null);

	$effect(() => {
		if (!browser) return;
		const q = $page.url.searchParams.get('q');
		if (q) search = q;
	});

	const leafCommands = cliData.commands.filter((c) => c.command !== 'suspect');
	const groups = ['All', ...Array.from(new Set(leafCommands.map((c) => c.group)))];

	const filtered = $derived.by(() => {
		const q = search.trim().toLowerCase();
		return leafCommands.filter((c) => {
			if (selectedGroup !== 'All' && c.group !== selectedGroup) return false;
			if (!q) return true;
			return (
				c.command.toLowerCase().includes(q) ||
				c.description.toLowerCase().includes(q) ||
				c.usage.toLowerCase().includes(q) ||
				c.options.some(
					(o) => o.flag.toLowerCase().includes(q) || o.description.toLowerCase().includes(q)
				)
			);
		});
	});

	function copyUsage(cmd: string, usage: string) {
		navigator.clipboard?.writeText(usage);
		copied = cmd;
		setTimeout(() => {
			if (copied === cmd) copied = null;
		}, 1300);
	}
</script>

<svelte:head>
	<title>CLI Reference ({leafCommands.length} commands) — suspect.dev</title>
	<meta
		name="description"
		content="Interactive command reference for every suspect CLI subcommand, flag, and exit code."
	/>
	<link rel="canonical" href="https://suspect.dev/cli" />
</svelte:head>

<section class="container page">
	<div class="head">
		<span class="badge badge-ok">{leafCommands.length} subcommands · synced from clap tree</span>
		<h1>CLI Command Explorer</h1>
		<p>
			Uniform exit codes across every command: <code>0</code> clean, <code>1</code> findings or
			failed checks, <code>2</code> usage or environment error, <code>130</code> interrupted.
			Browse full <a href="/docs/reference/cli">generated CLI reference</a>.
		</p>
	</div>

	<div class="controls">
		<input
			type="search"
			bind:value={search}
			placeholder="Search commands, flags, or descriptions (e.g. arazzo, --coverage, --enforce, sdk)…"
			class="search-input"
			aria-label="Search CLI commands"
		/>
		<div class="chips">
			{#each groups as g}
				<button
					type="button"
					class="chip"
					class:active={selectedGroup === g}
					onclick={() => (selectedGroup = g)}
				>
					{g}
				</button>
			{/each}
		</div>
	</div>

	<div class="count-row tabular">
		Showing <strong>{filtered.length}</strong> of {leafCommands.length} commands
	</div>

	<div class="cmd-list">
		{#each filtered as cmd (cmd.command)}
			{@const isOpen = expanded === cmd.command}
			<div class="cmd-card" class:open={isOpen}>
				<button
					type="button"
					class="cmd-head"
					aria-expanded={isOpen}
					onclick={() => (expanded = isOpen ? null : cmd.command)}
				>
					<div class="cmd-id">
						<code class="cmd-name">{cmd.command}</code>
						<span class="badge">{cmd.group}</span>
						{#if cmd.isGroupRoot}
							<span class="badge badge-info">group</span>
						{/if}
					</div>
					<div class="cmd-desc">{cmd.description}</div>
					<span class="chev">{isOpen ? '▾' : '▸'}</span>
				</button>

				{#if isOpen}
					<div class="cmd-body">
						<div class="usage-bar">
							<code>$ {cmd.usage}</code>
							<button type="button" onclick={() => copyUsage(cmd.command, cmd.usage)}>
								{copied === cmd.command ? 'Copied' : 'Copy usage'}
							</button>
						</div>

						{#if cmd.exit}
							<div class="exit-box">
								<span class="badge badge-accent">Exit codes: {cmd.exit.statuses}</span>
								<span>{cmd.exit.meaning}</span>
							</div>
						{/if}

						{#if cmd.options.length > 0}
							<div class="opts-wrap">
								<table>
									<thead>
										<tr>
											<th>Flag</th>
											<th>Description</th>
										</tr>
									</thead>
									<tbody>
										{#each cmd.options as opt}
											<tr>
												<td><code>{opt.flag}</code></td>
												<td>{opt.description}</td>
											</tr>
										{/each}
									</tbody>
								</table>
							</div>
						{/if}

						<details class="raw-help">
							<summary>Full <code>--help</code> output</summary>
							<pre><code>{cmd.help}</code></pre>
						</details>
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
		margin-bottom: 24px;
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
		margin-bottom: 16px;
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

	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}

	.chip {
		padding: 4px 11px;
		border-radius: 999px;
		border: 1px solid var(--border);
		background: var(--bg-subtle);
		color: var(--ink-muted);
		font-size: 0.77rem;
		font-weight: 600;
		cursor: pointer;
	}

	.chip.active {
		background: var(--accent-soft);
		border-color: var(--accent-border);
		color: var(--accent);
	}

	.count-row {
		margin-bottom: 12px;
		font-size: 0.84rem;
		color: var(--ink-muted);
	}

	.cmd-list {
		display: flex;
		flex-direction: column;
		gap: 8px;
	}

	.cmd-card {
		border: 1px solid var(--border);
		border-radius: 10px;
		background: var(--bg-elev);
		overflow: hidden;
	}

	.cmd-card.open {
		border-color: var(--accent-border);
	}

	.cmd-head {
		width: 100%;
		display: grid;
		grid-template-columns: minmax(250px, 0.95fr) minmax(0, 1.5fr) 22px;
		gap: 12px;
		align-items: center;
		text-align: left;
		padding: 12px 16px;
		border: none;
		background: transparent;
		color: var(--ink);
		cursor: pointer;
	}

	.cmd-head:hover {
		background: var(--bg-subtle);
	}

	.cmd-id {
		display: flex;
		align-items: center;
		gap: 8px;
		flex-wrap: wrap;
	}

	.cmd-name {
		font-weight: 700;
		font-size: 0.87rem;
		color: var(--accent);
	}

	.cmd-desc {
		font-size: 0.85rem;
		color: var(--ink-muted);
	}

	.chev {
		color: var(--ink-dim);
		text-align: right;
	}

	.cmd-body {
		padding: 14px 16px 16px;
		border-top: 1px solid var(--border);
		background: var(--bg);
		display: flex;
		flex-direction: column;
		gap: 12px;
	}

	.usage-bar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 10px;
		padding: 10px 12px;
		border-radius: 8px;
		border: 1px solid var(--border);
		background: var(--bg-code);
		overflow-x: auto;
	}

	.usage-bar code {
		font-size: 0.8rem;
		white-space: nowrap;
	}

	.usage-bar button {
		flex-shrink: 0;
		border: 1px solid var(--border-strong);
		background: var(--bg-elev);
		color: var(--ink-muted);
		font-family: var(--font-mono);
		font-size: 0.72rem;
		padding: 3px 9px;
		border-radius: 4px;
		cursor: pointer;
	}

	.exit-box {
		display: flex;
		align-items: center;
		gap: 10px;
		flex-wrap: wrap;
		font-size: 0.84rem;
		color: var(--ink-muted);
	}

	.opts-wrap {
		border: 1px solid var(--border);
		border-radius: 8px;
		overflow-x: auto;
		background: var(--bg-elev);
	}

	.opts-wrap table {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.83rem;
	}

	.opts-wrap th,
	.opts-wrap td {
		padding: 8px 12px;
		text-align: left;
		border-bottom: 1px solid var(--border);
		vertical-align: top;
	}

	.opts-wrap thead th {
		background: var(--bg-subtle);
		font-size: 0.74rem;
		text-transform: uppercase;
		color: var(--ink-dim);
	}

	.opts-wrap tbody tr:last-child td {
		border-bottom: none;
	}

	.opts-wrap td:first-child code {
		color: var(--ink);
		white-space: nowrap;
	}

	.raw-help summary {
		cursor: pointer;
		font-size: 0.82rem;
		color: var(--ink-muted);
	}

	.raw-help pre {
		margin: 8px 0 0;
		padding: 12px;
		border-radius: 8px;
		border: 1px solid var(--border);
		background: var(--bg-code);
		font-size: 0.77rem;
		overflow-x: auto;
	}

	@media (max-width: 780px) {
		.cmd-head {
			grid-template-columns: 1fr 20px;
		}
		.cmd-desc {
			grid-column: 1 / -1;
		}
	}
</style>
