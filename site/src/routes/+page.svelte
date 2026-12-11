<script lang="ts">
	import ArchitectureDiagram from '$lib/components/ArchitectureDiagram.svelte';
	import TerminalDemo from '$lib/components/TerminalDemo.svelte';
	import { cliData, diagnostics, docsMeta, sdkMatrix } from '$lib/data';

	const installers = [
		{
			id: 'cargo',
			label: 'Cargo (source)',
			cmd: 'cargo install --locked --git https://github.com/LukasParke/suspect suspect-cli'
		},
		{
			id: 'curl',
			label: 'macOS / Linux',
			cmd: "curl --proto '=https' --tlsv1.2 -LsSf https://github.com/LukasParke/suspect/releases/latest/download/suspect-cli-installer.sh | sh"
		},
		{
			id: 'brew',
			label: 'Homebrew',
			cmd: 'brew install LukasParke/tap/suspect'
		},
		{
			id: 'gha',
			label: 'GitHub Action',
			cmd: 'uses: LukasParke/suspect/.github/actions/suspect@v0.1.0'
		},
		{
			id: 'ps',
			label: 'Windows',
			cmd: 'powershell -ExecutionPolicy Bypass -c "irm https://github.com/LukasParke/suspect/releases/latest/download/suspect-cli-installer.ps1 | iex"'
		}
	];

	const lspShots = [
		{ id: 'diagnostics', label: 'Diagnostics', img: '/images/lsp-diagnostics.png', caption: 'Live semantic, $ref, Arazzo, and Spectral lint diagnostics as you type.' },
		{ id: 'hover', label: 'Hover', img: '/images/lsp-hover.png', caption: 'Resolved schema previews and documentation across multi-file $refs.' },
		{ id: 'goto_def', label: 'Go-to-Def', img: '/images/lsp-goto_def.png', caption: 'Instant jump across local and cross-file $ref edges and Arazzo operationIds.' },
		{ id: 'completion', label: 'Completion', img: '/images/lsp-completion.png', caption: 'Context-aware OpenAPI 3.x and Arazzo keyword, $ref, and expression completions.' },
		{ id: 'inlay_hints', label: 'Inlay Hints', img: '/images/lsp-inlay_hints.png', caption: 'Inline resolved $ref target names and property types.' },
		{ id: 'code_actions', label: 'Code Actions', img: '/images/lsp-code_actions.png', caption: 'Quick fixes and inline suppression actions right on the diagnostic span.' }
	];

	const benchPreview = [
		{ label: 'Incremental 1 KB edit (Stripe 6.4 MB)', value: '1.5 ms', pct: 3, tone: 'ok' },
		{ label: 'Petstore full validation + lint', value: '1.4 ms', pct: 3, tone: 'ok' },
		{ label: 'All 1,440 Stripe schemas compiled', value: '120.4 ms', pct: 22, tone: 'accent' },
		{ label: 'Kubernetes Swagger 2.0 parse (4.4 MB)', value: '181.6 ms', pct: 33, tone: 'info' },
		{ label: 'Stripe OpenAPI 3.0 parse (6.4 MB)', value: '343.3 ms', pct: 63, tone: 'info' },
		{ label: 'GitHub REST OpenAPI 3.1 parse (9.4 MB)', value: '548.0 ms', pct: 100, tone: 'warn' }
	];

	let installId = $state('cargo');
	let copiedInstall = $state(false);
	let activeShotId = $state('diagnostics');
	let activeSdkIdx = $state(0);

	const activeInstall = $derived(installers.find((i) => i.id === installId) ?? installers[0]);
	const activeShot = $derived(lspShots.find((s) => s.id === activeShotId) ?? lspShots[0]);
	const activeSdk = $derived(sdkMatrix.nativeProfiles[activeSdkIdx] ?? sdkMatrix.nativeProfiles[0]);

	function copyInstall() {
		navigator.clipboard?.writeText(activeInstall.cmd);
		copiedInstall = true;
		setTimeout(() => (copiedInstall = false), 1400);
	}
