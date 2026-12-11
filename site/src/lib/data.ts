import docsMetaRaw from './generated/docs-meta.json';
import diagnosticsRaw from './generated/diagnostics.json';
import cliRaw from './generated/cli-commands.json';
import sdkMatrixRaw from './generated/sdk-matrix.json';

export interface TocHeading {
	depth: number;
	id: string;
	text: string;
}

export interface SidebarItem {
	slug: string;
	title: string;
	isNested: boolean;
}

export interface SidebarSection {
	id: string;
	label: string;
	items: SidebarItem[];
}

export interface DocMeta {
	slug: string;
	section: string;
	title: string;
	summary: string;
	readingMinutes: number;
	sourcePath: string;
	headings: string[];
	excerpt: string;
}

export interface DocPage {
	slug: string;
	section: string;
	title: string;
	summary: string;
	readingMinutes: number;
	sourcePath: string;
	html: string;
	toc: TocHeading[];
	prev: { slug: string; title: string } | null;
	next: { slug: string; title: string } | null;
}

export interface DiagnosticRule {
	check: string;
	code: string;
	severity: string;
	class: string;
	summary: string;
	howToFix: string;
	aliases: string[];
}

export interface CliOption {
	flag: string;
	description: string;
}

export interface CliCommand {
	command: string;
	group: string;
	isGroupRoot: boolean;
	description: string;
	usage: string;
	options: CliOption[];
	help: string;
	exit: { statuses: string; meaning: string } | null;
}

export interface BenchmarkRow {
	name: string;
	median: string;
	ms: number | null;
	note: string;
}

export interface BenchmarkSuite {
	title: string;
	rows: BenchmarkRow[];
}

export interface SdkProfile {
	language: string;
	profile: string;
	slug: string;
	packaging: string;
	verifiedScope: string;
}

export interface CompatProfile {
	name: string;
	meaning: string;
}

export const docsMeta = docsMetaRaw as { sidebar: SidebarSection[]; pages: DocMeta[] };
export const diagnostics = diagnosticsRaw as DiagnosticRule[];
export const cliData = cliRaw as {
	commands: CliCommand[];
	exitStatuses: { command: string; statuses: string; meaning: string }[];
};
export const sdkMatrix = sdkMatrixRaw as {
	nativeProfiles: SdkProfile[];
	compatProfiles: CompatProfile[];
};

export function docHref(slug: string): string {
	return slug ? `/docs/${slug}` : '/docs';
}
