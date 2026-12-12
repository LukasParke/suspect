import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { validateResponse } from '../src/lib/schema-validator.ts';

const wasm = new URL('./target/wasm32-wasip1/release/suspect_playground.wasm', import.meta.url);
const validator = new WebAssembly.Module(readFileSync(wasm));

function check(schema, body, strictFormat = true) {
	return validateResponse(validator, { schema: JSON.stringify(schema), body, strictFormat });
}

test('array constraints, boolean schemas and composition use the shared compiler', () => {
	assert.match(check({ type: 'array', minItems: 1 }, '[]').violations[0].message, /minimum 1/);
	assert.equal(check({ uniqueItems: true }, '[1, 1.0]').violations.length, 1);
	assert.equal(check(false, 'true').violations.length, 1);
	assert.equal(check({ oneOf: [{ type: 'integer' }, { minimum: 1 }] }, '2').violations.length, 1);
});

test('preserves UTF-8 input and returns nested instance pointers', () => {
	const schema = {
		items: { $ref: '#/$defs/entry' },
		$defs: { entry: { properties: { 'café': { type: 'integer' } } } }
	};
	assert.equal(check(schema, '[{"café":"42"}]').violations[0].pointer, '/0/café');
	assert.deepEqual(check(schema, '[{"café":42}]'), { violations: [] });
});

test('never rounds input through a JavaScript number', () => {
	assert.equal(check({ minimum: 10 }, '9.99999999999999999999999').violations.length, 1);
});

test('response direction and strict format match native conformance', () => {
	const schema = { required: ['password'], properties: { password: { writeOnly: true } } };
	assert.deepEqual(check(schema, '{}'), { violations: [] });
	assert.deepEqual(check({ format: 'email' }, '"invalid"', false), { violations: [] });
	assert.equal(check({ format: 'email' }, '"invalid"', true).violations.length, 1);
});

test('malformed input, unresolved references and oversized payloads are never success', () => {
	assert.match(check({}, '{').error, /Response JSON/);
	assert.match(check({ type: 'invalid' }, '{}').error, /could not be compiled/);
	assert.match(check({ $schema: 'https://example.invalid/other' }, '{}').error, /dialect/);
	assert.match(check({ not: { $ref: 'other.json' } }, '{}').error, /external schema/);
	assert.match(check({}, ' '.repeat(256 * 1024)).error, /256 KiB/);
});
