#!/usr/bin/env node
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { Marked } from 'marked';
import { createHighlighter } from 'shiki';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const SITE_ROOT = path.resolve(__dirname, '..');
const REPO_ROOT = path.resolve(SITE_ROOT, '..');
const DOCS_ROOT = path.join(REPO_ROOT, 'docs');
const GEN_DIR = path.join(SITE_ROOT, 'src', 'lib', 'generated');
const STATIC_IMAGES_DIR = path.join(SITE_ROOT, 'static', 'images');

fs.mkdirSync(GEN_DIR, { recursive: true });
fs.mkdirSync(STATIC_IMAGES_DIR, { recursive: true });

// 1. Copy real LSP & showcase screenshots into site/static/images
const srcImages = path.join(DOCS_ROOT, 'images');
if (fs.existsSync(srcImages)) {
	for (const file of fs.readdirSync(srcImages)) {
		if (/\.(png|jpg|jpeg|webp|svg)$/i.test(file)) {
			fs.copyFileSync(path.join(srcImages, file), path.join(STATIC_IMAGES_DIR, file));
		}
	}
}

// 2. Initialize Shiki syntax highlighter with dual light/dark themes
const SUPPORTED_LANGS = new Set([
	'yaml',
	'yml',
	'json',
	'jsonc',
	'bash',
	'sh',
	'shell',
	'console',
	'zsh',
	'powershell',
	'typescript',
	'ts',
	'javascript',
	'js',
	'rust',
	'rs',
	'go',
	'python',
	'py',
	'swift',
	'java',
	'kotlin',
	'csharp',
	'cs',
	'ruby',
	'php',
	'dart',
	'cpp',
	'toml',
	'xml',
	'html',
	'css',
	'svelte',
	'markdown',
	'md',
	'diff',
	'http',
	'hcl',
	'text',
	'txt'
]);

const highlighter = await createHighlighter({
	themes: ['github-light', 'github-dark-default'],
	langs: [
		'yaml',
		'json',
		'jsonc',
		'bash',
		'powershell',
		'typescript',
		'javascript',
		'rust',
		'go',
		'python',
		'swift',
		'java',
		'kotlin',
		'csharp',
		'ruby',
		'php',
		'dart',
		'cpp',
		'toml',
		'xml',
		'html',
		'css',
		'svelte',
		'markdown',
		'diff',
		'http',
		'hcl'
	]
});

function normalizeLang(raw) {
	const clean = (raw || '').trim().toLowerCase().split(/\s+/)[0] || '';
	const map = {
		yml: 'yaml',
		sh: 'bash',
		shell: 'bash',
		zsh: 'bash',
		console: 'bash',
		ts: 'typescript',
		js: 'javascript',
		rs: 'rust',
		py: 'python',
		cs: 'csharp',
		md: 'markdown',
		txt: 'text',
		'': 'text'
	};
	const mapped = map[clean] || clean;
	return SUPPORTED_LANGS.has(mapped) && mapped !== 'text' ? mapped : 'text';
}

function escapeHtml(str) {
	return str
		.replace(/&/g, '&amp;')
		.replace(/</g, '&lt;')
		.replace(/>/g, '&gt;')
		.replace(/"/g, '&quot;');
}

function slugifyHeading(text) {
	return text
		.replace(/<[^>]+>/g, '')
		.replace(/`([^`]+)`/g, '$1')
		.toLowerCase()
		.trim()
		.replace(/[^\w\s-]/g, '')
		.replace(/\s/g, '-');
}

function stripMarkdown(md) {
	return md
		.replace(/<!--[\s\S]*?-->/g, '')
		.replace(/```[\s\S]*?```/g, ' ')
		.replace(/`([^`]+)`/g, '$1')
		.replace(/!\[([^\]]*)\]\([^)]+\)/g, '$1')
		.replace(/\[([^\]]+)\]\([^)]+\)/g, '$1')
		.replace(/[#>*_|~]/g, ' ')
		.replace(/\s+/g, ' ')
		.trim();
}

function extractTitle(md, fallback) {
	const m = md.match(/^#\s+(.+)$/m);
	if (!m) return fallback;
	return m[1].replace(/`([^`]+)`/g, '$1').trim();
}

function extractSummary(md) {
	const cleaned = md.replace(/<!--[\s\S]*?-->/g, '');
	const lines = cleaned.split('\n');
	let pastTitle = false;
	const buf = [];
	for (const line of lines) {
		const t = line.trim();
		if (!pastTitle) {
			if (t.startsWith('# ')) pastTitle = true;
			continue;
		}
		if (!t) {
			if (buf.length > 0) break;
			continue;
		}
		if (t.startsWith('#') || t.startsWith('```') || t.startsWith('|') || t.startsWith('![')) {
			if (buf.length > 0) break;
			continue;
		}
		buf.push(t);
	}
	const plain = stripMarkdown(buf.join(' '));
	return plain.length > 200 ? plain.slice(0, 197).trimEnd() + '…' : plain;
}

