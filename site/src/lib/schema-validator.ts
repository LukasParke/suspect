export interface SchemaInput {
	schema: string;
	body: string;
	strictFormat: boolean;
}

export type SchemaResult =
	| { error: string }
	| { violations: { pointer: string; message: string }[] };

interface ValidatorExports extends WebAssembly.Exports {
	memory: WebAssembly.Memory;
	input: (length: number) => number;
	check: (schemaLength: number, strictFormat: number) => number;
	output: () => number;
}

export function validateResponse(module: WebAssembly.Module, input: SchemaInput): SchemaResult {
	const encoder = new TextEncoder();
	const schema = encoder.encode(input.schema);
	const body = encoder.encode(input.body);
	const length = schema.length + body.length;
	if (length > 256 * 1024) return { error: 'Use up to 256 KiB of schema and response JSON.' };

	const unavailable = () => {
		throw new Error('System calls are not available in the playground.');
	};
	const instance = new WebAssembly.Instance(module, {
		wasi_snapshot_preview1: {
			random_get(pointer: number, size: number) {
				crypto.getRandomValues(new Uint8Array(validator.memory.buffer, pointer, size));
				return 0;
			},
			environ_get: unavailable,
			environ_sizes_get: unavailable,
			fd_close: unavailable,
			fd_seek: unavailable,
			fd_write: unavailable,
			proc_exit: unavailable
		}
	});
	const validator = instance.exports as ValidatorExports;
	const address = validator.input(length);
	const bytes = new Uint8Array(validator.memory.buffer, address, length);
	bytes.set(schema);
	bytes.set(body, schema.length);
	const size = validator.check(schema.length, Number(input.strictFormat));
	const result = new Uint8Array(validator.memory.buffer, validator.output(), size);
	return JSON.parse(new TextDecoder().decode(result));
}
