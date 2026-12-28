import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

/// One HTTP header. Names compare case-insensitively only at the HTTP boundary.
public struct HTTPHeader: Sendable, Equatable {
    public let name: String
    public let value: String
    public init(_ name: String, _ value: String) { self.name = name; self.value = value }
}

/// Complete replayable request from the source-derived operation plan. Custom
/// transports must honor timeout, cancellation, redirect and response ceilings.
public struct HTTPRequest: Sendable {
    public let method: String
    public let url: URL
    public let headers: [HTTPHeader]
    public let body: Data?
    public let timeout: TimeInterval
    public let maxResponseBytes: Int
}

/// Bounded raw response. The client verifies custom transport results again.
public struct HTTPResponse: Sendable {
    public let status: Int
    public let headers: [HTTPHeader]
    public let body: Data
    public init(status: Int, headers: [HTTPHeader], body: Data) {
        self.status = status; self.headers = headers; self.body = body
    }
}

/// Injectable, concurrent async transport that sends once. The client repeats a
/// failed connection when that is safe: any error except TransportError cases other
/// than `network`, SDKError and timeouts. A cancelled call must promptly throw
/// CancellationError; implementations must stop I/O when their task is cancelled.
public protocol HTTPTransport: Sendable {
    func send(_ request: HTTPRequest) async throws -> HTTPResponse
    func open(_ request: HTTPRequest, maxBufferedBytes: Int) async throws -> HTTPStreamResponse
}

/// Declared response data together with exact status, headers and raw bytes.
public struct APIResponse<Value: Sendable>: Sendable {
    public let status: Int
    public let headers: [HTTPHeader]
    public let data: Value
    public let rawBody: Data
    public let rawBodyTruncated: Bool
    /// Actual wire Content-Type, when present; no media type is sniffed.
    public let contentType: String?
    public let declaredContentType: String?
    public let links: [HTTPLink]
    init(status: Int, headers: [HTTPHeader], data: Value, rawBody: Data, rawBodyTruncated: Bool,
         contentType: String? = nil, declaredContentType: String? = nil, links: [HTTPLink] = []) {
        self.status = status; self.headers = headers; self.data = data; self.rawBody = rawBody
        self.rawBodyTruncated = rawBodyTruncated; self.contentType = contentType
        self.declaredContentType = declaredContentType; self.links = links
    }
}

/// An error response that the API description declares, of any operation. The
/// operation's own error enum also holds the decoded body.
public protocol APIError: LocalizedError, Sendable, CustomStringConvertible {
    /// The HTTP status the server answered with.
    var status: Int { get }
}
extension APIError {
    public var errorDescription: String? { description }
}

/// SDK failures are separate from generated per-operation API error enums and
/// native CancellationError. A description names the operation, the place and the
/// reason, and never a credential or body bytes.
public struct SDKError: LocalizedError, Sendable, CustomStringConvertible {
    public enum Kind: String, Sendable {
        case configuration, requestValidation, requestRepresentation, responseDecoding
        case unexpectedResponse, responseTooLarge, timeout, transport
    }
    public let kind: Kind
    public let source: SourceLocation
    public let status: Int?
    public let headers: [HTTPHeader]
    public let body: Data
    public let bodyTruncated: Bool
    public let validation: ValidationError?
    public let json: JsonError?
    let detail: String?
    public var errorDescription: String? { description }
    public var description: String {
        let what = switch kind {
        case .configuration: "the client is not configured correctly"
        case .requestValidation: "the input is not valid"
        case .requestRepresentation: "the input cannot be sent"
        case .responseDecoding: "the response does not match the API description"
        case .unexpectedResponse: "the API description does not declare this response"
        case .responseTooLarge: "a size limit was reached"
        case .timeout: "the request took too long"
        case .transport: "the request failed"
        }
        var text = "\(operationName(source)): \(what)"
        if let status { text += " (HTTP \(status))" }
        if let validation { text += ": " + (validation.instancePath.isEmpty ? "" : validation.instancePath + ": ") + validation.message }
        if let json { text += ": " + (json.path.isEmpty ? "" : json.path + ": ") + json.message }
        if let detail { text += ": " + detail }
        return text
    }