// Convert a file path under docs/ to a URL slug under /docs/<slug>
function docFileToSlug(absPath) {
	const rel = path.relative(DOCS_ROOT, absPath).split(path.sep).join('/');
	if (rel === 'README.md') return '';
	if (rel.endsWith('/README.md')) return rel.slice(0, -'/README.md'.length);
	return rel.replace(/\.md$/i, '');
}

const GITHUB_BASE = 'https://github.com/LukasParke/suspect/blob/main/';

function rewriteLink(href, sourceAbsPath) {
	if (!href || href.startsWith('#') || /^(https?:|mailto:|tel:)/i.test(href)) {
		return href;
	}
	const [rawPath, hash] = href.split('#');
	const suffix = hash ? `#${hash}` : '';
	const resolved = path.resolve(path.dirname(sourceAbsPath), rawPath);
	const relRepo = path.relative(REPO_ROOT, resolved).split(path.sep).join('/');

	if (relRepo === 'README.md') return `/${suffix}`;
	if (relRepo === 'BENCHMARKS.md') return `/benchmarks${suffix}`;
	if (relRepo === 'CHANGELOG.md') return `/changelog${suffix}`;
	if (relRepo === 'CONTRIBUTING.md') return `${GITHUB_BASE}CONTRIBUTING.md${suffix}`;
	if (relRepo.startsWith('docs/images/')) {
		return `/images/${path.basename(relRepo)}`;
	}
	if (relRepo === 'docs/README.md') {
		return `/docs${suffix}`;
	}
	if (/^docs\/(?:guide|reference|sdk|design|adr)\//.test(relRepo) && relRepo.endsWith('.md')) {
		const slug = docFileToSlug(resolved);
		return (slug ? `/docs/${slug}` : '/docs') + suffix;
	}
	if (/^docs\/(?:guide|reference|sdk|design|adr)(?:\/|$)/.test(relRepo) && !relRepo.includes('.')) {
		const dirSlug = relRepo.slice('docs/'.length).replace(/\/$/, '');
		return `/docs/${dirSlug}${suffix}`;
	}
	// Links to source files, examples, license, etc. go to GitHub
	return `${GITHUB_BASE}${relRepo.replace(/\/$/, '')}${suffix}`;
}

