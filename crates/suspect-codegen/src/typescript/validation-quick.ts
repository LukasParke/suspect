// A quick yes-or-no check, to accept a value that matches its schema.
//
// The full engine keeps findings, paths, evaluated locations and exact budgets
// for each step. Most values match, and then nobody reads any of that. So a
// schema first becomes plain functions that only answer whether a value matches.
// A codec takes "yes" from here. For any other answer it runs the full engine
// from the start, so findings and failures always come from there.
import { JsonNumber, type WireJsonValue } from './json.js';
import { matchesCompiledPattern, type CompiledPattern } from './pattern.js';
import type { ValidationCheck, ValidationNode, ValidationProgram, ValidationSource } from './validation.js';

type Test = (value: WireJsonValue) => boolean;
/** @internal True or false, or undefined if only the full engine can answer. */
export type QuickCheck = (source: ValidationSource, value: WireJsonValue) => boolean | undefined;
/** The full rules for one instruction that has no nested schemas. */
type Fallback = (check: ValidationCheck, value: WireJsonValue) => boolean;

const token = JsonNumber.prototype.toString;
const isNumber = JsonNumber.is;
const own = Object.prototype.hasOwnProperty;
const isObject = (value: WireJsonValue): value is { [key: string]: WireJsonValue } =>
    typeof value === 'object' && value !== null && !Array.isArray(value) && !isNumber(value);
const key = (source: ValidationSource): string => `${source.document}#${source.pointer}`;

/** The value of a number in plain integer notation, or undefined for other notations. */
export function wholeNumber(text: string): number | undefined {
    if (text.length > 15) return undefined;
    for (let at = text.charCodeAt(0) === 45 ? 1 : 0; at < text.length; at++) {
        const code = text.charCodeAt(at);
        if (code < 48 || code > 57) return undefined;
    }
    // "-0" is zero.
    return Number(text) || 0;
}