    init(_ kind: Kind, source: SourceLocation, response: HTTPResponse? = nil,
         captureLimit: Int = 0, validation: ValidationError? = nil, json: JsonError? = nil, detail: String? = nil) {
        self.detail = detail
        self.kind = kind; self.source = source; status = response?.status
        headers = response?.headers ?? []
        body = Data((response?.body ?? Data()).prefix(max(0, captureLimit)))
        bodyTruncated = (response?.body.count ?? 0) > max(0, captureLimit)
        self.validation = validation; self.json = json
    }
}

/// The operation as people know it: `GET /pets/{petId}` for `/paths/~1pets~1{petId}/get`.
func operationName(_ source: SourceLocation) -> String {
    let parts = source.pointer.split(separator: "/", omittingEmptySubsequences: false)
    guard parts.count >= 4, parts[1] == "paths", let method = parts.last else { return source.pointer }
    let path = parts[2].replacingOccurrences(of: "~1", with: "/").replacingOccurrences(of: "~0", with: "~")
    return "\(method.uppercased()) \(path)"
}

/// The plain part of a transport failure: never a URL or a header.
func transportReason(_ error: any Error) -> String {
    if let known = error as? TransportError { return "\(known)" }
    let other = error as NSError
    return "\(other.domain) \(other.code)"
}

/// Default transport faults, carrying no request URLs or credential values.
public enum TransportError: Error, Sendable {
    case invalidURL
    case redirectBlocked(status: Int)
    case responseTooLarge(limit: Int)
    case headersTooLarge
    case timedOut
    /// The connection failed before a response arrived.
    case network(domain: String, code: Int)
    /// The connection broke after a response had started to arrive.
    case interrupted(domain: String, code: Int)
    case streamAlreadyConsumed
    case streamBufferExceeded(limit: Int)
    case exactMethodUnavailable
    case invalidRequestFraming
    case invalidResponseFraming
}

/// Client-wide server selection and finite transport policy. Cleartext overrides
/// require loopback or allowHTTP; declared server URLs retain their scheme.
/// Per-call limits may only lower generated ceilings. The timeout covers a whole call
/// with its retries, and a stream.
public struct ClientOptions: Sendable {
    public var serverURL: String?
    public var serverIndex: Int
    public var serverVariables: [String: String]
    public var documentURL: String?
    public var securityAlternative: Int?
    public var allowHTTP: Bool
    public var timeout: TimeInterval
    public var maxResponseBytes: Int?
    /// How often a failed call is sent again when that is safe, 0 through 10;
    /// nil keeps the SDK's default. The documentation lists the rules.
    public var maxRetries: Int?
    /// Overrides the automatic ua/v1 attribution header. A non-nil empty string
    /// suppresses the header entirely.
    public var userAgent: String?
    /// Replaces the SDK identity token in the automatic attribution header:
    /// "<name>" or "<name>/<version>" (RFC 9110 tokens). An invalid identity
    /// suppresses the automatic header.
    public var applicationId: String?
    public init(serverURL: String? = nil, timeout: TimeInterval = 30, maxResponseBytes: Int? = nil,
                serverIndex: Int = 0, serverVariables: [String: String] = [:], documentURL: String? = nil,
                securityAlternative: Int? = nil, allowHTTP: Bool = false,
                userAgent: String? = nil, applicationId: String? = nil, maxRetries: Int? = nil) {
        self.maxRetries = maxRetries
        self.serverURL = serverURL; self.timeout = timeout; self.maxResponseBytes = maxResponseBytes
        self.serverIndex = serverIndex; self.serverVariables = serverVariables; self.documentURL = documentURL
        self.securityAlternative = securityAlternative; self.allowHTTP = allowHTTP
        self.userAgent = userAgent; self.applicationId = applicationId
    }
}
/// Explicit per-call timeout and a response ceiling no larger than the client ceiling.
public struct RequestOptions: Sendable {
    public var timeout: TimeInterval?
    public var maxResponseBytes: Int?
    public var serverURL: String?
    public var serverIndex: Int?
    public var serverVariables: [String: String]?
    public var documentURL: String?
    public var securityAlternative: Int?
    /// A concrete request Content-Type; it must select the same typed body case.
    public var contentType: String?
    public var multipartBoundary: String?
    /// Replaces the client's `maxRetries` for this call.
    public var maxRetries: Int?
    public init(timeout: TimeInterval? = nil, maxResponseBytes: Int? = nil,
                serverURL: String? = nil, serverIndex: Int? = nil, serverVariables: [String: String]? = nil,
                documentURL: String? = nil, securityAlternative: Int? = nil,
                contentType: String? = nil, multipartBoundary: String? = nil, maxRetries: Int? = nil) {
        self.maxRetries = maxRetries
        self.timeout = timeout; self.maxResponseBytes = maxResponseBytes
        self.serverURL = serverURL; self.serverIndex = serverIndex; self.serverVariables = serverVariables
        self.documentURL = documentURL; self.securityAlternative = securityAlternative
        self.contentType = contentType; self.multipartBoundary = multipartBoundary
    }
}

