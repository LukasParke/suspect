<div class="diagram-wrap">
	<svg viewBox="0 0 980 330" fill="none" role="img" aria-label="suspect unified architecture pipeline">
		<!-- Inputs -->
		<text x="16" y="24" fill="var(--ink-dim)" font-family="var(--font-mono)" font-size="11" font-weight="600">SPECS &amp; INPUTS</text>
		<rect x="16" y="38" width="184" height="54" rx="8" fill="var(--bg-elev)" stroke="var(--border-strong)" />
		<text x="30" y="61" fill="var(--ink)" font-family="var(--font-sans)" font-size="13" font-weight="700">OpenAPI 3.0–3.2</text>
		<text x="30" y="79" fill="var(--ink-muted)" font-family="var(--font-mono)" font-size="10.5">+ Swagger 2.0 upgrade</text>

		<rect x="16" y="106" width="184" height="54" rx="8" fill="var(--bg-elev)" stroke="var(--border-strong)" />
		<text x="30" y="129" fill="var(--ink)" font-family="var(--font-sans)" font-size="13" font-weight="700">Arazzo 1.0 &amp; 1.1</text>
		<text x="30" y="147" fill="var(--ink-muted)" font-family="var(--font-mono)" font-size="10.5">workflows + AsyncAPI</text>

		<rect x="16" y="174" width="184" height="54" rx="8" fill="var(--bg-elev)" stroke="var(--border-strong)" />
		<text x="30" y="197" fill="var(--ink)" font-family="var(--font-sans)" font-size="13" font-weight="700">Overlay 1.0</text>
		<text x="30" y="215" fill="var(--ink-muted)" font-family="var(--font-mono)" font-size="10.5">RFC 9535 JSONPath</text>

		<rect x="16" y="242" width="184" height="54" rx="8" fill="var(--bg-elev)" stroke="var(--border-strong)" />
		<text x="30" y="265" fill="var(--ink)" font-family="var(--font-sans)" font-size="13" font-weight="700">Live &amp; Recorded HTTP</text>
		<text x="30" y="283" fill="var(--ink-muted)" font-family="var(--font-mono)" font-size="10.5">.scj cassettes · journals</text>

		<!-- Connectors left -> core -->
		<path d="M200 65H258M200 133H258M200 201H258M200 269H258" stroke="var(--border-strong)" stroke-width="1.6" />
		<circle cx="258" cy="65" r="3" fill="var(--accent)" />
		<circle cx="258" cy="133" r="3" fill="var(--accent)" />
		<circle cx="258" cy="201" r="3" fill="var(--accent)" />
		<circle cx="258" cy="269" r="3" fill="var(--accent)" />

		<!-- Shared Core -->
		<text x="260" y="24" fill="var(--accent)" font-family="var(--font-mono)" font-size="11" font-weight="700">PARSE ONCE · ONE CONTRACT RUNTIME</text>
		<rect x="258" y="38" width="320" height="258" rx="12" fill="var(--bg-subtle)" stroke="var(--accent-border)" stroke-width="1.6" />

		<rect x="274" y="54" width="288" height="52" rx="7" fill="var(--bg-elev)" stroke="var(--border)" />
		<text x="288" y="76" fill="var(--ink)" font-family="var(--font-sans)" font-size="12.5" font-weight="700">Lossless Tree-Sitter CST + Fast YAML</text>
		<text x="288" y="94" fill="var(--ink-muted)" font-family="var(--font-mono)" font-size="10.5">100k+ lines · 1.5ms incremental reparse</text>

		<rect x="274" y="118" width="288" height="52" rx="7" fill="var(--bg-elev)" stroke="var(--border)" />
		<text x="288" y="140" fill="var(--ink)" font-family="var(--font-sans)" font-size="12.5" font-weight="700">$ref Workspace Graph &amp; Cycle Census</text>
		<text x="288" y="158" fill="var(--ink-muted)" font-family="var(--font-mono)" font-size="10.5">multi-file · pinned closure · memoized</text>

		<rect x="274" y="182" width="288" height="48" rx="7" fill="var(--bg-elev)" stroke="var(--border)" />
		<text x="288" y="203" fill="var(--ink)" font-family="var(--font-sans)" font-size="12.5" font-weight="700">JSON Schema 2020-12 + OAS 3.0 Dialect</text>
		<text x="288" y="220" fill="var(--ink-muted)" font-family="var(--font-mono)" font-size="10.5">exact decimals · portable Thompson NFA</text>

		<rect x="274" y="242" width="288" height="40" rx="7" fill="var(--accent-soft)" stroke="var(--accent-border)" />
		<text x="288" y="266" fill="var(--accent)" font-family="var(--font-mono)" font-size="11.5" font-weight="700">suspect-runtime · shared conformance</text>

		<!-- Connectors core -> surfaces -->
		<path d="M578 65H638M578 133H638M578 201H638M578 269H638" stroke="var(--border-strong)" stroke-width="1.6" />
		<circle cx="638" cy="65" r="3" fill="var(--ok)" />
		<circle cx="638" cy="133" r="3" fill="var(--ok)" />
		<circle cx="638" cy="201" r="3" fill="var(--ok)" />
		<circle cx="638" cy="269" r="3" fill="var(--ok)" />

		<!-- Surfaces -->
		<text x="638" y="24" fill="var(--ok)" font-family="var(--font-mono)" font-size="11" font-weight="700">UNIFIED SURFACES</text>

		<rect x="638" y="38" width="326" height="54" rx="8" fill="var(--bg-elev)" stroke="var(--border-strong)" />
		<text x="652" y="61" fill="var(--ink)" font-family="var(--font-sans)" font-size="13" font-weight="700">Validate, Lint &amp; LSP Server</text>
		<text x="652" y="79" fill="var(--ink-muted)" font-family="var(--font-mono)" font-size="10.5">237 codes · Spectral · Bun TS · VS Code/Zed</text>

		<rect x="638" y="106" width="326" height="54" rx="8" fill="var(--bg-elev)" stroke="var(--border-strong)" />
		<text x="652" y="129" fill="var(--ink)" font-family="var(--font-sans)" font-size="13" font-weight="700">Contract, Fuzz &amp; Load Execution</text>
		<text x="652" y="147" fill="var(--ink-muted)" font-family="var(--font-mono)" font-size="10.5">Arazzo · coverage gates · 12-kind fuzzer</text>

		<rect x="638" y="174" width="326" height="54" rx="8" fill="var(--bg-elev)" stroke="var(--border-strong)" />
		<text x="652" y="197" fill="var(--ink)" font-family="var(--font-sans)" font-size="13" font-weight="700">Mock, Record, Replay &amp; Drift Gateway</text>
		<text x="652" y="215" fill="var(--ink-muted)" font-family="var(--font-mono)" font-size="10.5">--enforce · stateful store · HAR · diff impact</text>

		<rect x="638" y="242" width="326" height="54" rx="8" fill="var(--bg-elev)" stroke="var(--border-strong)" />
		<text x="652" y="265" fill="var(--ink)" font-family="var(--font-sans)" font-size="13" font-weight="700">12 Native SDKs + Docs + Apps</text>
		<text x="652" y="283" fill="var(--ink-muted)" font-family="var(--font-mono)" font-size="10.5">TS/Py/Go/Rust/Swift/JVM/C#/… · Terraform · MCP</text>
	</svg>
</div>

<style>
	.diagram-wrap {
		width: 100%;
		overflow-x: auto;
		border: 1px solid var(--border);
		border-radius: 12px;
		background: var(--bg-code);
		padding: 18px 14px;
	}

	svg {
		display: block;
		width: 100%;
		min-width: 720px;
		height: auto;
	}
</style>
