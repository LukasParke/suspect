<script lang="ts">
	import { page } from '$app/stores';
	import { docHref, docsMeta } from '$lib/data';

	let { children } = $props();
	let drawerOpen = $state(false);
	let collapsed = $state<Record<string, boolean>>({ adr: true });

	function toggle(id: string) {
		collapsed[id] = !collapsed[id];
	}
</script>

<div class="container docs-shell">
	<button
		type="button"
		class="mobile-docs-btn"
		onclick={() => (drawerOpen = !drawerOpen)}
		aria-expanded={drawerOpen}
	>
		{drawerOpen ? 'Close navigation' : 'Docs navigation'}
	</button>

	<aside class="sidebar" class:open={drawerOpen} aria-label="Documentation">
		<div class="sidebar-inner">
			<a
				href="/docs"
				class="side-home"
				class:active={$page.url.pathname === '/docs'}
				onclick={() => (drawerOpen = false)}
			>
				Documentation Home
			</a>

			{#each docsMeta.sidebar as sec}
				<div class="side-group">
					<button type="button" class="side-head" onclick={() => toggle(sec.id)}>
						<span>{sec.label}</span>
						<span class="count">{sec.items.length} {collapsed[sec.id] ? '▸' : '▾'}</span>
					</button>
					{#if !collapsed[sec.id]}
						<div class="side-items">
							{#each sec.items as item}
								{@const href = docHref(item.slug)}
								<a
									{href}
									class="side-link"
									class:nested={item.isNested}
									class:active={$page.url.pathname === href}
									onclick={() => (drawerOpen = false)}
								>
									{item.title}
								</a>
							{/each}
						</div>
					{/if}
				</div>
			{/each}
		</div>
	</aside>

	<div class="docs-content">
		{@render children()}
	</div>
</div>

<style>
	.docs-shell {
		display: grid;
		grid-template-columns: 270px minmax(0, 1fr);
		gap: 36px;
		padding-top: 28px;
		padding-bottom: 48px;
		align-items: start;
	}

	.mobile-docs-btn {
		display: none;
		width: 100%;
		padding: 10px 14px;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border-strong);
		background: var(--bg-elev);
		color: var(--ink);
		font-weight: 600;
		font-size: 0.88rem;
		cursor: pointer;
	}

	.sidebar {
		position: sticky;
		top: calc(var(--header-h) + 20px);
		max-height: calc(100dvh - var(--header-h) - 36px);
		overflow-y: auto;
		padding-right: 12px;
		border-right: 1px solid var(--border);
	}

	.sidebar-inner {
		display: flex;
		flex-direction: column;
		gap: 14px;
	}

	.side-home {
		display: block;
		padding: 8px 10px;
		border-radius: var(--radius-sm);
		font-weight: 700;
		font-size: 0.88rem;
		color: var(--ink);
	}

	.side-home.active,
	.side-link.active {
		background: var(--accent-soft);
		color: var(--accent);
		font-weight: 600;
	}

	.side-group {
		display: flex;
		flex-direction: column;
		gap: 4px;
	}

	.side-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		width: 100%;
		padding: 6px 8px;
		border: none;
		background: transparent;
		color: var(--ink-dim);
		font-family: var(--font-mono);
		font-size: 0.72rem;
		font-weight: 700;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		cursor: pointer;
	}

	.side-head:hover {
		color: var(--ink);
	}

	.count {
		font-weight: 500;
	}

	.side-items {
		display: flex;
		flex-direction: column;
		gap: 2px;
	}

	.side-link {
		display: block;
		padding: 5px 10px;
		border-radius: var(--radius-sm);
		font-size: 0.83rem;
		color: var(--ink-muted);
		line-height: 1.35;
	}

	.side-link.nested {
		padding-left: 22px;
		font-size: 0.79rem;
	}

	.side-link:hover {
		background: var(--bg-subtle);
		color: var(--ink);
		text-decoration: none;
	}

	.docs-content {
		min-width: 0;
	}

	@media (max-width: 960px) {
		.docs-shell {
			grid-template-columns: 1fr;
			gap: 18px;
		}
		.mobile-docs-btn {
			display: block;
		}
		.sidebar {
			display: none;
			position: static;
			max-height: none;
			border-right: none;
			border: 1px solid var(--border);
			border-radius: var(--radius);
			padding: 14px;
			background: var(--bg-elev);
		}
		.sidebar.open {
			display: block;
		}
	}
</style>