/// Decides when to send a request again.
enum HTTPRetry {
    /// Sends until the outcome is final. Each attempt gets the time that is left.
    static func repeated<Answer>(_ request: HTTPRequest, retries: Int?, status: (Answer) -> Int, headers: (Answer) -> [HTTPHeader],
                                 discard: (Answer) -> Void, send: (HTTPRequest) async throws -> Answer) async throws -> Answer {
        let start = Foundation.ProcessInfo.processInfo.systemUptime
        var attempt = 0
        while true {
            let left = request.timeout - (Foundation.ProcessInfo.processInfo.systemUptime - start)
            let current = HTTPRequest(method: request.method, url: request.url, headers: request.headers, body: request.body,
                                      timeout: attempt == 0 ? request.timeout : max(left, 0.001), maxResponseBytes: request.maxResponseBytes)
            var answer: Answer?
            var failure: (any Error)?
            do { answer = try await send(current) } catch { failure = error }
            var wait: TimeInterval?
            if attempt < (retries ?? 0), !Task.isCancelled, failure.map(connectionFailed) ?? true {
                wait = delay(attempt, status: answer.map(status), headers: answer.map(headers) ?? [])
            }
            guard let wait, wait < request.timeout - (Foundation.ProcessInfo.processInfo.systemUptime - start) else {
                if let failure { throw failure }
                return answer!
            }
            if let answer { discard(answer) }
            try await Task.sleep(nanoseconds: UInt64(wait * 1_000_000_000))
            attempt += 1
        }
    }
    private static func connectionFailed(_ error: any Error) -> Bool {
        if case TransportError.network = error { return true }
        let native = error as NSError
        return native.domain == NSPOSIXErrorDomain
            || native.domain == NSURLErrorDomain && ![NSURLErrorTimedOut, NSURLErrorCancelled].contains(native.code)
    }
    /// Seconds before the next attempt, or nil when the outcome is final. No
    /// response is a failed connection.
    static func delay(_ attempt: Int, status: Int?, headers: [HTTPHeader]) -> TimeInterval? {
        if let status {
            guard [408, 429, 500, 502, 503, 504].contains(status) else { return nil }
            let stated = headers.first { $0.name.lowercased() == "retry-after" }?.value.trimmingCharacters(in: .whitespaces) ?? ""
            let wait: TimeInterval?
            if !stated.isEmpty, stated.utf8.allSatisfy({ (48...57).contains($0) }) { wait = TimeInterval(stated) }
            else {
                let format = DateFormatter()
                format.locale = Locale(identifier: "en_US_POSIX"); format.timeZone = TimeZone(secondsFromGMT: 0)
                format.dateFormat = "EEE, dd MMM yyyy HH:mm:ss 'GMT'"
                wait = format.date(from: stated)?.timeIntervalSinceNow
            }
            // A server that asks for more than a minute gets its answer to the caller.
            if let wait, wait >= 0 { return wait <= 60 ? wait : nil }
        }
        // Half to all of 0.5, 1, 2, 4 and then 8 seconds: clients that failed
        // together don't come back together.
        return 0.5 * TimeInterval(1 << min(attempt, 4)) * TimeInterval.random(in: 0.5...1)
    }
}