</script>

<svelte:head>
	<title>suspect — All-in-One OpenAPI, Arazzo & Overlay Platform</title>
	<meta
		name="description"
		content="High-performance Rust toolkit for OpenAPI 3.0–3.2, Swagger 2.0, Arazzo 1.0/1.1, and Overlay 1.0/1.1: contract testing, fuzzing, linting, validation, mock/replay gateway, LSP, and 12-language SDK generation."
	/>
	<link rel="canonical" href="https://suspect.dev/" />
</svelte:head>

<section class="hero">
	<div class="container hero-grid">
		<div class="hero-copy">
			<div class="eyebrow">
				<span class="badge badge-accent">Rust · OpenAPI 3.0–3.2 · Arazzo 1.0/1.1 · Overlay 1.0/1.1</span>
			</div>
			<h1>
				One engine to <span class="hl">validate, test, mock, and generate</span> your entire API contract.
			</h1>
			<p class="lead">
				<code>suspect</code> parses OpenAPI, Swagger, Arazzo, and Overlay once into a lossless CST and
				shared contract runtime — powering 1.5ms editor diagnostics, strict Arazzo contract &amp; load
				tests, 12-kind fuzzing, a stateful mock/replay gateway, and 12 native SDK languages from a
				single binary.
			</p>

			<div class="cta-row">
				<a href="/docs/guide/contract-testing" class="btn btn-primary">Start Contract Testing →</a>
				<a href="/playground" class="btn">Interactive Playground</a>
				<a href="/docs" class="btn">Read the Docs</a>
			</div>

			<div class="install-box">
				<div class="install-tabs" role="tablist" aria-label="Install methods">
					{#each installers as inst}
						<button
							type="button"
							role="tab"
							aria-selected={inst.id === activeInstall.id}
							class="inst-tab"
							class:active={inst.id === activeInstall.id}
							onclick={() => (installId = inst.id)}
						>
							{inst.label}
						</button>
					{/each}
				</div>
				<div class="install-cmd">
					<code>$ {activeInstall.cmd}</code>
					<button type="button" class="copy-small" onclick={copyInstall}>
						{copiedInstall ? 'Copied' : 'Copy'}
					</button>
				</div>
			</div>
		</div>

		<div class="hero-demo">
			<TerminalDemo />
		</div>
	</div>
</section>

<section class="telemetry">
	<div class="container telemetry-grid">
		<div class="stat">
			<span class="stat-val tabular">1.5 ms</span>
			<span class="stat-lbl">Incremental LSP edit on 6.4 MB Stripe</span>
		</div>
		<div class="stat">
			<span class="stat-val tabular">{diagnostics.length}</span>
			<span class="stat-lbl">Built-in diagnostic &amp; Spectral lint rules</span>
		</div>
		<div class="stat">
			<span class="stat-val tabular">{sdkMatrix.nativeProfiles.length}</span>
			<span class="stat-lbl">Native SDK languages + Terraform / CLI / MCP</span>
		</div>
		<div class="stat">
			<span class="stat-val tabular">{cliData.commands.length}</span>
			<span class="stat-lbl">Unified CLI commands · one <code>.suspect.yaml</code></span>
		</div>
		<div class="stat">
			<span class="stat-val tabular">{docsMeta.pages.length}</span>
			<span class="stat-lbl">Docs pages, specs &amp; 41 ADRs</span>
		</div>
	</div>
</section>

<section class="section">
	<div class="container">
		<div class="sec-head">
			<span class="sec-kicker">UNIFIED PLATFORM</span>
			<h2>Every stage of the OpenAPI &amp; Arazzo lifecycle, zero drift between tools</h2>
			<p>
				Most API stacks glue together five parsers that disagree on <code>$ref</code> cycles,
				OpenAPI 3.0 <code>nullable</code>, or <code>readOnly</code> requiredness. <code>suspect</code>
				runs one contract runtime across CLI, editor, test runner, fuzzer, gateway, and codegen.
			</p>
		</div>

		<div class="bento">
			<a href="/docs/guide/contract-testing" class="card">
				<div class="card-head">
					<span class="badge badge-ok">Arazzo 1.0 / 1.1</span>
					<span class="card-arrow">→</span>
				</div>
				<h3>Contract Testing &amp; Coverage Gates</h3>
				<p>
					Run Arazzo workflows live or offline from cassettes. Full sub-workflow calls,
					pre-retry <code>stepId</code>/<code>workflowId</code> hooks, <code>$url</code> &amp;
					<code>$request.*</code> expressions, <code>--check-requests</code>,
					<code>--strict-format</code>, and <code>--min-coverage</code> CI gates.
				</p>
			</a>

			<a href="/diagnostics" class="card">
				<div class="card-head">
					<span class="badge badge-warn">{diagnostics.length} Rules</span>
					<span class="card-arrow">→</span>
				</div>
				<h3>Validation &amp; Spectral Linting</h3>
				<p>
					Source-located semantic validation for OpenAPI 3.0–3.2, Swagger 2.0, Arazzo, and
					Overlay. Spectral-compatible rulesets, OWASP security checks, baselines, inline
					suppressions, SARIF/JUnit output, and Bun-powered TypeScript rules.
				</p>
			</a>

			<a href="/cli?q=arazzo" class="card">
				<div class="card-head">
					<span class="badge badge-accent">Zero Boilerplate</span>
					<span class="card-arrow">→</span>
				</div>
				<h3>Auto-Generated Arazzo &amp; 12-Kind Fuzzing</h3>
				<p>
					<code>suspect gen arazzo</code> turns OpenAPI Links and CRUD lifecycles into
					executable Arazzo 1.0.1 suites. <code>test fuzz</code> cycles 12 schema-aware
					mutants (boundaries, formats, enums, missing required, injection,
					<code>--negative-auth</code>) across path, query, header, cookie, and body.
				</p>
			</a>

			<a href="/docs/guide/gateway" class="card">
				<div class="card-head">
					<span class="badge badge-info">5 Modes</span>
					<span class="card-arrow">→</span>
				</div>
				<h3>Stateful Mock, Record &amp; Drift Gateway</h3>
				<p>
					One spec-driven HTTP gateway for stateful <code>mock --enforce</code>, validating
					reverse proxy, deterministic fault injection, redacted <code>.scj</code> cassette
					recording, HAR 1.2 export, traffic drift detection, and consumer-impact diffing.
				</p>
			</a>

			<a href="/sdks" class="card">
				<div class="card-head">
					<span class="badge badge-accent">12 Languages</span>
					<span class="card-arrow">→</span>
				</div>
				<h3>Native SDKs, Terraform, CLI &amp; MCP</h3>
				<p>
					Generate tree-shakeable native SDKs with checked codecs, exact decimals, owned
					validation programs, OAuth lifecycles, and ownership drift checks — plus Terraform
					providers, Go API CLIs, TypeScript MCP servers, and SvelteKit API docs.
				</p>
			</a>

			<a href="/docs/guide/load-testing" class="card">
				<div class="card-head">
					<span class="badge badge-ok">Phased VUs</span>
					<span class="card-arrow">→</span>
				</div>
				<h3>Arazzo Load Testing &amp; SLO Gates</h3>
				<p>
					Reuse the exact same Arazzo contract suites as weighted virtual-user load scenarios
					with arrival rates, think-time jitter, HdrHistogram latency percentiles, CSV feeders,
					and hard p95/p99 SLO gates.
				</p>
			</a>
		</div>
	</div>
</section>

<section class="section section-alt">
	<div class="container">
		<div class="sec-head">
			<span class="sec-kicker">ARCHITECTURE</span>
			<h2>Parse once, decide conformance in one place</h2>
			<p>
				Vendored tree-sitter grammars patched for 100k+-line YAML sit behind a fail-closed fast
				reader, feeding one shared contract runtime (<code>suspect-runtime</code>) so your editor,
				gateway, test runner, and fuzzer never disagree.
			</p>
		</div>
		<ArchitectureDiagram />
	</div>
</section>

<section class="section">
	<div class="container">
		<div class="sec-head">
			<span class="sec-kicker">CONTRACT TESTING LOOP</span>
			<h2>From bare OpenAPI spec to 100% verified CI gate in four commands</h2>
		</div>

		<div class="steps-grid">
			<div class="step-card">
				<span class="step-num">01</span>
				<h3>Synthesize Arazzo suite</h3>
				<p>Generate editable Arazzo 1.0.1 workflows from OpenAPI Links and CRUD resource graphs.</p>
				<code class="step-cmd">suspect gen arazzo api.yaml -o flows.arazzo.yaml</code>
			</div>
			<div class="step-card">
				<span class="step-num">02</span>
				<h3>Boot enforcing mock</h3>
				<p>Validate consumer requests and return schema-valid, stateful CRUD responses.</p>
				<code class="step-cmd">suspect traffic gateway api.yaml -p 8080 --mode mock --enforce</code>
			</div>
			<div class="step-card">
				<span class="step-num">03</span>
				<h3>Run with coverage gate</h3>
				<p>Enforce strict request &amp; response contracts, format assertions, and minimum coverage.</p>
				<code class="step-cmd">suspect test run flows.arazzo.yaml --check-requests --coverage --min-coverage 90</code>
			</div>
			<div class="step-card">
				<span class="step-num">04</span>
				<h3>Record &amp; diff impact</h3>
				<p>Capture redacted cassettes and prove candidate spec changes never break live consumers.</p>
				<code class="step-cmd">suspect diff impact old.yaml new.yaml rec.scj</code>
			</div>
		</div>
	</div>
</section>

<section class="section section-alt">
	<div class="container">
		<div class="sec-head">
			<span class="sec-kicker">MULTI-LANGUAGE CODEGEN</span>
			<h2>Twelve native SDK backends on one checked contract pipeline</h2>
			<p>
				Zero approximation: unsupported features fail admission with located diagnostics. Unused
				operations cost zero bytes.
			</p>
		</div>

		<div class="sdk-showcase">
			<div class="sdk-pills" role="tablist" aria-label="SDK languages">
				{#each sdkMatrix.nativeProfiles as sdk, i}
					<button
						type="button"
						role="tab"
						aria-selected={i === activeSdkIdx}
						class="sdk-pill"
						class:active={i === activeSdkIdx}
						onclick={() => (activeSdkIdx = i)}
					>
						{sdk.language}
					</button>
				{/each}
			</div>

			{#if activeSdk}
				<div class="sdk-detail">
					<div class="sdk-detail-top">
						<div>
							<h3>{activeSdk.language}</h3>
							<span class="badge badge-accent">{activeSdk.profile}</span>
						</div>
						<div class="sdk-links">
							<a href="/docs/sdk/{activeSdk.slug}" class="btn">Backend Notes</a>
							<a href="/sdks" class="btn btn-primary">Open SDK Matrix →</a>
						</div>
					</div>
					<div class="sdk-meta-grid">
						<div>
							<span class="meta-k">Packaging &amp; Docs</span>
							<p>{activeSdk.packaging}</p>
						</div>
						<div>
							<span class="meta-k">Verified Native Scope</span>
							<p>{activeSdk.verifiedScope}</p>
						</div>
					</div>
					<div class="sdk-cmd">
						<code>suspect gen sdk api.yaml --profile {activeSdk.profile} --package-name acme-api --package-version 1.0.0 -o generated/{activeSdk.slug}</code>
					</div>
				</div>
			{/if}
		</div>
	</div>
</section>

<section class="section">
	<div class="container split-2">
		<div>
			<span class="sec-kicker">EDITOR EXPERIENCE</span>
			<h2>First-class LSP for VS Code, Zed, Neovim, Helix &amp; Emacs</h2>
			<p class="sec-copy">
				<code>suspect lsp</code> shares the exact same <code>.suspect.yaml</code> configuration,
				<code>$ref</code> graph, and diagnostic registry as the CLI. Incremental tree-sitter
				reparsing keeps keystroke latency around 1.5 ms even on 6+ MB specifications.
			</p>

			<div class="shot-tabs">
				{#each lspShots as shot}
					<button
						type="button"
						class="shot-tab"
						class:active={shot.id === activeShot.id}
						onclick={() => (activeShotId = shot.id)}
					>
						{shot.label}
					</button>
				{/each}
			</div>
			<p class="shot-caption">{activeShot.caption}</p>
			<a href="/docs/guide/editors" class="btn">Editor Setup Guide →</a>
		</div>

		<div class="shot-frame">
			<img src={activeShot.img} alt={`suspect LSP ${activeShot.label} in VS Code`} />
		</div>
	</div>
</section>

<section class="section section-alt">
	<div class="container split-2">
		<div>
			<span class="sec-kicker">PERFORMANCE</span>
			<h2>Measured against Stripe, GitHub, and Kubernetes specs</h2>
			<p class="sec-copy">
				Zero-copy scalar views, arena-indexed CST nodes, lazy memoized <code>$ref</code>
				resolution, and a fail-closed fast YAML reader keep large real-world descriptions snappy in
				both CI and editors.
			</p>
			<a href="/benchmarks" class="btn btn-primary">Explore Full Benchmarks →</a>
		</div>

		<div class="bench-card">
			{#each benchPreview as row}
				<div class="bench-row">
					<div class="bench-top">
						<span class="bench-lbl">{row.label}</span>
						<span class="bench-val tabular">{row.value}</span>
					</div>
					<div class="bench-track">
						<div class="bench-fill {row.tone}" style="width: {row.pct}%"></div>
					</div>
				</div>
			{/each}
		</div>
	</div>
</section>

<style>
	.hero {
		padding: 56px 0 48px;
		background:
			radial-gradient(900px 380px at 15% -10%, var(--accent-soft), transparent 65%),
			var(--bg);
		border-bottom: 1px solid var(--border);
	}

	.hero-grid {
		display: grid;
		grid-template-columns: minmax(0, 1.05fr) minmax(0, 1.15fr);
		gap: 36px;
		align-items: center;
	}

	.hero-copy,
	.hero-demo {
		min-width: 0;
	}

	.eyebrow {
		margin-bottom: 16px;
	}

	.hero h1 {
		margin: 0 0 18px;
		font-size: clamp(2.1rem, 3.8vw, 3.1rem);
		font-weight: 800;
		line-height: 1.1;
		letter-spacing: -0.035em;
	}

	.hl {
		color: var(--accent);
	}

	.lead {
		margin: 0 0 24px;
		font-size: 1.02rem;
		color: var(--ink-muted);
		line-height: 1.65;
	}

	.cta-row {
		display: flex;
		flex-wrap: wrap;
		gap: 10px;
		margin-bottom: 24px;
	}

	.install-box {
		border: 1px solid var(--border-strong);
		border-radius: var(--radius);
		background: var(--bg-elev);
		overflow: hidden;
	}

	.install-tabs {
		display: flex;
		flex-wrap: wrap;
		gap: 2px;
		padding: 6px 8px 0;
		background: var(--bg-subtle);
		border-bottom: 1px solid var(--border);
	}

	.inst-tab {
		padding: 5px 9px;
		border: none;
		border-bottom: 2px solid transparent;
		background: transparent;
		color: var(--ink-muted);
		font-size: 0.74rem;
		font-weight: 600;
		cursor: pointer;
	}

	.inst-tab.active {
		color: var(--accent);
		border-bottom-color: var(--accent);
	}

	.install-cmd {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 10px;
		padding: 10px 12px;
		background: var(--bg-code);
	}

	.install-cmd code {
		font-size: 0.78rem;
		color: var(--ink);
		overflow-x: auto;
		white-space: nowrap;
	}

	.copy-small {
		flex-shrink: 0;
		font-family: var(--font-mono);
		font-size: 0.72rem;
		padding: 3px 9px;
		border-radius: 4px;
		border: 1px solid var(--border-strong);
		background: var(--bg-elev);
		color: var(--ink-muted);
		cursor: pointer;
	}

	.copy-small:hover {
		border-color: var(--accent);
		color: var(--ink);
	}

	.telemetry {
		background: var(--bg-elev);
		border-bottom: 1px solid var(--border);
		padding: 22px 0;
	}

	.telemetry-grid {
		display: grid;
		grid-template-columns: repeat(5, 1fr);
		gap: 18px;
	}

	.stat {
		display: flex;
		flex-direction: column;
		gap: 2px;
	}

	.stat-val {
		font-family: var(--font-mono);
		font-size: 1.35rem;
		font-weight: 800;
		color: var(--ink);
	}

	.stat-lbl {
		font-size: 0.78rem;
		color: var(--ink-muted);
		line-height: 1.35;
	}

	.section {
		padding: 68px 0;
	}

	.section-alt {
		background: var(--bg-elev);
		border-top: 1px solid var(--border);
		border-bottom: 1px solid var(--border);
	}

	.sec-head {
		max-width: 720px;
		margin-bottom: 32px;
	}

	.sec-kicker {
		display: inline-block;
		font-family: var(--font-mono);
		font-size: 0.74rem;
		font-weight: 700;
		letter-spacing: 0.08em;
		color: var(--accent);
		margin-bottom: 8px;
	}

	.sec-head h2,
	.split-2 h2 {
		margin: 0 0 12px;
		font-size: clamp(1.55rem, 2.7vw, 2.1rem);
		font-weight: 800;
		letter-spacing: -0.03em;
		line-height: 1.18;
	}

	.sec-head p,
	.sec-copy {
		margin: 0 0 20px;
		color: var(--ink-muted);
		font-size: 0.96rem;
	}

	.bento {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 16px;
	}

	.card {
		display: flex;
		flex-direction: column;
		padding: 20px;
		border-radius: 12px;
		border: 1px solid var(--border);
		background: var(--bg-elev);
		color: var(--ink);
		text-decoration: none;
		transition: border-color 140ms ease, transform 140ms ease;
	}

	.card:hover {
		border-color: var(--accent);
		transform: translateY(-2px);
		text-decoration: none;
	}

	.card-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		margin-bottom: 14px;
	}

	.card-arrow {
		color: var(--ink-dim);
		font-family: var(--font-mono);
	}

	.card h3 {
		margin: 0 0 8px;
		font-size: 1.05rem;
		font-weight: 700;
	}

	.card p {
		margin: 0;
		font-size: 0.87rem;
		color: var(--ink-muted);
		line-height: 1.55;
	}

	.steps-grid {
		display: grid;
		grid-template-columns: repeat(4, minmax(0, 1fr));
		gap: 16px;
	}

	.step-card {
		padding: 20px;
		border: 1px solid var(--border);
		border-radius: 12px;
		background: var(--bg-elev);
		display: flex;
		flex-direction: column;
		gap: 8px;
		min-width: 0;
	}

	.step-num {
		font-family: var(--font-mono);
		font-size: 0.78rem;
		font-weight: 700;
		color: var(--accent);
	}

	.step-card h3 {
		margin: 0;
		font-size: 1rem;
		font-weight: 700;
	}

	.step-card p {
		margin: 0;
		font-size: 0.84rem;
		color: var(--ink-muted);
		flex: 1;
	}

	.step-cmd {
		display: block;
		margin-top: 8px;
		padding: 9px 10px;
		border-radius: 6px;
		background: var(--bg-code);
		border: 1px solid var(--border);
		font-size: 0.73rem;
		color: var(--ink);
		overflow-x: auto;
	}

	.sdk-showcase {
		border: 1px solid var(--border);
		border-radius: 12px;
		background: var(--bg);
		overflow: hidden;
	}

	.sdk-pills {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
		padding: 12px 14px;
		border-bottom: 1px solid var(--border);
		background: var(--bg-subtle);
	}

	.sdk-pill {
		padding: 6px 12px;
		border-radius: 999px;
		border: 1px solid var(--border);
		background: var(--bg-elev);
		color: var(--ink-muted);
		font-size: 0.8rem;
		font-weight: 600;
		cursor: pointer;
	}

	.sdk-pill.active {
		background: var(--accent);
		border-color: var(--accent);
		color: #0b0d10;
	}

	:root[data-theme='light'] .sdk-pill.active {
		color: #ffffff;
	}

	.sdk-detail {
		padding: 22px;
	}

	.sdk-detail-top {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 16px;
		flex-wrap: wrap;
		margin-bottom: 18px;
	}

	.sdk-detail-top h3 {
		margin: 0 0 6px;
		font-size: 1.3rem;
		font-weight: 800;
	}

	.sdk-links {
		display: flex;
		gap: 8px;
		flex-wrap: wrap;
	}

	.sdk-meta-grid {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 18px;
		margin-bottom: 16px;
	}

	.meta-k {
		display: block;
		font-family: var(--font-mono);
		font-size: 0.72rem;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		color: var(--ink-dim);
		margin-bottom: 4px;
	}

	.sdk-meta-grid p {
		margin: 0;
		font-size: 0.88rem;
		color: var(--ink-muted);
	}

	.sdk-cmd {
		padding: 11px 14px;
		border-radius: 8px;
		background: var(--bg-code);
		border: 1px solid var(--border);
		overflow-x: auto;
	}

	.sdk-cmd code {
		font-size: 0.8rem;
		white-space: nowrap;
	}

	.split-2 {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1.15fr);
		gap: 36px;
		align-items: center;
	}

	.split-2 > * {
		min-width: 0;
	}

	.shot-tabs {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
		margin-bottom: 12px;
	}

	.shot-tab {
		padding: 5px 11px;
		border-radius: 6px;
		border: 1px solid var(--border-strong);
		background: var(--bg-elev);
		color: var(--ink-muted);
		font-size: 0.8rem;
		font-weight: 600;
		cursor: pointer;
	}

	.shot-tab.active {
		border-color: var(--accent);
		color: var(--accent);
		background: var(--accent-soft);
	}

	.shot-caption {
		margin: 0 0 18px;
		font-size: 0.88rem;
		color: var(--ink-muted);
	}

	.shot-frame {
		border: 1px solid var(--border-strong);
		border-radius: 12px;
		overflow: hidden;
		background: var(--bg-code);
		box-shadow: var(--shadow);
	}

	.shot-frame img {
		display: block;
		width: 100%;
		height: auto;
	}

	.bench-card {
		border: 1px solid var(--border);
		border-radius: 12px;
		background: var(--bg);
		padding: 20px;
		display: flex;
		flex-direction: column;
		gap: 14px;
	}

	.bench-top {
		display: flex;
		justify-content: space-between;
		gap: 12px;
		font-size: 0.83rem;
		margin-bottom: 6px;
	}

	.bench-lbl {
		color: var(--ink);
		font-weight: 500;
	}

	.bench-val {
		font-family: var(--font-mono);
		font-weight: 700;
		color: var(--accent);
	}

	.bench-track {
		height: 8px;
		border-radius: 999px;
		background: var(--bg-subtle);
		overflow: hidden;
	}

	.bench-fill {
		height: 100%;
		border-radius: 999px;
		background: var(--info);
	}

	.bench-fill.ok {
		background: var(--ok);
	}

	.bench-fill.accent {
		background: var(--accent);
	}

	.bench-fill.warn {
		background: var(--warn);
	}

	@media (max-width: 1020px) {
		.hero-grid,
		.split-2 {
			grid-template-columns: minmax(0, 1fr);
		}
		.bento {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
		.steps-grid {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
		.telemetry-grid {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
	}

	@media (max-width: 640px) {
		.bento,
		.steps-grid,
		.sdk-meta-grid,
		.telemetry-grid {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
