<script lang="ts">
	interface Scenario {
		id: string;
		label: string;
		command: string;
		exitCode: number;
		duration: string;
		lines: { text: string; tone?: 'dim' | 'ok' | 'err' | 'warn' | 'accent' | 'info' }[];
	}

	const scenarios: Scenario[] = [
		{
			id: 'contract',
			label: 'test run --coverage',
			command:
				'suspect test run flows.arazzo.yaml --base-url http://127.0.0.1:8080 --check-requests --coverage --min-coverage 100',
			exitCode: 0,
			duration: '4 ms',
			lines: [
				{ text: '▶ workflow read-operations', tone: 'info' },
				{ text: '  ← read-operations/listPets 200 (1ms)', tone: 'dim' },
				{ text: '  ✓ read-operations/listPets response 200 matches contract', tone: 'ok' },
				{ text: '✔ workflow read-operations passed', tone: 'ok' },
				{ text: '▶ workflow pet-lifecycle', tone: 'info' },
				{ text: '  ← pet-lifecycle/create-pet 201 (1ms)', tone: 'dim' },
				{ text: '  ✓ pet-lifecycle/create-pet response 201 matches contract', tone: 'ok' },
				{ text: '    ⤷ pet-lifecycle output id = "pet_42"', tone: 'accent' },
				{ text: '  ← pet-lifecycle/read-pet 200 (0ms)   ✓ matches contract', tone: 'ok' },
				{ text: '  ← pet-lifecycle/update-pet 200 (0ms) ✓ matches contract', tone: 'ok' },
				{ text: '  ← pet-lifecycle/delete-pet 204 (0ms) ✓ statusCode == 204', tone: 'ok' },
				{ text: '✔ workflow pet-lifecycle passed', tone: 'ok' },
				{ text: '5 passed, 0 failed, 0 skipped in 4 ms', tone: 'ok' },
				{ text: 'operations: 5/5 (100.0%) | declared responses: 5/15 | schema-validated: 4/5', tone: 'accent' }
			]
		},
		{
			id: 'gen-arazzo',
			label: 'gen arazzo',
			command: 'suspect gen arazzo petstore.openapi.yaml -o flows.arazzo.yaml',
			exitCode: 0,
			duration: '2 ms',
			lines: [
				{ text: 'arazzo → flows.arazzo.yaml (2,173 bytes)', tone: 'ok' },
				{ text: '  • OpenAPI Links:    GetPetById → showPet ($response.body#/id)', tone: 'info' },
				{ text: '  • CRUD Lifecycles:  pet-lifecycle (create → read → update → delete)', tone: 'accent' },
				{ text: '  • Read Operations:  listPets (GET /pets)', tone: 'dim' },
				{ text: '  • Request Bodies:   schema-valid faker payloads (readOnly omitted)', tone: 'dim' },
				{ text: '$ suspect check flows.arazzo.yaml', tone: 'dim' },
				{ text: '✓ 0 errors, 0 warnings, 0 hints', tone: 'ok' }
			]
		},
		{
			id: 'check',
			label: 'check (lint + validate)',
			command: 'suspect check api.yaml --format text',
			exitCode: 1,
			duration: '1.4 ms',
			lines: [
				{ text: 'api.yaml:14:7 [ERROR] oas-path-param-not-declared: path template `{petId}` has no declared path parameter', tone: 'err' },
				{ text: '  how to fix: Declare every `{var}` in the path as an `in: path` parameter.', tone: 'dim' },
				{ text: 'api.yaml:22:9 [WARNING] oas-operation-missing-operationId: post operation is missing an operationId', tone: 'warn' },
				{ text: '  how to fix: Add an `operationId` so generated SDK methods carry a stable name.', tone: 'dim' },
				{ text: 'api.yaml:31:5 [ERROR] security-no-apikey-in-query: API keys in query strings leak into logs', tone: 'err' },
				{ text: '3 findings (2 errors, 1 warning) across 1 document', tone: 'accent' }
			]
		},
		{
			id: 'fuzz',
			label: 'test fuzz',
			command: 'suspect test fuzz api.yaml --base-url http://127.0.0.1:8080 --runs 48 --negative-auth --strict-format',
			exitCode: 0,
			duration: '38 ms',
			lines: [
				{ text: 'listPets                                     mutants: 48    crashes: 0    violations: 0', tone: 'ok' },
				{ text: 'createPet                                    mutants: 48    crashes: 0    violations: 0', tone: 'ok' },
				{ text: 'showPet                                      mutants: 48    crashes: 0    violations: 0', tone: 'ok' },
				{ text: 'replacePet                                   mutants: 48    crashes: 0    violations: 0', tone: 'ok' },
				{ text: 'deletePet                                    mutants: 48    crashes: 0    violations: 0', tone: 'ok' },
				{ text: 'fuzz complete: 240 mutants (12 kinds: boundary, format, enum, missing, injection, auth), 0 crashes, 0 violations', tone: 'accent' }
			]
		},
		{
			id: 'sdk',
			label: 'gen sdk',
			command: 'suspect gen sdk petstore.openapi.yaml --profile typescript-http --package-name @acme/petstore --package-version 1.0.0 -o sdk/ts',
			exitCode: 0,
			duration: '19 ms',
			lines: [
				{ text: 'contract admitted: OpenAPI 3.1.0 (5 operations, 3 component schemas)', tone: 'info' },
				{ text: '  • Models + checked codecs: exact JSON runtime, v3 owned validation program', tone: 'dim' },
				{ text: '  • HTTP client:             one exchange per call, ua/v1 attribution, typed errors', tone: 'dim' },
				{ text: '  • Tree-shakeable:          unused operations cost 0 bytes', tone: 'dim' },
				{ text: '  • Ownership manifest:      24 files written, 0 conflicts (--check ready for CI)', tone: 'ok' },
				{ text: 'sdk → sdk/ts (typescript-http @acme/petstore@1.0.0)', tone: 'ok' }
			]
		},
		{
			id: 'gateway',
			label: 'traffic gateway',
			command: 'suspect traffic gateway petstore.openapi.yaml -p 8080 --mode mock --enforce --journal traffic.jsonl',
			exitCode: 0,
			duration: 'live',
			lines: [
				{ text: 'gateway listening on http://127.0.0.1:8080 (mode=mock, enforce=true, 5 routes)', tone: 'info' },
				{ text: 'gw/1 POST /pets          → 201 (created pet id=1, response conforms)', tone: 'ok' },
				{ text: 'gw/2 POST /pets          → 422 (rejected: /name required property is missing)', tone: 'warn' },
				{ text: 'gw/3 GET  /pets/1        → 200 (stateful store hit, application/json)', tone: 'ok' },
				{ text: 'gw/4 DELETE /pets/1      → 204 (removed from stateful store)', tone: 'ok' },
				{ text: 'gw/5 GET  /pets/1        → 404 (application/problem+json, matches Problem schema)', tone: 'accent' }
			]
		}
	];

	let activeId = $state('contract');
	let copied = $state(false);

	const active = $derived(scenarios.find((s) => s.id === activeId) ?? scenarios[0]);

	function copyCommand() {
		navigator.clipboard?.writeText(active.command);
		copied = true;
		setTimeout(() => (copied = false), 1400);
	}
