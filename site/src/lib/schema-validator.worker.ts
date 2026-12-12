import { validateResponse, type SchemaInput } from './schema-validator';
import wasmUrl from '../../validator/target/wasm32-wasip1/release/suspect_playground.wasm?url';

async function loadValidator() {
	const response = await fetch(wasmUrl);
	if (!response.ok) throw new Error('Could not load the validator.');
	return WebAssembly.compile(await response.arrayBuffer());
}

let validator: Promise<WebAssembly.Module> | undefined;

self.onmessage = async ({ data }: MessageEvent<{ id: number; input: SchemaInput }>) => {
	const { id, input } = data;
	try {
		validator ??= loadValidator();
		self.postMessage({ id, result: validateResponse(await validator, input) });
	} catch {
		validator = undefined;
		self.postMessage({ id, result: { error: 'The Rust validator could not run. Retry or use the CLI.' } });
	}
};
