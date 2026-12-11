<script lang="ts">
	import '../app.css';
	import { onMount } from 'svelte';
	import Header from '$lib/components/Header.svelte';
	import Footer from '$lib/components/Footer.svelte';
	import SearchModal from '$lib/components/SearchModal.svelte';

	let { children } = $props();
	let searchOpen = $state(false);
	let theme = $state<'dark' | 'light'>('dark');

	onMount(() => {
		const attr = document.documentElement.getAttribute('data-theme');
		theme = attr === 'light' ? 'light' : 'dark';

		const onKey = (e: KeyboardEvent) => {
			if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
				e.preventDefault();
				searchOpen = !searchOpen;
			} else if (
				e.key === '/' &&
				!searchOpen &&
				!(document.activeElement instanceof HTMLInputElement) &&
				!(document.activeElement instanceof HTMLTextAreaElement)
			) {
				e.preventDefault();
				searchOpen = true;
			}
		};

		const onClick = (e: MouseEvent) => {
			const target = e.target as HTMLElement | null;
			const btn = target?.closest<HTMLButtonElement>('button.code-copy[data-copy-b64]');
			if (!btn) return;
			const b64 = btn.getAttribute('data-copy-b64');
			if (!b64) return;
			try {
				const bytes = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
				const text = new TextDecoder().decode(bytes);
				navigator.clipboard?.writeText(text);
				const prev = btn.textContent;
				btn.textContent = 'Copied';
				setTimeout(() => {
					btn.textContent = prev || 'Copy';
				}, 1300);
			} catch {
				// ignore clipboard failures
			}
		};

		window.addEventListener('keydown', onKey);
		document.addEventListener('click', onClick);
		return () => {
			window.removeEventListener('keydown', onKey);
			document.removeEventListener('click', onClick);
		};
	});

	function toggleTheme() {
		theme = theme === 'dark' ? 'light' : 'dark';
		document.documentElement.setAttribute('data-theme', theme);
		try {
			localStorage.setItem('suspect-theme', theme);
		} catch {
			// ignore storage errors
		}
	}
</script>

<svelte:head>
	<meta property="og:site_name" content="suspect.dev" />
	<meta property="og:image" content="https://suspect.dev/og-card.svg" />
	<meta name="twitter:card" content="summary_large_image" />
</svelte:head>

<Header onOpenSearch={() => (searchOpen = true)} {theme} onToggleTheme={toggleTheme} />
<main class="main-wrap">
	{@render children()}
</main>
<Footer />
<SearchModal bind:open={searchOpen} />

<style>
	.main-wrap {
		min-height: calc(100dvh - var(--header-h) - 240px);
	}
</style>