function renderMarkdown(md, sourceAbsPath) {
	const toc = [];
	const seenIds = new Map();
	const marked = new Marked({ gfm: true, breaks: false });

	const renderer = {
		heading({ tokens, depth }) {
			const html = this.parser.parseInline(tokens);
			const plain = html.replace(/<[^>]+>/g, '').trim();
			let id = slugifyHeading(plain) || 'section';
			const count = seenIds.get(id) || 0;
			seenIds.set(id, count + 1);
			if (count > 0) id = `${id}-${count}`;
			if (depth === 2 || depth === 3) {
				toc.push({ depth, id, text: plain });
			}
			const anchor =
				depth >= 2
					? `<a class="heading-anchor" href="#${id}" aria-label="Link to ${escapeHtml(plain)}">#</a>`
					: '';
			return `<h${depth} id="${id}">${html}${anchor}</h${depth}>\n`;
		},
		code({ text, lang }) {
			const language = normalizeLang(lang);
			const rawLabel = (lang || '').trim().split(/\s+/)[0] || language;
			let highlighted;
			if (language === 'text') {
				highlighted = `<pre class="shiki shiki-plain"><code>${escapeHtml(text)}</code></pre>`;
			} else {
				highlighted = highlighter.codeToHtml(text, {
					lang: language,
					themes: {
						light: 'github-light',
						dark: 'github-dark-default'
					},
					defaultColor: false
				});
			}
			const encoded = Buffer.from(text, 'utf8').toString('base64');
			return `<div class="code-block" data-lang="${escapeHtml(rawLabel)}">
  <div class="code-block-bar">
    <span class="code-lang">${escapeHtml(rawLabel || 'text')}</span>
    <button type="button" class="code-copy" data-copy-b64="${encoded}">Copy</button>
  </div>
  ${highlighted}
</div>\n`;
		},
		link({ href, title, tokens }) {
			const text = this.parser.parseInline(tokens);
			const rewritten = rewriteLink(href, sourceAbsPath);
			const external = /^https?:\/\//i.test(rewritten);
			const titleAttr = title ? ` title="${escapeHtml(title)}"` : '';
			const relAttr = external ? ' target="_blank" rel="noopener noreferrer"' : '';
			return `<a href="${escapeHtml(rewritten)}"${titleAttr}${relAttr}>${text}</a>`;
		},
		image({ href, title, text }) {
			const rewritten = rewriteLink(href, sourceAbsPath);
			const titleAttr = title ? ` title="${escapeHtml(title)}"` : '';
			return `<figure class="doc-figure"><img src="${escapeHtml(rewritten)}" alt="${escapeHtml(text || '')}" loading="lazy"${titleAttr} />${
				text ? `<figcaption>${escapeHtml(text)}</figcaption>` : ''
			}</figure>`;
		},
		table(token) {
			const headerCells = token.header
				.map((cell, i) => {
					const align = token.align[i] ? ` style="text-align:${token.align[i]}"` : '';
					return `<th${align}>${this.parser.parseInline(cell.tokens)}</th>`;
				})
				.join('');
			const bodyRows = token.rows
				.map(
					(row) =>
						`<tr>${row
							.map((cell, i) => {
								const align = token.align[i] ? ` style="text-align:${token.align[i]}"` : '';
								return `<td${align}>${this.parser.parseInline(cell.tokens)}</td>`;
							})
							.join('')}</tr>`
				)
				.join('\n');
			return `<div class="table-wrap"><table><thead><tr>${headerCells}</tr></thead><tbody>${bodyRows}</tbody></table></div>\n`;
		}
	};

	marked.use({ renderer });
	const cleaned = md.replace(/<!--[\s\S]*?-->/g, '');
	const html = marked.parse(cleaned);
	return { html, toc };
}

// 3. Collect all docs under docs/{guide,reference,sdk,design,adr} + docs/README.md
const SECTIONS = [
	{
		id: 'guide',
		label: 'Guides',
		order: [
			'getting-started',
			'linting',
			'custom-rules',
			'authoring-and-transforms',
			'overlays',
			'diff-and-evolution',
			'compatibility-proofs',
			'consumer-impact',
			'projects-and-ci',
			'editors',
			'contract-testing',
			'behavioral-coverage',
			'mutation-testing',
			'fuzz-regressions',
			'gateway',
			'load-testing',
			'test-credentials',
			'docs-generation',
			'sdk-generation',
			'sdk-incremental-generation',
			'sdk-editor-preview',
			'sdk-compatibility-reports',
			'sdk-interpretation-profiles',
			'sdk-large-contracts',
			'releasing-sdks',
			'sdk-release-checklist',
			'application-targets'
		]
	},
	{
		id: 'reference',
		label: 'Reference',
		order: [
			'cli',
			'diagnostics',
			'config',
			'environment',
			'formats',
			'arazzo-and-expressions',
			'github-action',
			'lsp-features',
			'sdk-capabilities',
			'sdk-features',
			'openapi-matrix',
			'credential-env',
			'artifact-ownership',
			'developer-tools'
		]
	},
	{
		id: 'sdk',
		label: 'SDK Backends',
		order: [
			'typescript',
			'python',
			'go',
			'rust',
			'swift',
			'java',
			'kotlin',
			'csharp',
			'ruby',
			'php',
			'dart',
			'cpp',
			'terraform'
		]
	},
	{
		id: 'design',
		label: 'Architecture & Design',
		order: ['architecture']
	},
	{
		id: 'adr',
		label: 'ADRs',
		order: []
	}
];

function walkMarkdown(dir) {
	const results = [];
	if (!fs.existsSync(dir)) return results;
	for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
		const full = path.join(dir, entry.name);
		if (entry.isDirectory()) {
			results.push(...walkMarkdown(full));
		} else if (entry.isFile() && entry.name.endsWith('.md')) {
			results.push(full);
		}
	}
	return results;
}

const allFiles = [path.join(DOCS_ROOT, 'README.md')];
for (const sec of SECTIONS) {
	allFiles.push(...walkMarkdown(path.join(DOCS_ROOT, sec.id)));
}

