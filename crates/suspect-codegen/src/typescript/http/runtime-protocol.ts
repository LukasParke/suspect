import { stringifyJson } from './json.js';
import type { ApiResponse, CallOptions, ClientOptions as TransportOptions, CredentialValue, MediaPlan, OperationDescriptor, RuntimeLimits } from './http/types.js';
import { ApiError, BodyReader, Control, RuntimeError, budget, byteLength, copyBytes, isBytes, cancelBody, capture, decodeJson, decodeUtf8, encodeJson, utf8Length, errorSnapshot, freezeMetadata, inputHint, isSdkError, limitBytes, objectData, plainObject, requestFailure, responseFailure, validatedWire } from './http/common.js';
import { canonicalMedia, forbiddenBody, parseMedia, selectMedia, selectResponse } from './http/media.js';
import { decodeForm, decodeMultipart, encodeForm, encodeMultipart } from './http/parts.js';
import { credentials, serverURL, setHeader } from './http/security.js';
import { encodeItems, streamItems } from './http/streams.js';
import { decodeHeaders, percentEncode, scalarText, scalarWire, serialize } from './http/wire.js';
import { parseUriReference } from './uri.js';

export type { ApiResponse, AuthorizationCredential, BasicCredential, BinaryPart, CallOptions, Credential, CredentialContext, CredentialProvider, CredentialRequirement, DeclaredApiError, Fetch, LinkMetadata, Located, MediaBody, OAuthFlow, Part, Provenance, ReadonlyBytes, ReadonlyResponseData, ResponseDecodingError, SdkError, SdkFailureKind, ServerChoice, ServerPlan, SourceLocation, UnexpectedResponseError } from './http/types.js';
export { freezeMetadata, isApiError, isDeclaredApiError, isSdkError, once } from './http/common.js';
export type { CredentialValue, Location } from './http/types.js';

/** Runtime options; generated clients retain literal scheme names and narrower credential types. */
export interface ClientOptions<Scheme extends string = string, Auth extends object = Readonly<Record<Scheme, CredentialValue>>> extends TransportOptions<Auth> {}

function limitsFor(descriptor: OperationDescriptor<unknown>, client: TransportOptions<object>): RuntimeLimits {
    const limits = descriptor.limits, source = descriptor.source;
    return {
        response: budget(client.maxResponseBytes, limits.response, 'maxResponseBytes', source),
        request: budget(client.maxRequestBytes, limits.request, 'maxRequestBytes', source),
        part: budget(client.maxPartBytes, limits.part, 'maxPartBytes', source),
        streamItem: budget(client.maxStreamItemBytes, limits.streamItem, 'maxStreamItemBytes', source),
        streamBuffer: budget(client.maxStreamBufferBytes, limits.streamBuffer, 'maxStreamBufferBytes', source),
        streamItems: budget(client.maxStreamItems, limits.streamItems, 'maxStreamItems', source),
    };
}

const MAX_TIMER = 2 ** 31 - 1;
function timeoutFor(descriptor: OperationDescriptor<unknown>, client: TransportOptions<object>, call: CallOptions): number | null {
    const value = call.timeoutMs === undefined ? client.timeoutMs === undefined ? 30_000 : client.timeoutMs : call.timeoutMs;
    if (value === null || Number.isSafeInteger(value) && value > 0 && value <= MAX_TIMER) return value;
    throw new RuntimeError('request-representation', `timeoutMs must be null or a whole number from 1 to ${MAX_TIMER}`, descriptor.source, descriptor.source);
}
function retriesFor(descriptor: OperationDescriptor<unknown>, client: TransportOptions<object>, call: CallOptions): number {
    const chosen = call.maxRetries ?? client.maxRetries;
    if (chosen !== undefined && !(Number.isInteger(chosen) && chosen >= 0 && chosen <= 10)) {
        throw new RuntimeError('request-representation', 'maxRetries must be a whole number from 0 to 10', descriptor.source, descriptor.source);
    }
    return descriptor.retries === null ? 0 : chosen ?? descriptor.retries;
}
const TEMPORARY: ReadonlySet<number> = new Set([408, 429, 500, 502, 503, 504]);
/** Milliseconds until the next attempt, or undefined when the outcome is final. */
function retryDelay(attempt: number, response: Response | undefined): number | undefined {
    if (response !== undefined) {
        if (!TEMPORARY.has(response.status)) return undefined;
        const stated = response.headers.get('retry-after')?.trim();
        if (stated) {
            const wait = /^[0-9]+$/.test(stated) ? Number(stated) * 1000 : Date.parse(stated) - Date.now();
            // A server that asks for more than a minute gets its answer to the caller.
            if (wait > 60_000) return undefined;
            if (wait >= 0) return wait;
        }
    }
    // Half to all of 0.5, 1, 2, 4 and then 8 seconds: clients that failed together don't come back together.
    return Math.min(8000, 500 * 2 ** attempt) * (0.5 + Math.random() / 2);
}