/** @internal Compiles each schema when a value first reaches it. */
export function quickCheck(program: ValidationProgram, fallback: () => Fallback): QuickCheck | undefined {
    const { limits, nodes } = program;
    // With smaller budgets than these, each step and each digit counts.
    if (Math.min(limits.maxEvaluationSteps, limits.maxEqualitySteps) < 1 << 20 || limits.maxNumberBytes < 300) return undefined;
    const tests: (Test | undefined)[] = [];
    let places: Map<string, number> | undefined;
    let steps = 0;
    let full: Fallback | undefined;

    const undecided = (): never => { throw new Error('undecided'); };
    // A schema can test one value many times. This counts the visits that can
    // multiply, so the total work stays within the budget.
    const spend = (amount: number): void => { if ((steps -= amount) < 0) undecided(); };
    const spendOne = (): void => spend(1);
    const matches = (pattern: CompiledPattern, text: string): boolean => matchesCompiledPattern(pattern, text, spendOne);
    const exactly = (check: ValidationCheck, value: WireJsonValue): boolean => (full ??= fallback())(check, value);
    const test = (index: number): Test => tests[index] ??= compile(nodes[index]!);

    function compile(node: ValidationNode): Test {
        // A type test is cheap and rejects most wrong branches, so it goes first.
        const all = [...node.checks.filter(check => check.op === 'type'), ...node.checks.filter(check => check.op !== 'type')].map(check => instruction(check, node));
        if (all.length === 0) return () => true;
        const [first, second] = all as [Test, Test];
        if (all.length === 1) return first;
        if (all.length === 2) return value => first(value) && second(value);
        return value => {
            for (const one of all) if (!one(value)) return false;
            return true;
        };
    }
    function type(check: Extract<ValidationCheck, { op: 'type' }>): Test {
        const allowed = new Set<string>(check.types);
        if (allowed.size === 1) switch (check.types[0]) {
            case 'string': return value => typeof value === 'string';
            case 'boolean': return value => typeof value === 'boolean';
            case 'object': return isObject;
            case 'array': return Array.isArray;
        }
        const anyNumber = allowed.has('number'), integer = allowed.has('integer');
        return value => {
            if (value === null) return allowed.has('null');
            if (typeof value !== 'object') return allowed.has(typeof value);
            if (isNumber(value)) return anyNumber || integer && (wholeNumber(token.call(value)) !== undefined || exactly(check, value));
            return allowed.has(Array.isArray(value) ? 'array' : 'object');
        };
    }
    function literals(check: ValidationCheck, values: readonly WireJsonValue[]): Test {
        const plain = new Set(values.filter(value => value === null || typeof value !== 'object'));
        const others = plain.size !== values.length;
        return value => value === null || typeof value !== 'object' ? plain.has(value) : others && exactly(check, value);
    }
    /** Runs a test for the members of an object. */
    function members(visit: (name: string, item: WireJsonValue) => boolean): Test {
        return value => {
            if (!isObject(value)) return true;
            const names = Object.keys(value);
            spend(names.length + 1);
            for (const name of names) if (!visit(name, value[name]!)) return false;
            return true;
        };
    }
    function instruction(check: ValidationCheck, node: ValidationNode): Test {
        switch (check.op) {
            case 'always': return () => check.value;
            case 'type': return type(check);
            case 'enum': return literals(check, check.values);
            case 'const': return literals(check, [check.value]);
            case 'multipleOf': return value => !isNumber(value) || exactly(check, value);
            case 'uniqueItems': return value => !Array.isArray(value) || exactly(check, value);
            case 'bound': {
                const limit = wholeNumber(check.value);
                return value => {
                    if (!isNumber(value)) return true;
                    const number = wholeNumber(token.call(value));
                    if (number === undefined || limit === undefined) return exactly(check, value);
                    return number === limit ? !check.exclusive : number < limit === check.maximum;
                };
            }
            case 'count': {
                const limit = wholeNumber(check.value);
                const size = (value: WireJsonValue): number | undefined => {
                    switch (check.target) {
                        case 'string': return typeof value === 'string' ? [...value].length : undefined;
                        case 'array': return Array.isArray(value) ? value.length : undefined;
                        case 'object': return isObject(value) ? Object.keys(value).length : undefined;
                    }
                };
                return value => {
                    if (limit === undefined) return exactly(check, value);
                    const count = size(value);
                    return count === undefined || (check.maximum ? count <= limit : count >= limit);
                };
            }
            case 'pattern': return value => typeof value !== 'string' || matches(check.program, value);
            case 'required': return value => {
                if (isObject(value)) for (const name of check.names) if (!own.call(value, name)) return false;
                return true;
            };
            case 'dependentRequired': return value => {
                if (isObject(value)) for (const [trigger, names] of check.dependencies) {
                    if (own.call(value, trigger)) for (const name of names) if (!own.call(value, name)) return false;
                }
                return true;
            };
            case 'dependentSchemas': return value => {
                if (isObject(value)) for (const { name, target } of check.dependencies) {
                    spend(1);
                    if (own.call(value, name) && !test(target)(value)) return false;
                }
                return true;
            };
            case 'properties': {
                const targets = new Map(check.properties.map(property => [property.name, property.target]));
                return members((name, item) => {
                    const target = targets.get(name);
                    return target === undefined || test(target)(item);
                });
            }
            case 'additionalProperties': case 'additionalPropertiesWithPatterns': {
                const declared = new Set(check.declared);
                const patterns = check.op === 'additionalProperties' ? [] : node.checks.flatMap(other => other.op === 'patternProperties' ? other.patterns : []);
                return members((name, item) => declared.has(name) || patterns.some(([, pattern]) => matches(pattern, name)) || test(check.target)(item));
            }
            case 'patternProperties':
                return members((name, item) => check.patterns.every(([, pattern, target]) => !matches(pattern, name) || test(target)(item)));
            case 'propertyNames': return members(name => test(check.target)(name));
            case 'items': return value => {
                if (!Array.isArray(value)) return true;
                spend(value.length + 1);
                const item = test(check.target);
                for (let index = check.start; index < value.length; index++) if (!item(value[index]!)) return false;
                return true;
            };
            case 'prefixItems': return value => {
                if (!Array.isArray(value)) return true;
                spend(check.targets.length + 1);
                return check.targets.every((target, index) => index >= value.length || test(target)(value[index]!));
            };
            case 'contains': {
                const least = check.minimum === null ? 1 : wholeNumber(check.minimum), most = check.maximum === null ? Infinity : wholeNumber(check.maximum);
                return value => {
                    if (!Array.isArray(value)) return true;
                    if (least === undefined || most === undefined) return undecided();
                    spend(value.length + 1);
                    let count = 0;
                    for (const item of value) if (test(check.target)(item)) count++;
                    return count >= least && count <= most;
                };
            }
            case 'ref': return value => test(check.target)(value);
            case 'allOf': case 'anyOf': case 'oneOf': {
                const { op, targets } = check;
                return value => {
                    spend(targets.length);
                    let count = 0;
                    for (const target of targets) {
                        // The other branches still run: one that can't finish is a
                        // failure, also when this one matches.
                        if (test(target)(value)) count++;
                        else if (op === 'allOf') return false;
                    }
                    return op === 'allOf' || (op === 'anyOf' ? count > 0 : count === 1);
                };
            }
            case 'not': return value => { spend(1); return !test(check.target)(value); };
            case 'if': return value => {
                spend(2);
                const target = test(check.condition)(value) ? check.thenTarget : check.elseTarget;
                return target === null || test(target)(value);
            };
            // These need evaluated locations or a dynamic scope.
            default: return undecided;
        }
    }
    return (source, value) => {
        if (places === undefined) {
            places = new Map();
            for (const [index, node] of nodes.entries()) if (node !== undefined) places.set(key(node.source), index);
        }
        const index = places.get(key(source));
        if (index === undefined) return undefined;
        steps = limits.maxEvaluationSteps;
        try { return test(index)(value); }
        // Also a stack overflow: the full engine names the schema that recurses.
        catch { return undefined; }
    };
}
