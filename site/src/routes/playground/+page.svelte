<script lang="ts">
	interface StepNode {
		id: string;
		target: string;
		method: string;
		path: string;
		criteria: string[];
		outputs: string[];
		action?: string;
	}

	interface Preset {
		id: string;
		name: string;
		summary: string;
		openapi: string;
		arazzo: string;
		steps: StepNode[];
		sampleStatus: number;
		sampleUrl: string;
		sampleQuery: string;
		sampleHeaders: string;
		sampleBody: string;
		sampleCriterion: string;
		cliCmd: string;
	}

	const presets: Preset[] = [
		{
			id: 'petstore',
			name: 'Petstore CRUD + Contract Gate',
			summary: 'Create → Read → Replace → Delete with strict response schema validation & 100% operation coverage.',
			openapi: `openapi: 3.1.0
info: { title: Petstore, version: "1.0" }
paths:
  /pets:
    post:
      operationId: createPet
      requestBody:
        required: true
        content:
          application/json:
            schema: { $ref: "#/components/schemas/NewPet" }
      responses:
        "201":
          description: Created pet
          content:
            application/json:
              schema: { $ref: "#/components/schemas/Pet" }
  /pets/{petId}:
    get:
      operationId: showPet
      parameters:
        - { name: petId, in: path, required: true, schema: { type: string } }
      responses:
        "200":
          description: Stored pet
          content:
            application/json:
              schema: { $ref: "#/components/schemas/Pet" }`,
			arazzo: `arazzo: 1.0.1
info: { title: Petstore lifecycle, version: "1.0" }
sourceDescriptions:
  - { name: petstore, url: petstore.openapi.yaml, type: openapi }
workflows:
  - workflowId: lifecycle
    inputs:
      type: object
      properties:
        petName: { type: string, default: Rex }
    steps:
      - stepId: create
        operationId: createPet
        requestBody:
          contentType: application/json
          payload: { name: $inputs.petName, tag: happy }
        successCriteria:
          - condition: $statusCode == 201
          - condition: $response.body#/id != null
        outputs:
          petId: $response.body#/id
      - stepId: read-back
        operationId: showPet
        parameters:
          - { name: petId, in: path, value: $steps.create.outputs.petId }
        successCriteria:
          - condition: $statusCode == 200 && $response.body#/name == 'Rex'`,
			steps: [
				{
					id: 'create',
					target: 'createPet',
					method: 'POST',
					path: '/pets',
					criteria: ['$statusCode == 201', '$response.body#/id != null'],
					outputs: ['petId ← $response.body#/id']
				},
				{
					id: 'read-back',
					target: 'showPet',
					method: 'GET',
					path: '/pets/{petId}',
					criteria: ["$statusCode == 200 && $response.body#/name == 'Rex'"],
					outputs: []
				},
				{
					id: 'replace',
					target: 'replacePet',
					method: 'PUT',
					path: '/pets/{petId}',
					criteria: ['$statusCode == 200'],
					outputs: []
				},
				{
					id: 'remove',
					target: 'deletePet',
					method: 'DELETE',
					path: '/pets/{petId}',
					criteria: ['$statusCode == 204'],
					outputs: []
				}
			],
			sampleStatus: 201,
			sampleUrl: 'http://127.0.0.1:8080/pets?source=web',
			sampleQuery: 'source=web',
			sampleHeaders: '{"content-type": "application/json", "x-request-id": "req_91"}',
			sampleBody: '{\n  "id": "pet_42",\n  "name": "Rex",\n  "tag": "happy"\n}',
			sampleCriterion: "$statusCode == 201 && $response.body#/name == 'Rex'",
			cliCmd: 'suspect test run flows.arazzo.yaml --base-url http://127.0.0.1:8080 --check-requests --coverage --min-coverage 100'
		},
		{
			id: 'token-refresh',
			name: 'Sub-Workflow + Pre-Retry Token Refresh',
			summary: 'Invoke a reusable auth workflow and automatically re-authenticate via onFailure retry stepId on 401.',
			openapi: `openapi: 3.1.0
info: { title: Orders API, version: "2.0" }
paths:
  /oauth/token:
    post:
      operationId: issueToken
      responses:
        "200":
          description: Access token
          content:
            application/json:
              schema:
                type: object
                required: [access_token]
                properties:
                  access_token: { type: string }
  /orders/{orderId}:
    get:
      operationId: getOrder
      responses:
        "200": { description: Order }
        "401": { description: Expired token }`,
			arazzo: `arazzo: 1.0.1
info: { title: Resilient orders, version: "1.0" }
sourceDescriptions:
  - { name: orders, url: orders.yaml, type: openapi }
workflows:
  - workflowId: auth
    steps:
      - stepId: token
        operationId: issueToken
        outputs: { jwt: $response.body#/access_token }
    outputs:
      jwt: $steps.token.outputs.jwt
  - workflowId: fetch-order
    steps:
      - stepId: login
        workflowId: auth
      - stepId: get-order
        operationId: getOrder
        parameters:
          - { name: Authorization, in: header, value: "Bearer {$steps.login.outputs.jwt}" }
        successCriteria:
          - condition: $statusCode == 200
        onFailure:
          - name: refresh-and-retry
            type: retry
            workflowId: auth
            retryAfter: 0.5
            retryLimit: 1
            criteria:
              - condition: $statusCode == 401`,
			steps: [
				{
					id: 'login',
					target: 'workflow:auth',
					method: 'SUB-WF',
					path: 'auth → issueToken',
					criteria: ['child workflow passes'],
					outputs: ['jwt ← $workflows.auth.outputs.jwt']
				},
				{
					id: 'get-order',
					target: 'getOrder',
					method: 'GET',
					path: '/orders/{orderId}',
					criteria: ['$statusCode == 200'],
					outputs: ['total ← $response.body#/total'],
					action: 'onFailure 401 → retry via workflowId: auth'
				}
			],
			sampleStatus: 200,
			sampleUrl: 'https://api.example.com/orders/ord_7?expand=items',
			sampleQuery: 'expand=items',
			sampleHeaders: '{"content-type": "application/json", "x-ratelimit-remaining": "42"}',
			sampleBody: '{\n  "id": "ord_7",\n  "state": "confirmed",\n  "total": 129.5\n}',
			sampleCriterion: '$statusCode == 200 && $response.body#/total >= 100',
			cliCmd: 'suspect test run orders.arazzo.yaml --base-url https://staging.api.example.com --strict-format'
		},
		{
			id: 'parameter-styles',
			name: 'OpenAPI Parameter Serialization & Form Bodies',
			summary: 'Decode pipeDelimited arrays, deepObject filters, and application/x-www-form-urlencoded schemas.',
			openapi: `openapi: 3.1.0
info: { title: Search API, version: "1.0" }
paths:
  /search:
    get:
      operationId: searchItems
      parameters:
        - name: ids
          in: query
          style: pipeDelimited
          explode: false
          schema: { type: array, items: { type: integer }, minItems: 1 }
        - name: filter
          in: query
          style: deepObject
          schema:
            type: object
            required: [status]
            properties:
              status: { type: string, enum: [open, closed] }`,
			arazzo: `arazzo: 1.0.1
info: { title: Search contract, version: "1.0" }
sourceDescriptions:
  - { name: search, url: search.yaml, type: openapi }
workflows:
  - workflowId: query-check
    steps:
      - stepId: search
        operationId: searchItems
        parameters:
          - { name: ids, in: query, value: "10|20|30" }
          - { name: "filter[status]", in: query, value: open }
        successCriteria:
          - condition: $statusCode == 200
          - condition: $request.query.ids == '10|20|30'
          - condition: $url =~ /search/` ,
			steps: [
				{
					id: 'search',
					target: 'searchItems',
					method: 'GET',
					path: '/search?ids=10|20|30&filter[status]=open',
					criteria: ['$statusCode == 200', "$request.query.ids == '10|20|30'"],
					outputs: ['count ← $response.body#/count']
				}
			],
			sampleStatus: 200,
			sampleUrl: 'http://127.0.0.1:8080/search?ids=10|20|30&filter[status]=open',
			sampleQuery: 'ids=10|20|30&filter[status]=open',
			sampleHeaders: '{"content-type": "application/json", "x-total": "3"}',
			sampleBody: '{\n  "count": 3,\n  "items": [{"id": 10}, {"id": 20}, {"id": 30}]\n}',
			sampleCriterion: '$response.header.x-total == 3 && $response.body#/count > 0',
			cliCmd: 'suspect test run search.arazzo.yaml --check-requests --strict-format'
		}
	];

	let activeId = $state('petstore');
	let statusInput = $state(presets[0].sampleStatus);
	let urlInput = $state(presets[0].sampleUrl);
	let headersInput = $state(presets[0].sampleHeaders);
	let bodyInput = $state(presets[0].sampleBody);
	let exprInput = $state(presets[0].sampleCriterion);

	const active = $derived(presets.find((p) => p.id === activeId) ?? presets[0]);

	function selectPreset(p: Preset) {
		activeId = p.id;
		statusInput = p.sampleStatus;
		urlInput = p.sampleUrl;
		headersInput = p.sampleHeaders;
		bodyInput = p.sampleBody;
		exprInput = p.sampleCriterion;
	}

	function resolvePointer(obj: unknown, pointer: string): unknown {
		if (!pointer || pointer === '/') return obj;
		const tokens = pointer
			.replace(/^\//, '')
			.split('/')
			.map((t) => t.replace(/~1/g, '/').replace(/~0/g, '~'));
		let cur: unknown = obj;
		for (const tok of tokens) {
			if (cur === null || cur === undefined || typeof cur !== 'object') return undefined;
			if (Array.isArray(cur)) {
				const idx = Number(tok);
				if (!Number.isInteger(idx)) return undefined;
				cur = cur[idx];
			} else {
				cur = (cur as Record<string, unknown>)[tok];
			}
		}
		return cur;
	}

	function evalAtom(
		token: string,
		ctx: { status: number; url: string; headers: Record<string, string>; body: unknown }
	): unknown {
		const t = token.trim().replace(/^\{|\}$/g, '');
		if (t === '$statusCode') return ctx.status;
		if (t === '$url') return ctx.url;
		if (t === '$method') return active.steps[0]?.method || 'GET';
		if (t === 'true') return true;
		if (t === 'false') return false;
		if (t === 'null') return null;
		if (/^-?\d+(\.\d+)?$/.test(t)) return Number(t);
		if ((t.startsWith("'") && t.endsWith("'")) || (t.startsWith('"') && t.endsWith('"'))) {
			return t.slice(1, -1);
		}
		if (t.startsWith('$response.body#')) {
			return resolvePointer(ctx.body, t.slice('$response.body#'.length));
		}
		if (t === '$response.body') return ctx.body;
		if (t.startsWith('$response.header.')) {
			const want = t.slice('$response.header.'.length).toLowerCase();
			for (const [k, v] of Object.entries(ctx.headers)) {
				if (k.toLowerCase() === want) return v;
			}
			return undefined;
		}
		if (t.startsWith('$request.query.')) {
			const want = t.slice('$request.query.'.length);
			const q = ctx.url.split('?')[1] || '';
			return new URLSearchParams(q).get(want) ?? undefined;
		}
		return t;
	}

	function evalClause(
		clause: string,
		ctx: { status: number; url: string; headers: Record<string, string>; body: unknown }
	): { pass: boolean; trace: string } {
		const c = clause.trim();
		const reMatch = c.match(/^(.+?)\s*(=~|\/=)\s*\/(.+)\/([a-z]*)$/);
		if (reMatch) {
			const val = evalAtom(reMatch[1], ctx);
			const rx = new RegExp(reMatch[3], reMatch[4]);
			const pass = val !== undefined && rx.test(String(val));
			return { pass, trace: `${reMatch[1].trim()} = ${JSON.stringify(val)}` };
		}
		const cmpMatch = c.match(/^(.+?)\s*(==|!=|>=|<=|>|<)\s*(.+)$/);
		if (cmpMatch) {
			const lhs = evalAtom(cmpMatch[1], ctx);
			const op = cmpMatch[2];
			const rhs = evalAtom(cmpMatch[3], ctx);
			let pass = false;
			const numEq =
				lhs !== undefined &&
				rhs !== undefined &&
				!Number.isNaN(Number(lhs)) &&
				!Number.isNaN(Number(rhs)) &&
				lhs !== '' &&
				rhs !== '' &&
				lhs !== null &&
				rhs !== null;
			if (op === '==') {
				if (lhs === undefined && rhs === null) pass = true;
				else if (typeof lhs === 'string' && typeof rhs === 'string')
					pass = lhs.toLowerCase() === rhs.toLowerCase();
				else if (numEq) pass = Number(lhs) === Number(rhs);
				else pass = lhs === rhs;
			} else if (op === '!=') {
				if (lhs === undefined && rhs === null) pass = false;
				else if (typeof lhs === 'string' && typeof rhs === 'string')
					pass = lhs.toLowerCase() !== rhs.toLowerCase();
				else if (numEq) pass = Number(lhs) !== Number(rhs);
				else pass = lhs !== rhs;
			} else if (numEq) {
				const a = Number(lhs);
				const b = Number(rhs);
				if (op === '>') pass = a > b;
				else if (op === '>=') pass = a >= b;
				else if (op === '<') pass = a < b;
				else if (op === '<=') pass = a <= b;
			}
			return {
				pass,
				trace: `${cmpMatch[1].trim()} = ${lhs === undefined ? '<missing>' : JSON.stringify(lhs)}`
			};
		}
		const val = evalAtom(c, ctx);
		return {
			pass: val !== undefined && val !== null && val !== false,
			trace: `${c} = ${val === undefined ? '<missing>' : JSON.stringify(val)}`
		};
	}

	const evaluation = $derived.by(() => {
		let parsedBody: unknown = null;
		let bodyErr: string | null = null;
		try {
			parsedBody = JSON.parse(bodyInput);
		} catch (e) {
			bodyErr = e instanceof Error ? e.message : 'Invalid JSON body';
		}

		let parsedHeaders: Record<string, string> = {};
		try {
			parsedHeaders = JSON.parse(headersInput);
		} catch {
			parsedHeaders = {};
		}

		const ctx = {
			status: Number(statusInput) || 0,
			url: urlInput,
			headers: parsedHeaders,
			body: parsedBody
		};

		const orGroups = exprInput.split('||');
		const traces: string[] = [];
		const pass = orGroups.some((group) => {
			const andClauses = group.split('&&');
			return andClauses.every((cl) => {
				const r = evalClause(cl, ctx);
				traces.push(r.trace);
				return r.pass;
			});
		});

		return { pass, traces, bodyErr };
	});

	// Interactive OpenAPI JSON Schema response contract validator
	let schemaInput = $state(`{
  "type": "object",
  "required": ["id", "name"],
  "additionalProperties": false,
  "properties": {
    "id": { "type": "string", "minLength": 2 },
    "name": { "type": "string", "minLength": 1 },
    "tag": { "type": ["string", "null"] },
    "email": { "type": "string", "format": "email" },
    "age": { "type": "integer", "minimum": 0, "maximum": 40 }
  }
}`);
	let strictFormatCheck = $state(true);

	function checkFormat(fmt: string, val: string): boolean {
		if (fmt === 'uuid')
			return /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(val);
		if (fmt === 'email') return /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(val);
		if (fmt === 'date') return /^\d{4}-\d{2}-\d{2}$/.test(val);
		if (fmt === 'date-time') return !Number.isNaN(Date.parse(val)) && val.includes('T');
		if (fmt === 'uri' || fmt === 'url') {
			try {
				new URL(val);
				return true;
			} catch {
				return false;
			}
		}
		if (fmt === 'ipv4')
			return /^(\d{1,3}\.){3}\d{1,3}$/.test(val) && val.split('.').every((n) => Number(n) <= 255);
		return true;
	}

	function jsonType(v: unknown): string {
		if (v === null) return 'null';
		if (Array.isArray(v)) return 'array';
		if (typeof v === 'number') return Number.isInteger(v) ? 'integer' : 'number';
		return typeof v;
	}

	function validateSchemaNode(
		schema: Record<string, unknown>,
		val: unknown,
		ptr: string,
		strictFmt: boolean,
		out: { pointer: string; message: string }[]
	) {
		const ty = schema.type;
		if (ty) {
			const allowed = Array.isArray(ty) ? ty : [ty];
			const actual = jsonType(val);
			const ok = allowed.some((t) => t === actual || (t === 'number' && actual === 'integer'));
			if (!ok) {
				out.push({
					pointer: ptr || '/',
					message: `value has type ${actual}, expected ${allowed.map((t) => `\`${t}\``).join(' | ')}`
				});
				return;
			}
		}
		if (Array.isArray(schema.enum) && !schema.enum.some((e) => JSON.stringify(e) === JSON.stringify(val))) {
			out.push({
				pointer: ptr || '/',
				message: `value ${JSON.stringify(val)} is not one of enum ${JSON.stringify(schema.enum)}`
			});
		}
		if (typeof val === 'string') {
			if (typeof schema.minLength === 'number' && val.length < schema.minLength) {
				out.push({ pointer: ptr || '/', message: `string length ${val.length} < minLength ${schema.minLength}` });
			}
			if (typeof schema.maxLength === 'number' && val.length > schema.maxLength) {
				out.push({ pointer: ptr || '/', message: `string length ${val.length} > maxLength ${schema.maxLength}` });
			}
			if (strictFmt && typeof schema.format === 'string' && !checkFormat(schema.format, val)) {
				out.push({ pointer: ptr || '/', message: `string does not satisfy format \`${schema.format}\`` });
			}
		}
		if (typeof val === 'number') {
			if (typeof schema.minimum === 'number' && val < schema.minimum) {
				out.push({ pointer: ptr || '/', message: `${val} < minimum ${schema.minimum}` });
			}
			if (typeof schema.maximum === 'number' && val > schema.maximum) {
				out.push({ pointer: ptr || '/', message: `${val} > maximum ${schema.maximum}` });
			}
		}
		if (val && typeof val === 'object' && !Array.isArray(val)) {
			const obj = val as Record<string, unknown>;
			if (Array.isArray(schema.required)) {
				for (const req of schema.required) {
					if (typeof req === 'string' && !(req in obj)) {
						out.push({ pointer: ptr || '/', message: `required property \`${req}\` is missing` });
					}
				}
			}
			const props = (schema.properties ?? {}) as Record<string, Record<string, unknown>>;
			for (const [k, v] of Object.entries(obj)) {
				if (k in props) {
					validateSchemaNode(props[k], v, `${ptr}/${k}`, strictFmt, out);
				} else if (schema.additionalProperties === false) {
					out.push({ pointer: `${ptr}/${k}`, message: `additional property \`${k}\` is not allowed` });
				}
			}
		}
		if (Array.isArray(val) && schema.items && typeof schema.items === 'object') {
			val.forEach((item, i) =>
				validateSchemaNode(
					schema.items as Record<string, unknown>,
					item,
					`${ptr}/${i}`,
					strictFmt,
					out
				)
			);
		}
	}

	const schemaCheck = $derived.by(() => {
		let parsedSchema: Record<string, unknown> | null = null;
		let parsedBody: unknown = null;
		try {
			parsedSchema = JSON.parse(schemaInput);
		} catch (e) {
			return { parseError: `Schema JSON: ${e instanceof Error ? e.message : 'invalid'}`, violations: [] };
		}
		try {
			parsedBody = JSON.parse(bodyInput);
		} catch (e) {
			return { parseError: `Body JSON: ${e instanceof Error ? e.message : 'invalid'}`, violations: [] };
		}
		const violations: { pointer: string; message: string }[] = [];
		if (parsedSchema) {
			validateSchemaNode(parsedSchema, parsedBody, '', strictFormatCheck, violations);
		}
		return { parseError: null, violations };
	});