/** Runtime-discovered language version, degrading to `unknown` without omission. */
function languageVersion(): string {
    const globalProcess = (globalThis as { process?: { versions?: { node?: string } } }).process;
    if (typeof globalProcess?.versions?.node === 'string') return `node/${globalProcess.versions.node}`;
    return 'unknown';
}

/** Validate a caller-supplied application identifier: `<name>` or `<name>/<version>`, RFC 9110 tokens. */
function applicationIdentity(value: string): string {
    const token = "[A-Za-z0-9!#$%&'*+.^`|~-]+";
    if (value.length > 128 || !(new RegExp(`^${token}(/${token})?$`)).test(value) || value.split('/').length > 2) {
        throw new TypeError('applicationId must be <name> or <name>/<version> of RFC 9110 tokens, e.g. "acme-chatbot/7"');
    }
    return value;
}

/** ua/v1 automatic attribution; explicit caller values win, `null` suppresses. */
function resolveUserAgent(descriptor: OperationDescriptor<unknown>, client: TransportOptions<object>): string | null {
    if (client.userAgent === null) return null;
    if (typeof client.userAgent === 'string') return client.userAgent;
    const plan = descriptor.attribution;
    if (plan === null || plan === undefined) return null;
    let identity = `${plan.sdk_name}/${plan.sdk_version}`;
    if (client.applicationId !== undefined) identity = applicationIdentity(client.applicationId);
    return `suspect/${plan.suspect_version} ${identity} (${plan.language}/${languageVersion()}; openapi/${plan.spec_version})`;
}
async function encodeBody(value: unknown, media: MediaPlan, contentType: string, descriptor: OperationDescriptor<unknown>, limits: RuntimeLimits, control: Control): Promise<{ body: string | ArrayBuffer; contentType: string }> {
    const source = media.source.terminal.source;
    const representation = media.representation;
    let bytes: Uint8Array;
    try {
        switch (representation.kind) {
            case 'json': {
                const text = encodeJson(value, descriptor, representation.codec, source, limits.request);
                limitBytes(utf8Length(text), limits.request, descriptor.source, source, 'JSON request');
                return { body: text, contentType };
            }
            case 'text': {
                const wire = representation.codec === null ? value : validatedWire(value, descriptor, representation.codec, limits.request);
                const text = scalarText(wire as Parameters<typeof scalarText>[0], representation.scalar);
                limitBytes(utf8Length(text), limits.request, descriptor.source, source, 'text request');
                return { body: text, contentType };
            }
            case 'binary': {
                if (!isBytes(value)) throw new TypeError('binary body must be in-memory Uint8Array bytes');
                limitBytes(byteLength(value), Math.min(limits.request, representation.bytes.max_bytes), descriptor.source, source, 'binary request');
                bytes = copyBytes(value); break;
            }
            case 'form': bytes = encodeForm(value, representation.form, descriptor, limits); break;
            case 'multipart': {
                const encoded = encodeMultipart(value, representation.multipart, contentType, descriptor, limits);
                return { body: encoded.bytes.buffer as ArrayBuffer, contentType: encoded.contentType };
            }
            case 'stream': bytes = await encodeItems(value, representation.stream, descriptor, limits, control); break;
        }
        limitBytes(bytes.byteLength, limits.request, descriptor.source, source, 'request body');
        return { body: bytes.buffer as ArrayBuffer, contentType };
    } catch (error) { throw requestFailure(error, descriptor.source, source, 'request body'); }
}
function decodeBody(bytes: Uint8Array, media: MediaPlan, contentType: string, descriptor: OperationDescriptor<unknown>, limits: RuntimeLimits): unknown {
    const source = media.source.terminal.source, representation = media.representation;
    try {
        switch (representation.kind) {
            case 'json': return decodeJson(decodeUtf8(bytes), descriptor, representation.codec, source);
            case 'text': {
                const wire = scalarWire(decodeUtf8(bytes), representation.scalar);
                return representation.codec === null ? wire : decodeJson(stringifyJson(wire), descriptor, representation.codec, source);
            }
            case 'binary': limitBytes(bytes.byteLength, representation.bytes.max_bytes, descriptor.source, source, 'binary response'); return bytes;
            case 'form': return decodeForm(bytes, representation.form, descriptor, limits);
            case 'multipart': return decodeMultipart(bytes, representation.multipart, contentType, descriptor, limits);
            case 'stream': throw new TypeError('streaming representation requires its native item iterator');
        }
    } catch (error) { throw responseFailure(error, descriptor.source, source); }
}

