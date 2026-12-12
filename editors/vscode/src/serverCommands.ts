/**
 * The server-side commands, given a VS Code surface: the language server
 * implements them; these handlers give them entry points the editor can
 * reach (palette, editor context) and results a human can read.
 */
import * as vscode from 'vscode';
import type { LanguageClient } from 'vscode-languageclient/node';

type ClientGetter = () => LanguageClient | undefined;

/** Sends one `workspace/executeCommand` to the running server. */
async function serverCommand(getClient: ClientGetter, command: string, args: unknown[]): Promise<Record<string, unknown> | undefined> {
	const client = getClient();
	if (!client) {
		void vscode.window.showWarningMessage('Suspect language server is not running.');
		return undefined;
	}
	return client.sendRequest<Record<string, unknown>>('workspace/executeCommand', { command, arguments: args });
}

/** The active editor's document, when it is a file the server can have. */
function activeFile(): vscode.TextDocument | undefined {
	const editor = vscode.window.activeTextEditor;
	if (!editor || editor.document.uri.scheme !== 'file') {
		return undefined;
	}
	return editor.document;
}

function requireActiveFile(): vscode.TextDocument | undefined {
	const doc = activeFile();
	if (!doc) {
		void vscode.window.showWarningMessage('Open a file the Suspect server can see.');
	}
	return doc;
}

/** Shows a JSON result the way a human reads it: message first, then the document. */
async function showResultJson(result: Record<string, unknown> | undefined, title: string): Promise<void> {
	if (!result) {
		return;
	}
	const doc = await vscode.workspace.openTextDocument({
		content: `${JSON.stringify(result, null, 2)}\n`,
		language: 'json',
	});
	void vscode.window.showTextDocument(doc, { preview: true });
	void vscode.window.setStatusBarMessage(`${title} — result opened`, 4000);
}

/**
 * Server-advertised `workspace/executeCommand` ids this extension registers
 * its own palette/editor handlers for (each handler forwards to the server
 * and renders the result).
 */
export const SERVER_COMMANDS = [
	'suspect.showRefGraph',
	'suspect.breakingChanges',
	'suspect.contractCoverage',
	'suspect.runService',
	'suspect.verifyContract',
	'suspect.changeImpact',
	'suspect.generateExample',
	'suspect.extractSchema',
	'suspect.inlineSchema',
	'suspect.renderPreview',
] as const;

export type ServerCommand = (typeof SERVER_COMMANDS)[number];

/**
 * The workflow runner: advertised by the server for its code lenses, but
 * owned by the editor's picker/progress implementation (extension.ts).
 */
export const RUN_WORKFLOW_COMMAND = 'suspect.runWorkflow';

/**
 * Every server command id the extension registers itself. Sent as
 * `experimental.suspect.clientCommands` (protocol.ts), so the server leaves
 * them out of `executeCommandProvider`: vscode-languageclient registers each
 * listed id as a VS Code command, and a duplicate throws and aborts the
 * client start.
 */
export const EDITOR_OWNED_COMMANDS: ReadonlySet<string> = new Set<string>([RUN_WORKFLOW_COMMAND, ...SERVER_COMMANDS]);