const pagesBySlug = {};
const metaList = [];

for (const absPath of allFiles) {
	if (!fs.existsSync(absPath)) continue;
	const raw = fs.readFileSync(absPath, 'utf8');
	const slug = docFileToSlug(absPath);
	const relRepo = path.relative(REPO_ROOT, absPath).split(path.sep).join('/');
	const section = slug === '' ? 'overview' : slug.split('/')[0];
	const fallbackTitle = slug ? path.basename(slug).replace(/-/g, ' ') : 'Documentation';
	const title = extractTitle(raw, fallbackTitle);
	const summary = extractSummary(raw);
	const words = stripMarkdown(raw).split(/\s+/).filter(Boolean).length;
	const readingMinutes = Math.max(1, Math.round(words / 220));
	const { html, toc } = renderMarkdown(raw, absPath);

	pagesBySlug[slug] = {
		slug,
		section,
		title,
		summary,
		readingMinutes,
		sourcePath: relRepo,
		html,
		toc,
		prev: null,
		next: null
	};

	metaList.push({
		slug,
		section,
		title,
		summary,
		readingMinutes,
		sourcePath: relRepo,
		headings: toc.map((h) => h.text),
		excerpt: stripMarkdown(raw).slice(0, 600)
	});
}

// Build ordered sidebar groups and wire prev/next links
const sidebar = [];
const flatOrder = [];

for (const sec of SECTIONS) {
	const matching = metaList.filter((m) => m.section === sec.id);
	matching.sort((a, b) => {
		// Section index first (e.g. `adr`)
		if (a.slug === sec.id) return -1;
		if (b.slug === sec.id) return 1;
		const aTail = a.slug.slice(sec.id.length + 1);
		const bTail = b.slug.slice(sec.id.length + 1);
		const aHead = aTail.split('/')[0];
		const bHead = bTail.split('/')[0];
		const ai = sec.order.indexOf(aHead);
		const bi = sec.order.indexOf(bHead);
		if (ai !== -1 && bi !== -1 && ai !== bi) return ai - bi;
		if (ai !== -1 && bi === -1) return -1;
		if (ai === -1 && bi !== -1) return 1;
		return a.slug.localeCompare(b.slug);
	});
	sidebar.push({
		id: sec.id,
		label: sec.label,
		items: matching.map((m) => ({
			slug: m.slug,
			title: m.title,
			isNested: m.slug.split('/').length > 2
		}))
	});
	flatOrder.push(...matching);
}

for (let i = 0; i < flatOrder.length; i++) {
	const cur = pagesBySlug[flatOrder[i].slug];
	if (i > 0) {
		const prev = flatOrder[i - 1];
		cur.prev = { slug: prev.slug, title: prev.title };
	}
	if (i + 1 < flatOrder.length) {
		const next = flatOrder[i + 1];
		cur.next = { slug: next.slug, title: next.title };
	}
}