/// Foundation URLSession baseline: ephemeral sessions, no cookie/cache/credential
/// storage, no redirects, capped delegate accumulation.
/// Each transfer owns its session and invalidates it on completion/cancellation.
public struct URLSessionTransport: HTTPTransport {
    public init() {}
    public func send(_ request: HTTPRequest) async throws -> HTTPResponse {
        try Task.checkCancellation()
        if !HTTPBuild.urlSessionPreservesMethod(request) { return try await HTTPExactMethodTransport.send(request) }
        let transfer = URLSessionTransfer(limit: request.maxResponseBytes)
        return try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { continuation in
                transfer.start(request, continuation: continuation)
            }
        } onCancel: {
            transfer.cancel()
        }
    }
}

// Buffered transfer state. All mutable state is protected by lock; no user
// closure or continuation is invoked under it.
// Cancellation before continuation/task installation is recorded and replayed.
private final class URLSessionTransfer: NSObject, URLSessionDataDelegate, @unchecked Sendable {
    private let lock = NSLock()
    private let limit: Int
    private var continuation: CheckedContinuation<HTTPResponse, any Error>?
    private var session: URLSession?
    private var task: URLSessionDataTask?
    private var response: (Int, [HTTPHeader])?
    private var buffer = Data()
    private var finished = false
    private var cancelled = false
    private var method = ""

    init(limit: Int) { self.limit = limit }
    func start(_ request: HTTPRequest, continuation: CheckedContinuation<HTTPResponse, any Error>) {
        guard limit > 0, request.timeout.isFinite, request.timeout > 0 else {
            continuation.resume(throwing: TransportError.invalidURL); return
        }
        let configuration = URLSessionConfiguration.ephemeral
        configuration.httpShouldSetCookies = false
        configuration.httpCookieStorage = nil
        configuration.urlCredentialStorage = nil
        configuration.urlCache = nil
        configuration.requestCachePolicy = .reloadIgnoringLocalCacheData
        configuration.timeoutIntervalForRequest = request.timeout
        configuration.timeoutIntervalForResource = request.timeout
        configuration.connectionProxyDictionary = [:]
        let session = URLSession(configuration: configuration, delegate: self, delegateQueue: nil)
        var native = URLRequest(url: request.url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: request.timeout)
        native.httpMethod = request.method; native.httpBody = request.body
        native.httpShouldHandleCookies = false
        for header in request.headers { native.setValue(header.value, forHTTPHeaderField: header.name) }
        let task = session.dataTask(with: native)
        lock.lock()
        if cancelled || finished {
            lock.unlock(); session.invalidateAndCancel()
            continuation.resume(throwing: CancellationError()); return
        }
        self.continuation = continuation; self.session = session; self.task = task; method = request.method
        lock.unlock()
        task.resume()
    }
    func cancel() {
        lock.lock(); cancelled = true; lock.unlock()
        finish(.failure(CancellationError()))
    }
    private func finish(_ result: Result<HTTPResponse, any Error>) {
        lock.lock()
        guard !finished else { lock.unlock(); return }
        finished = true
        let continuation = self.continuation; self.continuation = nil
        let session = self.session; self.session = nil
        self.task = nil
        buffer = Data()
        lock.unlock()
        session?.invalidateAndCancel()
        continuation?.resume(with: result)
    }
    func urlSession(_ session: URLSession, task: URLSessionTask,
                    willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
                    completionHandler: @escaping (URLRequest?) -> Void) {
        completionHandler(nil)
        finish(.failure(TransportError.redirectBlocked(status: response.statusCode)))
    }
    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask,
                    didReceive response: URLResponse, completionHandler: @escaping (URLSession.ResponseDisposition) -> Void) {
        guard let http = response as? HTTPURLResponse else {
            completionHandler(.cancel); finish(.failure(TransportError.invalidURL)); return
        }
        lock.lock(); let method = self.method; lock.unlock()
        if !HTTPBuild.forbidden(method: method, status: http.statusCode) && response.expectedContentLength > Int64(limit) {
            completionHandler(.cancel); finish(.failure(TransportError.responseTooLarge(limit: limit))); return
        }
        let headers = http.allHeaderFields.map { HTTPHeader(String(describing: $0.key), String(describing: $0.value)) }.sorted { $0.name < $1.name }
        do { try HTTPBuild.checkHeaders(headers) }
        catch { completionHandler(.cancel); finish(.failure(TransportError.headersTooLarge)); return }
        lock.lock()
        let stopped = finished
        if !stopped { self.response = (http.statusCode, headers) }
        lock.unlock()
        completionHandler(stopped ? .cancel : .allow)
    }
    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) {
        lock.lock()
        guard !finished else { lock.unlock(); return }
        if data.count > limit - buffer.count {
            lock.unlock(); finish(.failure(TransportError.responseTooLarge(limit: limit))); return
        }
        buffer.append(data)
        lock.unlock()
    }
    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: (any Error)?) {
        if let error {
            let native = error as NSError
            let failure: any Error
            if native.domain == NSURLErrorDomain && native.code == NSURLErrorCancelled { failure = CancellationError() }
            else if native.domain == NSURLErrorDomain && native.code == NSURLErrorTimedOut { failure = TransportError.timedOut }
            else {
                lock.lock(); let started = self.response != nil; lock.unlock()
                failure = started ? TransportError.interrupted(domain: native.domain, code: native.code) : TransportError.network(domain: native.domain, code: native.code)
            }
            finish(.failure(failure)); return
        }
        lock.lock()
        let response = self.response.map { HTTPResponse(status: $0.0, headers: $0.1, body: buffer) }
        lock.unlock()
        if let response { finish(.success(response)) }
        else { finish(.failure(TransportError.invalidURL)) }
    }
}

