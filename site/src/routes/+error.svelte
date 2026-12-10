<script lang="ts">
	import { page } from '$app/stores';
</script>

<svelte:head>
	<title>{$page.status} — suspect.dev</title>
</svelte:head>

<section class="container err-wrap">
	<span class="badge badge-err">{$page.status}</span>
	<h1>Page not found</h1>
	<p>
		The route <code>{$page.url.pathname}</code> does not exist on <code>suspect.dev</code>.
		Press <code>⌘K</code> to search across all docs, diagnostic codes, and CLI commands.
	</p>
	<div class="actions">
		<a href="/" class="btn btn-primary">Go home</a>
		<a href="/docs" class="btn">Browse docs</a>
		<a href="/cli" class="btn">CLI reference</a>
	</div>
</section>

<style>
	.err-wrap {
		padding: 96px 20px;
		max-width: 620px;
	}
	h1 {
		font-size: 2.2rem;
		font-weight: 800;
		letter-spacing: -0.03em;
		margin: 14px 0 12px;
	}
	p {
		color: var(--ink-muted);
		margin: 0 0 24px;
	}
	.actions {
		display: flex;
		gap: 10px;
		flex-wrap: wrap;
	}
</style>