// 4. Parse diagnostics.md into structured records for /diagnostics explorer
function parseDiagnostics() {
	const file = path.join(DOCS_ROOT, 'reference', 'diagnostics.md');
	const raw = fs.readFileSync(file, 'utf8');
	const rows = [];
	let currentCheck = '';
	for (const line of raw.split('\n')) {
		const h2 = line.match(/^##\s+(.+)$/);
		if (h2) {
			currentCheck = h2[1].trim();
			continue;
		}
		if (!line.startsWith('| `')) continue;
		const cells = line
			.slice(1, -1)
			.split(/(?<!\\)\|/)
			.map((c) => c.trim().replace(/\\\|/g, '|'));
		if (cells.length < 4) continue;
		const code = cells[0].replace(/^`|`$/g, '');
		const severity = cells[1];
		const ruleClass = cells[2];
		const summary = cells[3];
		const howToFix = cells[4] || '';
		const aliases = (cells[5] || '')
			.split(',')
			.map((s) => s.trim().replace(/^`|`$/g, ''))
			.filter(Boolean);
		rows.push({
			check: currentCheck,
			code,
			severity,
			class: ruleClass,
			summary,
			howToFix,
			aliases
		});
	}
	return rows;
}

// 5. Parse cli.md into structured command records for /cli explorer
function parseCliCommands() {
	const file = path.join(DOCS_ROOT, 'reference', 'cli.md');
	const raw = fs.readFileSync(file, 'utf8');
	const commands = [];
	const exitStatuses = [];

	const sections = raw.split(/\n##\s+/);
	for (const sec of sections.slice(1)) {
		const firstLineEnd = sec.indexOf('\n');
		const heading = sec.slice(0, firstLineEnd).trim();
		const body = sec.slice(firstLineEnd + 1);

		if (heading === 'Exit status') {
			for (const line of body.split('\n')) {
				if (!line.startsWith('| `suspect ')) continue;
				const cells = line
					.slice(1, -1)
					.split(/(?<!\\)\|/)
					.map((c) => c.trim());
				if (cells.length >= 3) {
					exitStatuses.push({
						command: cells[0].replace(/`/g, ''),
						statuses: cells[1].replace(/`/g, ''),
						meaning: cells[2]
					});
				}
			}
			continue;
		}

		const nameMatch = heading.match(/^`(.+)`$/);
		if (!nameMatch) continue;
		const fullName = nameMatch[1];
		const codeMatch = body.match(/```text\n([\s\S]*?)```/);
		const help = codeMatch ? codeMatch[1].trim() : '';
		const lines = help.split('\n');
		const description = lines[0] || '';
		const usageLine = lines.find((l) => l.startsWith('Usage:')) || `Usage: ${fullName}`;
		const parts = fullName.split(' ');
		const top = parts[1] || 'root';
		const group =
			{
				check: 'Validate & Lint',
				validate: 'Validate & Lint',
				lint: 'Validate & Lint',
				rules: 'Validate & Lint',
				why: 'Validate & Lint',
				test: 'Contract & Load Testing',
				gen: 'Generation & SDKs',
				diff: 'Diff & Evolution',
				traffic: 'Gateway & Traffic',
				overlay: 'Authoring & Transforms',
				fmt: 'Authoring & Transforms',
				bundle: 'Authoring & Transforms',
				upgrade: 'Authoring & Transforms',
				stats: 'Authoring & Transforms',
				acquire: 'Authoring & Transforms',
				project: 'Projects & CI',
				ci: 'Projects & CI',
				release: 'Release & Distribution',
				config: 'Configuration & Auth',
				auth: 'Configuration & Auth',
				watch: 'Editor & DX',
				lsp: 'Editor & DX',
				dev: 'Developer Tools'
			}[top] || 'Core';

		// Extract option flags cleanly
		const options = [];
		const optIdx = lines.findIndex((l) => l.trim() === 'Options:');
		if (optIdx !== -1) {
			for (let i = optIdx + 1; i < lines.length; i++) {
				const l = lines[i];
				if (/^[A-Z][a-z]+:/.test(l)) break;
				const flagMatch = l.match(/^\s{2,}(-[a-zA-Z],\s+--[\w-]+(?:\s+<[^>]+>)?|--[\w-]+(?:\s+<[^>]+>)?|-[a-zA-Z](?:\s+<[^>]+>)?)/);
				if (flagMatch) {
					const flag = flagMatch[1].trim();
					const rest = l.slice(l.indexOf(flag) + flag.length).trim();
					options.push({ flag, description: rest });
				} else if (options.length > 0 && l.trim()) {
					options[options.length - 1].description = (
						options[options.length - 1].description +
						' ' +
						l.trim()
					).trim();
				}
			}
		}

		commands.push({
			command: fullName,
			group,
			isGroupRoot: lines.some((l) => l.trim() === 'Commands:'),
			description,
			usage: usageLine.replace(/^Usage:\s*/, ''),
			options: options.filter((o) => o.flag !== '-h, --help' && o.flag !== '-V, --version'),
			help
		});
	}

	const exitMap = new Map(exitStatuses.map((e) => [e.command, e]));
	for (const cmd of commands) {
		const e = exitMap.get(cmd.command);
		cmd.exit = e ? { statuses: e.statuses, meaning: e.meaning } : null;
	}
	return { commands, exitStatuses };
}

// 6. Parse BENCHMARKS.md into structured visual suites
function parseBenchmarks() {
	const file = path.join(REPO_ROOT, 'BENCHMARKS.md');
	const raw = fs.readFileSync(file, 'utf8');
	const suites = [];
	let current = null;
	for (const line of raw.split('\n')) {
		const h3 = line.match(/^###\s+(.+)$/);
		if (h3) {
			current = { title: h3[1].trim(), rows: [] };
			suites.push(current);
			continue;
		}
		if (!current || !line.startsWith('| `')) continue;
		const cells = line
			.slice(1, -1)
			.split('|')
			.map((c) => c.trim());
		if (cells.length < 2) continue;
		const name = cells[0].replace(/`/g, '');
		const median = cells[1];
		const note = cells[2] || '';
		// Parse ms value for bar visualization
		let ms = null;
		const msMatch = median.match(/([\d,.]+)\s*ms/i);
		const usMatch = median.match(/([\d,.]+)\s*µs/i);
		if (msMatch) ms = parseFloat(msMatch[1].replace(/,/g, ''));
		else if (usMatch) ms = parseFloat(usMatch[1].replace(/,/g, '')) / 1000;
		current.rows.push({ name, median, ms, note });
	}
	const { html } = renderMarkdown(raw, file);
	return { suites: suites.filter((s) => s.rows.length > 0), html };
}

// 7. Parse SDK capabilities & interpretation profiles
function parseSdkMatrix() {
	const capFile = path.join(DOCS_ROOT, 'reference', 'sdk-capabilities.md');
	const raw = fs.readFileSync(capFile, 'utf8');
	const nativeProfiles = [];
	const compatProfiles = [];
	let section = '';
	for (const line of raw.split('\n')) {
		const h2 = line.match(/^##\s+(.+)$/);
		if (h2) {
			section = h2[1].trim();
			continue;
		}
		if (!line.startsWith('| ') || line.startsWith('| ---') || line.startsWith('| Language') || line.startsWith('| Profile') || line.startsWith('| Area')) {
			continue;
		}
		const cells = line
			.slice(1, -1)
			.split('|')
			.map((c) => c.trim());
		if (section === 'Native profiles' && cells.length >= 4) {
			const profile = cells[1].replace(/`/g, '');
			const slug = profile.replace(/-http$/, '');
			nativeProfiles.push({
				language: cells[0],
				profile,
				slug,
				packaging: cells[2].replace(/`/g, ''),
				verifiedScope: cells[3].replace(/`/g, '')
			});
		} else if (section === 'Interpretation profiles' && cells.length >= 2) {
			compatProfiles.push({
				name: cells[0].replace(/`/g, ''),
				meaning: cells[1].replace(/`/g, '')
			});
		}
	}
	return { nativeProfiles, compatProfiles };
}

// 8. Render CHANGELOG.md
function parseChangelog() {
	const file = path.join(REPO_ROOT, 'CHANGELOG.md');
	const raw = fs.existsSync(file) ? fs.readFileSync(file, 'utf8') : '# Changelog\n';
	const { html, toc } = renderMarkdown(raw, file);
	return { html, toc };
}

const diagnostics = parseDiagnostics();
const cliData = parseCliCommands();
const benchmarks = parseBenchmarks();
const sdkMatrix = parseSdkMatrix();
const changelog = parseChangelog();

fs.writeFileSync(
	path.join(GEN_DIR, 'docs-meta.json'),
	JSON.stringify({ sidebar, pages: metaList }, null, 2)
);
fs.writeFileSync(path.join(GEN_DIR, 'docs-pages.json'), JSON.stringify(pagesBySlug));
fs.writeFileSync(path.join(GEN_DIR, 'diagnostics.json'), JSON.stringify(diagnostics));
fs.writeFileSync(path.join(GEN_DIR, 'cli-commands.json'), JSON.stringify(cliData));
fs.writeFileSync(path.join(GEN_DIR, 'benchmarks.json'), JSON.stringify(benchmarks));
fs.writeFileSync(path.join(GEN_DIR, 'sdk-matrix.json'), JSON.stringify(sdkMatrix));
fs.writeFileSync(path.join(GEN_DIR, 'changelog.json'), JSON.stringify(changelog));

// 9. Generate sitemap.xml for suspect.dev
const staticRoutes = [
	'/',
	'/docs',
	'/diagnostics',
	'/cli',
	'/sdks',
	'/playground',
	'/benchmarks',
	'/changelog',
	...metaList.filter((m) => m.slug).map((m) => `/docs/${m.slug}`)
];

const sitemap = `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${staticRoutes
	.map((r) => `  <url><loc>https://suspect.dev${r}</loc></url>`)
	.join('\n')}
</urlset>
`;
fs.writeFileSync(path.join(SITE_ROOT, 'static', 'sitemap.xml'), sitemap);

console.log(
	`[sync-docs] ${metaList.length} doc pages, ${diagnostics.length} diagnostics, ${cliData.commands.length} CLI commands, ${sdkMatrix.nativeProfiles.length} SDK profiles, ${staticRoutes.length} sitemap URLs`
);
