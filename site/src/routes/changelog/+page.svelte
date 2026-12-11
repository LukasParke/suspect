<script lang="ts">
	import type { PageData } from './$types';

	let { data }: { data: PageData } = $props();
	const changelog = $derived(data.changelog);
</script>

<svelte:head>
	<title>Changelog — suspect.dev</title>
	<meta name="description" content="Release history and notable changes for suspect." />
	<link rel="canonical" href="https://suspect.dev/changelog" />
</svelte:head>

<section class="container page">
	<div class="prose wrap">
		{@html changelog.html}
	</div>
</section>

<style>
	.page {
		padding-top: 38px;
		padding-bottom: 56px;
	}
	.wrap {
		max-width: 820px;
	}
</style>
