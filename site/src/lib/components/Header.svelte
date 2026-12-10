<script lang="ts">
	import { page } from '$app/stores';
	import BrandMark from './BrandMark.svelte';

	let {
		onOpenSearch,
		theme,
		onToggleTheme
	}: {
		onOpenSearch: () => void;
		theme: 'dark' | 'light';
		onToggleTheme: () => void;
	} = $props();

	let mobileOpen = $state(false);

	const nav = [
		{ href: '/docs', label: 'Docs', match: (p: string) => p.startsWith('/docs') },
		{ href: '/playground', label: 'Playground', match: (p: string) => p === '/playground' },
		{ href: '/diagnostics', label: 'Diagnostics', match: (p: string) => p === '/diagnostics' },
		{ href: '/cli', label: 'CLI', match: (p: string) => p === '/cli' },
		{ href: '/sdks', label: 'SDKs', match: (p: string) => p === '/sdks' },
		{ href: '/benchmarks', label: 'Benchmarks', match: (p: string) => p === '/benchmarks' }
	];
</script>

<header class="topbar">
	<div class="container topbar-inner">
		<div class="left">
			<a href="/" class="brand" onclick={() => (mobileOpen = false)}>
				<BrandMark size={28} />
				<span class="brand-name">suspect</span>
				<span class="brand-tag">.dev</span>
			</a>

			<nav class="nav-desktop" aria-label="Primary">
				{#each nav as item}
					<a
						href={item.href}
						class="nav-link"
						class:active={item.match($page.url.pathname)}
					>
						{item.label}
					</a>
				{/each}
			</nav>
		</div>

		<div class="right">
			<button type="button" class="search-trigger" onclick={onOpenSearch} aria-label="Search docs">
				<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2">
					<circle cx="11" cy="11" r="7" />
					<path d="M21 21l-4.35-4.35" stroke-linecap="round" />
				</svg>
				<span class="search-label">Search docs, codes, CLI…</span>
				<kbd>⌘K</kbd>
			</button>

			<button
				type="button"
				class="icon-btn"
				onclick={onToggleTheme}
				aria-label={theme === 'dark' ? 'Switch to light mode' : 'Switch to dark mode'}
				title={theme === 'dark' ? 'Light mode' : 'Dark mode'}
			>
				{#if theme === 'dark'}
					<svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
						<circle cx="12" cy="12" r="4" />
						<path d="M12 2v2m0 16v2M4.93 4.93l1.41 1.41m11.32 11.32l1.41 1.41M2 12h2m16 0h2M4.93 19.07l1.41-1.41m11.32-11.32l1.41-1.41" stroke-linecap="round" />
					</svg>
				{:else}
					<svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
						<path d="M21 12.79A9 9 0 1 1 11.21 3a7 7 0 0 0 9.79 9.79z" />
					</svg>
				{/if}
			</button>

			<a
				href="https://github.com/LukasParke/suspect"
				target="_blank"
				rel="noopener noreferrer"
				class="icon-btn"
				aria-label="GitHub repository"
				title="GitHub"
			>
				<svg width="17" height="17" viewBox="0 0 24 24" fill="currentColor">
					<path d="M12 2C6.48 2 2 6.58 2 12.26c0 4.53 2.87 8.37 6.84 9.73.5.09.68-.22.68-.49 0-.24-.01-.88-.01-1.72-2.78.62-3.37-1.37-3.37-1.37-.45-1.18-1.11-1.5-1.11-1.5-.91-.64.07-.63.07-.63 1 .07 1.53 1.05 1.53 1.05.9 1.57 2.36 1.12 2.94.85.09-.67.35-1.12.64-1.38-2.22-.26-4.56-1.14-4.56-5.08 0-1.12.39-2.04 1.03-2.76-.1-.26-.45-1.31.1-2.73 0 0 .84-.28 2.75 1.05A9.3 9.3 0 0 1 12 6.84c.85 0 1.71.12 2.51.35 1.91-1.33 2.75-1.05 2.75-1.05.55 1.42.2 2.47.1 2.73.64.72 1.03 1.64 1.03 2.76 0 3.95-2.34 4.82-4.57 5.07.36.32.68.94.68 1.9 0 1.37-.01 2.48-.01 2.82 0 .27.18.59.69.49A10.27 10.27 0 0 0 22 12.26C22 6.58 17.52 2 12 2z" />
				</svg>
			</a>

			<button
				type="button"
				class="icon-btn mobile-toggle"
				onclick={() => (mobileOpen = !mobileOpen)}
				aria-label="Toggle menu"
				aria-expanded={mobileOpen}
			>
				<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2">
					{#if mobileOpen}
						<path d="M6 6l12 12M18 6L6 18" stroke-linecap="round" />
					{:else}
						<path d="M4 7h16M4 12h16M4 17h16" stroke-linecap="round" />
					{/if}
				</svg>
			</button>
		</div>
	</div>

	{#if mobileOpen}
		<nav class="mobile-drawer" aria-label="Mobile Navigation">
			{#each nav as item}
				<a
					href={item.href}
					class="mobile-link"
					class:active={item.match($page.url.pathname)}
					onclick={() => (mobileOpen = false)}
				>
					{item.label}
				</a>
			{/each}
			<a href="/changelog" class="mobile-link" onclick={() => (mobileOpen = false)}>Changelog</a>
		</nav>
	{/if}
</header>

<style>
	.topbar {
		position: sticky;
		top: 0;
		z-index: 50;
		height: var(--header-h);
		background: color-mix(in srgb, var(--bg) 86%, transparent);
		backdrop-filter: blur(12px);
		border-bottom: 1px solid var(--border);
	}

	.topbar-inner {
		height: 100%;
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 16px;
	}

	.left {
		display: flex;
		align-items: center;
		gap: 28px;
		min-width: 0;
	}

	.brand {
		display: inline-flex;
		align-items: center;
		gap: 9px;
		color: var(--ink);
		text-decoration: none;
		font-weight: 800;
		font-size: 1.05rem;
		letter-spacing: -0.03em;
	}

	.brand:hover {
		text-decoration: none;
	}

	.brand-tag {
		font-family: var(--font-mono);
		color: var(--accent);
		font-weight: 600;
		margin-left: -6px;
		font-size: 0.92rem;
	}

	.nav-desktop {
		display: flex;
		align-items: center;
		gap: 4px;
	}

	.nav-link {
		padding: 6px 10px;
		border-radius: var(--radius-sm);
		font-size: 0.87rem;
		font-weight: 500;
		color: var(--ink-muted);
		text-decoration: none;
		transition: color 120ms ease, background 120ms ease;
	}

	.nav-link:hover {
		color: var(--ink);
		background: var(--bg-subtle);
		text-decoration: none;
	}

	.nav-link.active {
		color: var(--ink);
		background: var(--bg-subtle);
		font-weight: 600;
	}

	.right {
		display: flex;
		align-items: center;
		gap: 8px;
	}

	.search-trigger {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		padding: 6px 10px;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border-strong);
		background: var(--bg-elev);
		color: var(--ink-muted);
		font-size: 0.82rem;
		cursor: pointer;
		transition: border-color 120ms ease, color 120ms ease;
	}

	.search-trigger:hover {
		border-color: var(--accent);
		color: var(--ink);
	}

	.search-trigger kbd {
		font-size: 0.72rem;
		padding: 1px 5px;
		border-radius: 4px;
		border: 1px solid var(--border);
		background: var(--bg-subtle);
		color: var(--ink-dim);
	}

	.icon-btn {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: 34px;
		height: 34px;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border);
		background: var(--bg-elev);
		color: var(--ink-muted);
		cursor: pointer;
		transition: border-color 120ms ease, color 120ms ease;
	}

	.icon-btn:hover {
		border-color: var(--accent);
		color: var(--ink);
	}

	.mobile-toggle {
		display: none;
	}

	.mobile-drawer {
		display: none;
		flex-direction: column;
		padding: 12px 20px 18px;
		background: var(--bg-elev);
		border-bottom: 1px solid var(--border);
		gap: 4px;
	}

	.mobile-link {
		padding: 10px 12px;
		border-radius: var(--radius-sm);
		color: var(--ink-muted);
		font-weight: 500;
	}

	.mobile-link.active {
		color: var(--ink);
		background: var(--bg-subtle);
	}

	@media (max-width: 960px) {
		.nav-desktop {
			display: none;
		}
		.search-label {
			display: none;
		}
		.mobile-toggle {
			display: inline-flex;
		}
		.mobile-drawer {
			display: flex;
		}
	}
</style>