/** Executes one source-planned exchange with pull-driven streaming. Only an operation that is safe to send twice is repeated. */
export async function executeOperation<I, S>(descriptor: OperationDescriptor<I>, input: I, client: TransportOptions<object> = {}, call: CallOptions = {}): Promise<S> {
    const control = new Control(descriptor.source, call.signal);
    let response: Response | undefined;
    let streamOwnsControl = false;
    try {
        control.check();
        const retries = retriesFor(descriptor, client, call);
        const timeout = timeoutFor(descriptor, client, call);
        if (timeout !== null) control.limit(timeout);
        let data: Record<string, unknown>;
        try {
            data = objectData(input);
        } catch (error) { throw new RuntimeError('request-validation', 'operation input must have only declared own data members', descriptor.source, descriptor.source, error); }
        // The name is code the caller wrote, so it helps and gives nothing away.
        const undeclared = Object.keys(data).find(key => !descriptor.inputMembers.includes(key));
        if (undeclared !== undefined) throw new RuntimeError('request-validation', `the operation has no input named ${JSON.stringify(undeclared.slice(0, 64))}; ${inputHint(undeclared, descriptor.inputMembers)}`, descriptor.source, descriptor.source);
        const limits = limitsFor(descriptor, client);
        const captureMaximum = budget(client.maxErrorCaptureBytes, 64 * 1024, 'maxErrorCaptureBytes', descriptor.source);
        const headers = new Headers();
        const userAgent = resolveUserAgent(descriptor, client);
        if (userAgent !== null && !headers.has('user-agent')) headers.set('user-agent', userAgent);
        const query: string[] = [], cookies: string[] = [];
        let path = descriptor.wire.path;
        for (let index = 0; index < descriptor.wire.parameters.length; index++) {
            const parameter = descriptor.wire.parameters[index]!;
            const source = parameter.source.terminal.source;
            const value = data[descriptor.parameterMembers[index]!];
            if (value === undefined) {
                if (parameter.required) throw new RuntimeError('request-validation', `required ${parameter.location} parameter ${parameter.name} is absent`, descriptor.source, source);
                continue;
            }
            const wire = validatedWire(value, descriptor, parameter.codec, limits.request);
            // Preserve the original SDK's optional empty form-array convenience.
            if (!parameter.required && parameter.location === 'query' && parameter.serialization.kind === 'style' && parameter.serialization.style === 'form' && parameter.serialization.shape.kind === 'array' && Array.isArray(wire) && wire.length === 0) continue;
            let text: string;
            try {
                if (parameter.location === 'querystring' && parameter.content_media?.representation.kind === 'form') {
                    text = decodeUtf8(encodeForm(wire, parameter.content_media.representation.form, descriptor, limits, false));
                } else text = serialize(parameter.name, parameter.location, parameter.serialization, wire);
                if (parameter.location === 'querystring') limitBytes(utf8Length(text), limits.request, descriptor.source, source, 'encoded querystring');
            }
            catch (error) { throw new RuntimeError('request-representation', `parameter ${parameter.name} has no unambiguous wire representation`, descriptor.source, source, error); }
            if (parameter.location === 'path') path = path.replaceAll(`{${parameter.name}}`, text);
            else if (parameter.location === 'query' || parameter.location === 'querystring') query.push(text);
            else if (parameter.location === 'cookie') cookies.push(text);
            else setHeader(headers, parameter.name, text, descriptor.source, source);
        }
        const { parameters = {} } = client as { readonly parameters?: Readonly<Record<string, unknown>> };
        for (const { member, name, required } of descriptor.wire.client_parameters ?? []) {
            const value = parameters[member];
            if (typeof value === 'string') setHeader(headers, name, value, descriptor.source, descriptor.source);
            else if (value !== undefined) throw new RuntimeError('request-validation', `the client parameter ${member} must be a string`, descriptor.source, descriptor.source);
            else if (required) throw new RuntimeError('request-validation', `${descriptor.operationId} needs the client parameter ${member}: createClient({ parameters: { ${member} } })`, descriptor.source, descriptor.source);
        }
        const accepts = [...new Set(descriptor.wire.responses.flatMap(response => response.media.map(media => canonicalMedia(media.media_type))))];
        if (accepts.length !== 0) setHeader(headers, 'Accept', accepts.join(', '), descriptor.source, descriptor.source);
        const effectiveServerURL = serverURL(descriptor, client, call);
        let target: string;
        try {
            if (/[{}\\?#]/.test(path)) throw new TypeError('operation route contains an unbound template or unsafe delimiter');
            const base = parseUriReference(effectiveServerURL);
            const wanted = percentEncode(`${base.path.replace(/\/$/, '')}/${path.replace(/^\//, '')}`, 'reserved-expansion');
            target = `${base.scheme}://${base.authority}${wanted}`;
        } catch (error) { throw new RuntimeError('request-representation', 'operation path cannot be represented unchanged', descriptor.source, descriptor.source, error); }
        await credentials(descriptor, client, call, control, headers, query, cookies, effectiveServerURL);
        if (cookies.length !== 0) setHeader(headers, 'Cookie', cookies.join('; '), descriptor.source, descriptor.source);
        if (query.length !== 0) {
            target += `?${query.join('&')}`;
        }
        let body: string | ArrayBuffer | undefined;
        const bodyPlan = descriptor.wire.body;
        if (bodyPlan !== null) {
            let value = data.body;
            if (value === undefined && bodyPlan.required) throw new RuntimeError('request-validation', 'required request body is absent', descriptor.source, bodyPlan.source.terminal.source);
            if (value !== undefined) {
                let contentType: string;
                try {
                    if (descriptor.taggedBody) {
                        const choice = objectData(value);
                        if (!Object.hasOwn(choice, 'data') || typeof choice.contentType !== 'string' || Object.keys(choice).some(key => !['data','contentType','mediaType'].includes(key))) throw new TypeError('body media choice requires contentType and data');
                        contentType = choice.contentType; value = choice.data;
                    } else contentType = canonicalMedia(bodyPlan.media[0]!.media_type);
                    const media = selectMedia(bodyPlan.media, parseMedia(contentType));
                    if (media === undefined) throw new TypeError('request Content-Type does not match any declared representation');
                    if (descriptor.taggedBody) {
                        const choice = objectData(data.body);
                        if (media.media_type.range.kind !== 'concrete' && choice.mediaType === undefined || choice.mediaType !== undefined && choice.mediaType !== canonicalMedia(media.media_type)) {
                            throw new TypeError('wildcard bodies require their matched source mediaType; a broad declaration cannot bypass a more-specific codec');
                        }
                    }
                    const encoded = await encodeBody(value, media, contentType, descriptor, limits, control);
                    body = encoded.body;
                    setHeader(headers, 'Content-Type', encoded.contentType, descriptor.source, bodyPlan.source.terminal.source);
                } catch (error) { throw requestFailure(error, descriptor.source, bodyPlan.source.terminal.source, 'request body media choice'); }
            }
        }
        control.check();
        const transport = client.fetch ?? globalThis.fetch;
        if (typeof transport !== 'function') throw new RuntimeError('transport', 'no Fetch transport is available', descriptor.source, descriptor.source);
        const init: RequestInit = { method: descriptor.wire.method, headers, ...(body === undefined ? {} : { body }), signal: control.signal, redirect: 'error', credentials: 'omit' };
        if (client.fetch === undefined) {
            // Native browsers forbid Cookie and TRACE and may silently strip
            // headers. Detect that before transport instead of claiming success.
            try {
                const request = new Request(target, init);
                if (request.url !== target) throw new TypeError('native Fetch would normalize the exact server, route or query');
                if (request.method !== descriptor.wire.method) throw new TypeError(`native Fetch would normalize method ${descriptor.wire.method} to ${request.method}`);
                for (const [name, value] of headers) if (request.headers.get(name) !== value) throw new TypeError(`native Fetch cannot send declared header ${name}`);
            } catch (error) { throw new RuntimeError('request-representation', 'native Fetch cannot represent this URL, method, body or header; use a capable explicit transport', descriptor.source, descriptor.source, error); }
        }
        for (let attempt = 0; ; attempt++) {
            let failure: RuntimeError | undefined, final = false;
            try {
                const pending = transport(target, attempt === 0 ? init : { ...init, headers: new Headers(headers) });
                // A caller transport may ignore AbortSignal and resolve after the
                // public call rejects. Its body must still be cancelled.
                void pending.then(late => { if (control.signal.aborted) cancelBody(late, control.signal.reason); }, () => {});
                response = await control.race(pending);
            } catch (error) {
                if (isSdkError(error)) throw error;
                control.check();
                // Asking again does not help when the credentials could not be renewed.
                final = typeof error === 'object' && error !== null && 'suspectAuthError' in error;
                failure = new RuntimeError('transport', 'the request failed', descriptor.source, descriptor.source, error);
            }
            control.check();
            const delay = attempt < retries && !final ? retryDelay(attempt, response) : undefined;
            if (delay === undefined || !control.allows(delay)) {
                if (failure !== undefined) throw failure;
                break;
            }
            if (response !== undefined) { cancelBody(response); response = undefined; }
            await control.wait(delay);
        }
        if (response === undefined) throw new RuntimeError('transport', 'the transport returned no response', descriptor.source, descriptor.source);
        const selected = selectResponse(descriptor.wire, response.status);
        const source = selected?.source.terminal.source ?? descriptor.source;
        const suppressed = forbiddenBody(descriptor.wire.method, response.status);
        const rawContentType = response.headers.get('content-type');
        let media: MediaPlan | undefined, contentType: string | null = null, mediaError: unknown;
        if (selected !== undefined && !suppressed && selected.media.length !== 0) {
            try {
                if (rawContentType === null) throw new TypeError('declared content requires a real Content-Type');
                const actual = parseMedia(rawContentType);
                media = selectMedia(selected.media, actual);
                if (media === undefined) throw new TypeError('Content-Type does not match the selected status declaration');
                contentType = canonicalMedia(media.media_type, actual);
            } catch (error) { mediaError = error; }
        }
        if (selected === undefined || mediaError !== undefined) {
            const bytes = suppressed ? new Uint8Array() : await new BodyReader(response, control, source, limits.response).all();
            cancelBody(response);
            const raw = capture(bytes, captureMaximum);
            throw Object.assign(new RuntimeError('unexpected-response', `undeclared response ${response.status}${rawContentType === null ? '' : ` ${rawContentType}`}`, descriptor.source, source, mediaError),
                { name: 'UnexpectedResponseError', status: response.status, contentType: rawContentType, headers: response.headers, ...raw });
        }
        let typedHeaders: Record<string, unknown>;
        try { typedHeaders = decodeHeaders(response.headers, selected.headers, descriptor); }
        catch (error) {
            const failure = responseFailure(error, descriptor.source, source);
            throw Object.assign(failure, { ...(failure.kind === 'response-decoding' ? {name:'ResponseDecodingError'} : {}), status: response.status, contentType: rawContentType, headers: response.headers, rawCapture: '', truncated: false });
        }
        const links = Object.create(null) as Record<string, unknown>;
        for (const link of selected.links) Object.defineProperty(links, link.name, { value: freezeMetadata(link), enumerable: true });
        Object.freeze(links);
        let responseData: unknown;
        if (suppressed) { cancelBody(response); responseData = undefined; }
        else if (media?.representation.kind === 'stream') {
            responseData = streamItems(response, media.representation.stream, descriptor,
                { ...limits, response: Math.min(limits.response, selected.max_body_bytes) }, control);
            control.untimed();
            streamOwnsControl = true;
        } else {
            const bytes = await new BodyReader(response, control, source, Math.min(limits.response, selected.max_body_bytes,
                media?.representation.kind === 'binary' ? media.representation.bytes.max_bytes : limits.response)).all();
            try { responseData = media === undefined ? bytes : decodeBody(bytes, media, rawContentType!, descriptor, limits); }
            catch (error) {
                const failure = responseFailure(error, descriptor.source, source);
                throw Object.assign(failure, { ...(failure.kind === 'response-decoding' ? {name:'ResponseDecodingError'} : {}), status: response.status, contentType: rawContentType, headers: response.headers, ...capture(bytes, captureMaximum) });
            }
        }
        const success = response.status >= 200 && response.status < 300;
        const record = { status: response.status, contentType, mediaType: media === undefined ? null : canonicalMedia(media.media_type), rawContentType, headers: response.headers, typedHeaders, links };
        Object.defineProperty(record, 'data', success ? { value: responseData, enumerable: true } : { get: () => errorSnapshot(responseData), enumerable: true });
        const result = Object.freeze(record) as ApiResponse<unknown, number, string | null, object, object>;
        if (!success) throw new ApiError(descriptor.source, selected.source.use_site.source, result);
        return result as S;
    } catch (error) {
        if (!streamOwnsControl && response !== undefined) cancelBody(response, error);
        throw error;
    } finally { if (!streamOwnsControl) control.dispose(); }
}

/** Snapshot reusable options while keeping explicit credential callbacks callable. */
export function createRuntimeClient<Options extends TransportOptions<object>>(options: Options): Readonly<Options> {
    const given = options.auth === undefined ? undefined : objectData(options.auth);
    const { parameters } = options as { readonly parameters?: object };
    const auth = given === undefined ? undefined : Object.fromEntries(Object.entries(given).map(([key, value]) => [key, plainObject(value) ? Object.freeze(objectData(value)) : value]));
    const server = options.server === undefined ? undefined : { ...options.server,
        ...(options.server.variables === undefined ? {} : { variables: Object.freeze({ ...options.server.variables }) }) };
    return Object.freeze({ ...options, ...(auth === undefined ? {} : { auth: Object.freeze(auth) }), ...(server === undefined ? {} : { server: Object.freeze(server) }), ...(parameters === undefined ? {} : { parameters: Object.freeze({ ...parameters }) }) });
}
