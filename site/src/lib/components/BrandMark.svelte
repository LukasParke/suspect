<script lang="ts">
	let { size = 26 }: { size?: number } = $props();
</script>

<svg
	width={size}
	height={size}
	viewBox="0 0 64 64"
	fill="none"
	aria-hidden="true"
	class="brand-svg"
>
	<rect width="64" height="64" rx="14" fill="var(--bg-subtle)" stroke="var(--border-strong)" stroke-width="2" />
	<path
		d="M18 22L32 14L46 22V38L32 46L18 38V22Z"
		stroke="var(--accent)"
		stroke-width="3.2"
		stroke-linejoin="round"
	/>
	<path
		d="M32 14V46M18 22L46 38M46 22L18 38"
		stroke="var(--accent)"
		stroke-opacity="0.28"
		stroke-width="1.6"
	/>
	<circle cx="32" cy="30" r="5.5" fill="var(--accent)" />
	<circle cx="32" cy="30" r="2.2" fill="var(--bg)" />
	<path d="M41 44L50 53" stroke="var(--ok)" stroke-width="4" stroke-linecap="round" />
</svg>

<style>
	.brand-svg {
		display: block;
		flex-shrink: 0;
	}
</style>