/** Registers every server-command surface the extension owns. */
export function registerServerCommands(getClient: ClientGetter): vscode.Disposable[] {
	// Typed against SERVER_COMMANDS, so the handler table and the exported
	// list cannot drift: a missing or extra id is a compile error.
	const handlers: Record<ServerCommand, (...args: unknown[]) => Promise<void>> = {
		// --- workspace reports ---
		'suspect.showRefGraph': async () => {
			const result = await serverCommand(getClient, 'suspect.showRefGraph', []);
			const mermaid = result?.mermaid;
			if (typeof mermaid !== 'string') {
				return;
			}
			const doc = await vscode.workspace.openTextDocument({ content: `\`\`\`mermaid\n${mermaid}\n\`\`\`\n`, language: 'markdown' });
			void vscode.window.showTextDocument(doc, { preview: true });
		},
		'suspect.breakingChanges': async () => {
			const document = activeFile();
			const result = await serverCommand(getClient, 'suspect.breakingChanges', document ? [document.uri.toString()] : []);
			if (!result) {
				return;
			}
			const count = result.breaking_changes;
			const baseline = result.baseline ?? 'HEAD~1';
			if (result.status === 'unknown' || typeof count !== 'number') {
				const reason = Array.isArray(result.errors) ? result.errors[0] : undefined;
				const message = `Suspect: compatibility vs ${baseline} is unknown. ${reason ?? 'Review the unresolved findings.'}`;
				if (await vscode.window.showWarningMessage(message, 'Full Report') === 'Full Report') {
					await showResultJson(result, 'Breaking changes');
				}
			} else if (count > 0) {
				const message = `Suspect: ${count} compatibility finding(s) vs ${baseline}.`;
				if (await vscode.window.showWarningMessage(message, 'Full Report') === 'Full Report') {
					await showResultJson(result, 'Breaking changes');
				}
			} else {
				void vscode.window.showInformationMessage(`Suspect: no breaking changes found vs ${baseline}.`);
			}
		},
		'suspect.contractCoverage': async () => {
			const result = await serverCommand(getClient, 'suspect.contractCoverage', []);
			if (result?.operations === undefined) {
				return;
			}
			const { operations, uncovered } = result as { operations: number; uncovered: number };
			const covered = operations - uncovered;
			void vscode.window.showInformationMessage(
				`Suspect: ${covered}/${operations} operations covered by workflows; ${uncovered} uncovered.`,
			);
		},
		'suspect.runService': async () => {
			const result = await serverCommand(getClient, 'suspect.runService', []);
			await showResultJson(result, 'Service gate');
		},

		// --- per-document checks ---
		'suspect.verifyContract': async () => {
			const doc = requireActiveFile();
			if (!doc) {
				return;
			}
			const result = await serverCommand(getClient, 'suspect.verifyContract', [doc.uri.fsPath]);
			if (result?.current === undefined) {
				return;
			}
			if (result.current) {
				void vscode.window.showInformationMessage('Suspect: contract package is current.');
			} else {
				void vscode.window
					.showWarningMessage('Suspect: contract package is stale — run `suspect gen contract`.', 'Run Now')
					.then((choice) => {
						if (choice === 'Run Now') {
							const terminal = vscode.window.createTerminal('suspect gen contract');
							const out = typeof result.package === 'string' ? ` --output ${shellQuote(result.package)}` : '';
							terminal.sendText(`suspect gen contract ${shellQuote(doc.uri.fsPath)}${out}`);
							terminal.show();
						}
					});
			}
		},
		'suspect.changeImpact': async () => {
			const editor = vscode.window.activeTextEditor;
			if (!editor) {
				return;
			}
			const { line, character } = editor.selection.active;
			const args = [editor.document.uri.toString(), { line, character }];
			const result = await serverCommand(getClient, 'suspect.changeImpact', args);
			if (typeof result?.summary !== 'string') {
				return;
			}
			const choice = await vscode.window.showInformationMessage(`Suspect: ${result.summary}`, 'Full Report', 'Include Recording…');
			if (choice === 'Full Report') {
				await showResultJson(result, 'Change impact');
			} else if (choice === 'Include Recording…') {
				const [recording] = await vscode.window.showOpenDialog({
					canSelectMany: false,
					openLabel: 'Include Traffic Counts',
					title: 'Choose a Suspect recording in this workspace',
					filters: { 'Suspect Cassette': ['scj'] },
				}) ?? [];
				if (recording) {
					const report = await serverCommand(getClient, 'suspect.changeImpact', [...args, { cassette: recording.fsPath }]);
					await showResultJson(report, 'Change impact');
				}
			}
		},

		// --- refactors: the server applies the edits ---
		'suspect.generateExample': async () => {
			const editor = vscode.window.activeTextEditor;
			if (!editor) {
				return;
			}
			const result = await serverCommand(getClient, 'suspect.generateExample', [
				editor.document.uri.toString(),
				editor.selection.active.line,
				editor.selection.active.character,
			]);
			if (result && typeof result.yaml === 'string') {
				void vscode.window.setStatusBarMessage('Suspect: example inserted', 4000);
			}
		},
		'suspect.extractSchema': async () => {
			const editor = vscode.window.activeTextEditor;
			if (!editor) {
				return;
			}
			const name = await vscode.window.showInputBox({
				prompt: 'Component schema name (blank: derive from the selection)',
				placeHolder: 'PetSchema',
			});
			if (name === undefined) {
				return;
			}
			const args = [editor.document.uri.toString(), docOffset(editor)];
			if (name.length > 0) {
				args.push(name);
			}
			await serverCommand(getClient, 'suspect.extractSchema', args);
		},
		'suspect.inlineSchema': async () => {
			const editor = vscode.window.activeTextEditor;
			if (!editor) {
				return;
			}
			await serverCommand(getClient, 'suspect.inlineSchema', [
				editor.document.uri.toString(),
				docOffset(editor),
			]);
		},
		'suspect.renderPreview': async () => {
			const doc = requireActiveFile();
			if (!doc) {
				return;
			}
			const preset = await vscode.window.showQuickPick(
				[{ label: 'docs-md', description: 'Markdown documentation' }],
				{ placeHolder: 'Preview preset' },
			);
			if (!preset) {
				return;
			}
			await serverCommand(getClient, 'suspect.renderPreview', [doc.uri.toString(), preset.label]);
		},
	};
	return SERVER_COMMANDS.map((command) => vscode.commands.registerCommand(command, handlers[command]));
}

/** UTF-16 offset of the cursor — the position the server's refactor plans anchor on. */
function docOffset(editor: vscode.TextEditor): number {
	return editor.document.offsetAt(editor.selection.active);
}

/**
 * The admission review for the document about to be generated from:
 * `suspect/generationContract` on the server, mapped to a go/no-go.
 */
export async function generationContract(
	getClient: ClientGetter,
	uri: vscode.Uri,
): Promise<{ admissible: boolean; refusals: number; findings: unknown[] } | undefined> {
	const client = getClient();
	if (!client) {
		return undefined;
	}
	const result = await client.sendRequest<{ admissible?: boolean; refusals?: number; findings?: unknown[] }>(
		'suspect/generationContract',
		{ uri: uri.toString() },
	);
	if (result?.admissible === undefined) {
		return undefined;
	}
	return {
		admissible: result.admissible,
		refusals: result.refusals ?? 0,
		findings: result.findings ?? [],
	};
}

/** Quotes one argument for the integrated terminal's shell. */
export function shellQuote(arg: string): string {
	if (/^[\w@%+=:,./-]+$/.test(arg)) return arg;
	return process.platform === 'win32' ? `"${arg.replace(/"/g, '""')}"` : `'${arg.replace(/'/g, `'\\''`)}'`;
}