enum HTTPBuild {
    static func urlSessionPreservesMethod(_ request: HTTPRequest) -> Bool {
        var native = URLRequest(url: request.url); native.httpMethod = request.method
        return native.httpMethod?.utf8.elementsEqual(request.method.utf8) ?? false
    }
    private static let hex = Array("0123456789ABCDEF".utf8)
    private static func unreserved(_ byte: UInt8) -> Bool {
        (65...90).contains(byte) || (97...122).contains(byte) || (48...57).contains(byte)
            || byte == 45 || byte == 46 || byte == 95 || byte == 126
    }
    static func component(_ value: String) -> String {
        var bytes: [UInt8] = []
        appendComponent(value, to: &bytes)
        return String(decoding: bytes, as: UTF8.self)
    }
    private static func appendComponent(_ value: String, to bytes: inout [UInt8]) {
        for byte in value.utf8 {
            if unreserved(byte) { bytes.append(byte) }
            else { bytes.append(contentsOf: [37, hex[Int(byte >> 4)], hex[Int(byte & 15)]]) }
        }
    }
    // Count before allocation, stopping as soon as the remaining byte budget
    // cannot hold the encoded component. Never construct a 3x temporary first.
    private static func componentSize(_ value: String, limit: Int) throws -> Int {
        guard limit >= 0, value.utf8.count <= limit else { throw queryLimitError() }
        var size = 0
        for byte in value.utf8 {
            let count = unreserved(byte) ? 1 : 3
            guard count <= limit - size else { throw queryLimitError() }
            size += count
        }
        return size
    }
    private static func queryLimitError() -> JsonError {
        JsonError(.resourceLimit, "assembled query byte limit exceeded")
    }
    static func scalar(_ value: JsonValue) throws -> String {
        switch value {
        case .string(let s): return s
        case .number(let n): return n.raw
        case .bool(let b): return b ? "true" : "false"
        default: throw JsonError(.representation, "parameter is not a non-null scalar")
        }
    }
    /// Remaining query capacity after the complete path and server prefix.
    /// No query may consume the byte reserved for its leading question mark.
    static func queryBudget(server: String, path: String, limit: Int) throws -> Int {
        let baseBytes = server.trimmingSuffixSlash.utf8.count
        guard limit > 0, baseBytes <= limit, path.utf8.count <= limit - baseBytes else {
            throw JsonError(.resourceLimit, "assembled URL byte limit exceeded")
        }
        return max(0, limit - baseBytes - path.utf8.count - 1)
    }
    static func appendQuery(_ value: JsonValue, name: String, array: Bool, explode: Bool, required: Bool,
                            to query: inout [String], bytes: inout Int, limit: Int) throws {
        let values: [JsonValue]
        if array {
            guard case .array(let elements) = value else { throw JsonError(.representation, "query value is not an array") }
            if elements.isEmpty {
                if required { throw JsonError(.representation, "a required empty query array has no wire representation") }
                return
            }
            values = elements
        } else { values = [value] }
        guard bytes >= 0, bytes < limit else { throw queryLimitError() }
        let remaining = limit - bytes
        let keySize = try componentSize(name, limit: remaining - 1) + 1 // '='
        if !array || explode {
            let separators = query.isEmpty ? values.count - 1 : values.count
            // Reject multiplicative key expansion before creating even its
            // first pair. Division avoids overflow for large declared counts.
            guard separators <= remaining, keySize <= (remaining - separators) / values.count else {
                throw queryLimitError()
            }
            var key: [UInt8] = []
            key.reserveCapacity(keySize)
            appendComponent(name, to: &key)
            key.append(61)
            for value in values {
                let separator = query.isEmpty ? 0 : 1
                guard separator <= limit - bytes, keySize <= limit - bytes - separator else { throw queryLimitError() }
                let text = try scalar(value)
                let size = try componentSize(text, limit: limit - bytes - separator - keySize)
                // The complete allocation has now been proved to fit the
                // shared remaining budget, including this pair's repeated key.
                var pair: [UInt8] = []
                pair.reserveCapacity(keySize + size)
                pair.append(contentsOf: key)
                appendComponent(text, to: &pair)
                bytes += separator + keySize + size
                query.append(String(decoding: pair, as: UTF8.self))
            }
        } else {
            let separator = query.isEmpty ? 0 : 1
            let commas = values.count - 1
            guard separator <= remaining, keySize <= remaining - separator,
                  commas <= remaining - separator - keySize else { throw queryLimitError() }
            var available = remaining - separator - keySize - commas
            // One comma-joined pair: count all encoded values without retaining
            // another array of encoded strings, then allocate exactly once.
            for value in values {
                available -= try componentSize(scalar(value), limit: available)
            }
            let pairSize = remaining - separator - available
            var pair: [UInt8] = []
            pair.reserveCapacity(pairSize)
            appendComponent(name, to: &pair)
            pair.append(61)
            for (index, value) in values.enumerated() {
                if index > 0 { pair.append(44) }
                appendComponent(try scalar(value), to: &pair)
            }
            bytes += separator + pairSize
            query.append(String(decoding: pair, as: UTF8.self))
        }
    }
    static func checkHeaders(_ headers: [HTTPHeader]) throws {
        var size = 0
        guard headers.count <= 256 else { throw TransportError.headersTooLarge }
        for header in headers {
            guard HTTPWire.token(header.name),
                  !header.value.unicodeScalars.contains(where: { $0.value < 32 && $0.value != 9 || $0.value == 127 }) else { throw TransportError.headersTooLarge }
            let count = header.name.utf8.count + header.value.utf8.count
            guard count <= 65_536 - size else { throw TransportError.headersTooLarge }
            size += count
        }
    }
}
extension String {
    var trimmingSuffixSlash: String {
        var value = self
        while value.hasSuffix("/") { value.removeLast() }
        return value
    }
}