</script>

<div class="term-shell">
	<div class="term-tabs" role="tablist" aria-label="CLI command demos">
		{#each scenarios as sc}
			<button
				type="button"
				role="tab"
				aria-selected={sc.id === active.id}
				class="tab"
				class:active={sc.id === active.id}
				onclick={() => (activeId = sc.id)}
			>
				{sc.label}
			</button>
		{/each}
	</div>

	<div class="term-cmd-bar">
		<div class="cmd-text">
			<span class="prompt">$</span>
			<code>{active.command}</code>
		</div>
		<div class="cmd-meta">
			<span class="pill" class:ok={active.exitCode === 0} class:err={active.exitCode !== 0}>
				exit {active.exitCode}
			</span>
			<span class="pill dim">{active.duration}</span>
			<button type="button" class="copy-btn" onclick={copyCommand}>
				{copied ? 'Copied' : 'Copy'}
			</button>
		</div>
	</div>

	<pre class="term-body">{#each active.lines as line}<span class="line {line.tone || ''}">{line.text}</span>
{/each}</pre>
</div>

<style>
	.term-shell {
		border: 1px solid var(--border-strong);
		border-radius: 12px;
		background: var(--bg-code);
		overflow: hidden;
		box-shadow: var(--shadow);
	}

	.term-tabs {
		display: flex;
		flex-wrap: wrap;
		gap: 2px;
		padding: 8px 10px 0;
		background: var(--bg-subtle);
		border-bottom: 1px solid var(--border);
	}

	.tab {
		padding: 7px 12px;
		border: none;
		border-bottom: 2px solid transparent;
		background: transparent;
		color: var(--ink-muted);
		font-family: var(--font-mono);
		font-size: 0.77rem;
		font-weight: 500;
		cursor: pointer;
		transition: color 120ms ease, border-color 120ms ease;
	}

	.tab:hover {
		color: var(--ink);
	}

	.tab.active {
		color: var(--accent);
		border-bottom-color: var(--accent);
		font-weight: 600;
	}

	.term-cmd-bar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		padding: 11px 16px;
		border-bottom: 1px solid var(--border);
		background: color-mix(in srgb, var(--bg-elev) 70%, var(--bg-code));
		flex-wrap: wrap;
	}

	.cmd-text {
		display: flex;
		align-items: baseline;
		gap: 8px;
		font-size: 0.82rem;
		overflow-x: auto;
		min-width: 0;
	}

	.prompt {
		color: var(--accent);
		font-family: var(--font-mono);
		font-weight: 700;
	}

	.cmd-text code {
		color: var(--ink);
		white-space: nowrap;
	}

	.cmd-meta {
		display: flex;
		align-items: center;
		gap: 6px;
		flex-shrink: 0;
	}

	.pill {
		font-family: var(--font-mono);
		font-size: 0.7rem;
		font-weight: 600;
		padding: 2px 7px;
		border-radius: 4px;
		border: 1px solid var(--border);
	}

	.pill.ok {
		color: var(--ok);
		background: var(--ok-soft);
		border-color: rgba(16, 185, 129, 0.35);
	}

	.pill.err {
		color: var(--err);
		background: var(--err-soft);
		border-color: rgba(244, 63, 94, 0.35);
	}

	.pill.dim {
		color: var(--ink-dim);
		background: var(--bg-subtle);
	}

	.copy-btn {
		font-family: var(--font-mono);
		font-size: 0.72rem;
		padding: 3px 9px;
		border-radius: 4px;
		border: 1px solid var(--border-strong);
		background: var(--bg-elev);
		color: var(--ink-muted);
		cursor: pointer;
	}

	.copy-btn:hover {
		color: var(--ink);
		border-color: var(--accent);
	}

	.term-body {
		margin: 0;
		padding: 16px 18px;
		font-size: 0.8rem;
		line-height: 1.62;
		overflow-x: auto;
		min-height: 230px;
	}

	.line {
		display: block;
		color: var(--ink);
	}

	.line.dim {
		color: var(--ink-muted);
	}

	.line.ok {
		color: var(--ok);
	}

	.line.err {
		color: var(--err);
	}

	.line.warn {
		color: var(--warn);
	}

	.line.accent {
		color: var(--accent);
		font-weight: 600;
	}

	.line.info {
		color: var(--info);
	}
</style>