</script>

<svelte:head>
	<title>OpenAPI + Arazzo Contract Playground — suspect.dev</title>
	<meta
		name="description"
		content="Explore OpenAPI 3.1 + Arazzo 1.0.1 workflows, visualize step execution graphs, and test Arazzo runtime expressions interactively."
	/>
	<link rel="canonical" href="https://suspect.dev/playground" />
</svelte:head>

<section class="container page">
	<div class="head">
		<span class="badge badge-accent">Interactive Workbench</span>
		<h1>OpenAPI + Arazzo Contract Playground</h1>
		<p>
			Inspect real OpenAPI + Arazzo workflows, trace step-to-step output chaining and retry hooks,
			and test Arazzo runtime expressions (<code>$statusCode</code>, <code>$url</code>,
			<code>$response.body#/...</code>, <code>$response.header.*</code>,
			<code>$request.query.*</code>) live in your browser.
		</p>
	</div>

	<div class="preset-bar" role="tablist" aria-label="Contract presets">
		{#each presets as p}
			<button
				type="button"
				role="tab"
				aria-selected={p.id === active.id}
				class="preset-btn"
				class:active={p.id === active.id}
				onclick={() => selectPreset(p)}
			>
				<strong>{p.name}</strong>
				<span>{p.summary}</span>
			</button>
		{/each}
	</div>

	<div class="dag-panel">
		<div class="panel-head">
			<span class="panel-kicker">WORKFLOW EXECUTION FLOW</span>
			<code class="cli-pill">$ {active.cliCmd}</code>
		</div>
		<div class="step-flow">
			{#each active.steps as st, idx}
				<div class="flow-node">
					<div class="node-top">
						<span class="method-pill" data-method={st.method}>{st.method}</span>
						<span class="node-id">{st.id}</span>
					</div>
					<div class="node-path">{st.path}</div>
					<div class="node-meta">
						{#each st.criteria as c}
							<div class="crit">✓ {c}</div>
						{/each}
						{#each st.outputs as o}
							<div class="out">⤷ {o}</div>
						{/each}
						{#if st.action}
							<div class="act">↻ {st.action}</div>
						{/if}
					</div>
				</div>
				{#if idx < active.steps.length - 1}
					<div class="flow-arrow" aria-hidden="true">→</div>
				{/if}
			{/each}
		</div>
	</div>

	<div class="eval-panel">
		<div class="panel-head">
			<span class="panel-kicker">LIVE ARAZZO CRITERION &amp; RUNTIME EXPRESSION EVALUATOR</span>
			<span class="badge" class:badge-ok={evaluation.pass} class:badge-err={!evaluation.pass}>
				{evaluation.pass ? 'PASS · criterion holds' : 'FAIL · criterion false'}
			</span>
		</div>

		<div class="eval-grid">
			<div class="eval-inputs">
				<label>
					<span>Criterion / Expression</span>
					<input name="criterion" type="text" bind:value={exprInput} class="mono" />
				</label>
				<div class="two-col">
					<label>
						<span>$statusCode</span>
						<input name="statusCode" type="number" bind:value={statusInput} class="mono" />
					</label>
					<label>
						<span>$url</span>
						<input name="url" type="text" bind:value={urlInput} class="mono" />
					</label>
				</div>
				<label>
					<span>Response Headers (JSON)</span>
					<input name="headers" type="text" bind:value={headersInput} class="mono" />
				</label>
			</div>

			<div class="eval-body">
				<label>
					<span>$response.body (JSON)</span>
					<textarea name="responseBody" rows="6" bind:value={bodyInput} class="mono"></textarea>
				</label>
				{#if evaluation.bodyErr}
					<div class="err-msg">JSON parse error: {evaluation.bodyErr}</div>
				{/if}
			</div>
		</div>

		<div class="trace-bar">
			<span class="trace-lbl">Observed values:</span>
			<code>{evaluation.traces.join(', ')}</code>
		</div>
	</div>

	<div class="eval-panel">
		<div class="panel-head">
			<span class="panel-kicker">LIVE RESPONSE SCHEMA CONTRACT CHECKER</span>
			<div class="schema-head-right">
				<label class="inline-toggle">
					<input name="strictFormat" type="checkbox" bind:checked={strictFormatCheck} />
					<span><code>--strict-format</code></span>
				</label>
				{#if schemaCheck.parseError}
					<span class="badge badge-err">Parse error</span>
				{:else if schemaCheck.violations.length === 0}
					<span class="badge badge-ok">PASS · response matches contract</span>
				{:else}
					<span class="badge badge-err">FAIL · {schemaCheck.violations.length} violation(s)</span>
				{/if}
			</div>
		</div>
		<div class="eval-grid">
			<label>
				<span>Declared OpenAPI 3.1 Response Schema (JSON)</span>
				<textarea name="responseSchema" rows="9" bind:value={schemaInput} class="mono"></textarea>
			</label>
			<div class="violations-box">
				<span class="trace-lbl">Contract findings against $response.body:</span>
				{#if schemaCheck.parseError}
					<div class="err-msg">{schemaCheck.parseError}</div>
				{:else if schemaCheck.violations.length === 0}
					<div class="ok-msg">✓ Every required property, type, bound, and format conforms.</div>
				{:else}
					<ul class="viol-list">
						{#each schemaCheck.violations as v}
							<li><code>{v.pointer}</code>: {v.message}</li>
						{/each}
					</ul>
				{/if}
			</div>
		</div>
	</div>

	<div class="source-grid">
		<div class="src-panel">
			<div class="src-bar">OpenAPI 3.1 Contract</div>
			<pre><code>{active.openapi}</code></pre>
		</div>
		<div class="src-panel">
			<div class="src-bar">Arazzo 1.0.1 Workflow Suite</div>
			<pre><code>{active.arazzo}</code></pre>
		</div>
	</div>
</section>

<style>
	.page {
		padding-top: 38px;
		padding-bottom: 56px;
	}

	.head {
		max-width: 780px;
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

	.preset-bar {
		display: grid;
		grid-template-columns: repeat(3, 1fr);
		gap: 12px;
		margin-bottom: 20px;
	}

	.preset-btn {
		text-align: left;
		padding: 14px 16px;
		border-radius: 10px;
		border: 1px solid var(--border);
		background: var(--bg-elev);
		color: var(--ink);
		cursor: pointer;
		display: flex;
		flex-direction: column;
		gap: 4px;
	}

	.preset-btn strong {
		font-size: 0.92rem;
	}

	.preset-btn span {
		font-size: 0.8rem;
		color: var(--ink-muted);
	}

	.preset-btn.active {
		border-color: var(--accent);
		background: var(--accent-soft);
	}

	.dag-panel,
	.eval-panel {
		border: 1px solid var(--border);
		border-radius: 12px;
		background: var(--bg-elev);
		padding: 18px;
		margin-bottom: 20px;
	}

	.panel-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		flex-wrap: wrap;
		margin-bottom: 14px;
	}

	.panel-kicker {
		font-family: var(--font-mono);
		font-size: 0.72rem;
		font-weight: 700;
		letter-spacing: 0.07em;
		color: var(--accent);
	}

	.cli-pill {
		font-size: 0.75rem;
		padding: 4px 10px;
		border-radius: 6px;
		background: var(--bg-code);
		border: 1px solid var(--border);
		color: var(--ink-muted);
		overflow-x: auto;
	}

	.step-flow {
		display: flex;
		align-items: stretch;
		gap: 10px;
		overflow-x: auto;
		padding-bottom: 4px;
	}

	.flow-node {
		flex: 1 0 210px;
		padding: 13px;
		border-radius: 8px;
		border: 1px solid var(--border-strong);
		background: var(--bg);
		display: flex;
		flex-direction: column;
		gap: 6px;
	}

	.node-top {
		display: flex;
		align-items: center;
		gap: 8px;
	}

	.method-pill {
		font-family: var(--font-mono);
		font-size: 0.68rem;
		font-weight: 700;
		padding: 2px 6px;
		border-radius: 4px;
		background: var(--info-soft);
		color: var(--info);
	}

	.method-pill[data-method='POST'] {
		background: var(--ok-soft);
		color: var(--ok);
	}

	.method-pill[data-method='DELETE'] {
		background: var(--err-soft);
		color: var(--err);
	}

	.method-pill[data-method='SUB-WF'] {
		background: var(--accent-soft);
		color: var(--accent);
	}

	.node-id {
		font-family: var(--font-mono);
		font-weight: 700;
		font-size: 0.85rem;
	}

	.node-path {
		font-family: var(--font-mono);
		font-size: 0.76rem;
		color: var(--ink-muted);
	}

	.node-meta {
		margin-top: 4px;
		display: flex;
		flex-direction: column;
		gap: 3px;
		font-family: var(--font-mono);
		font-size: 0.72rem;
	}

	.crit {
		color: var(--ok);
	}

	.out {
		color: var(--accent);
	}

	.act {
		color: var(--info);
	}

	.flow-arrow {
		display: flex;
		align-items: center;
		font-family: var(--font-mono);
		color: var(--ink-dim);
		font-size: 1.1rem;
	}

	.eval-grid {
		display: grid;
		grid-template-columns: 1.2fr 1fr;
		gap: 16px;
	}

	.eval-inputs {
		display: flex;
		flex-direction: column;
		gap: 10px;
	}

	.two-col {
		display: grid;
		grid-template-columns: 120px 1fr;
		gap: 10px;
	}

	label {
		display: flex;
		flex-direction: column;
		gap: 4px;
		font-size: 0.76rem;
		font-weight: 600;
		color: var(--ink-muted);
	}

	input,
	textarea {
		width: 100%;
		padding: 8px 10px;
		border-radius: 6px;
		border: 1px solid var(--border-strong);
		background: var(--bg-code);
		color: var(--ink);
		font-size: 0.82rem;
	}

	textarea {
		resize: vertical;
		line-height: 1.5;
	}

	.err-msg {
		margin-top: 6px;
		font-size: 0.78rem;
		color: var(--err);
	}

	.trace-bar {
		margin-top: 14px;
		padding: 10px 12px;
		border-radius: 8px;
		background: var(--bg-code);
		border: 1px solid var(--border);
		font-size: 0.8rem;
		display: flex;
		gap: 10px;
		flex-wrap: wrap;
	}

	.trace-lbl {
		color: var(--ink-dim);
		font-family: var(--font-mono);
	}

	.schema-head-right {
		display: flex;
		align-items: center;
		gap: 12px;
		flex-wrap: wrap;
	}

	.inline-toggle {
		flex-direction: row;
		align-items: center;
		gap: 6px;
		cursor: pointer;
	}

	.inline-toggle input {
		width: auto;
	}

	.violations-box {
		padding: 12px 14px;
		border-radius: 8px;
		border: 1px solid var(--border);
		background: var(--bg-code);
		display: flex;
		flex-direction: column;
		gap: 10px;
	}

	.ok-msg {
		color: var(--ok);
		font-family: var(--font-mono);
		font-size: 0.82rem;
	}

	.viol-list {
		margin: 0;
		padding-left: 18px;
		display: flex;
		flex-direction: column;
		gap: 6px;
		font-family: var(--font-mono);
		font-size: 0.8rem;
		color: var(--err);
	}

	.source-grid {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 16px;
	}

	.src-panel {
		border: 1px solid var(--border);
		border-radius: 10px;
		background: var(--bg-code);
		overflow: hidden;
	}

	.src-bar {
		padding: 8px 14px;
		background: var(--bg-subtle);
		border-bottom: 1px solid var(--border);
		font-family: var(--font-mono);
		font-size: 0.76rem;
		font-weight: 700;
		color: var(--ink-muted);
	}

	.src-panel pre {
		margin: 0;
		padding: 14px;
		font-size: 0.78rem;
		line-height: 1.55;
		overflow-x: auto;
	}

	@media (max-width: 900px) {
		.preset-bar,
		.eval-grid,
		.source-grid {
			grid-template-columns: 1fr;
		}
	}
</style>
