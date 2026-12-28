# Generated clients repeat only what is safe to send twice

An SDK that gives up on the first dropped connection or 503 makes every caller write the same loop, and a loop that repeats a `POST` can charge a customer twice. Under `sdk_defaults`, generated clients repeat a failed call up to twice, but only for methods that HTTP defines as idempotent (RFC 9110, section 9.2.2) or operations the policy names; the contract's method decides, never an operation's name. The repetition sits in the client, above the transport, so the same rules hold for injected transports and in all twelve languages. A transport still makes one exchange per attempt, and the bundled ones follow no redirects, ignore ambient proxies, leave decompression off, send no cookies or referer and give bodies no replay factory: codecs must see the exact bytes, and credentials must not reach a host the caller did not choose.

## Considered Options

- One exchange per call, with retries left to the caller's transport (the previous decision): safe, but every consumer had to rebuild backoff, `Retry-After` and deadlines, and a transport does not know which operations are safe.
- Retries without `sdk_defaults`: a changed default behavior that no reviewer of the configuration would see ([ADR 0011](0011-behavior-comes-only-from-the-spec.md)). Those clients have the setting, and it starts at 0.
- Repeating after a timeout: the caller's deadline has already passed.

## Consequences

A contract with a `GET` that changes state needs an entry in `retries.operations`. The OAuth replay stays separate: one coordinated token refresh and one replay after a 401 on a request it authenticated, for each attempt, and never for streams.
