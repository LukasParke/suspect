# A client accepts a plain-HTTP address when the source declares one

[ADR 0035](0035-one-server-url-policy.md) refuses a caller's `http://` address outside loopback unless the caller opts in, so that credentials don't travel in the clear by accident. Servers that people run at home or on an internal network are described with an HTTP server whose host is a variable, and there the rule refused the one address that every caller has. When a selected operation declares such a server, or an HTTP server on another machine, the opt-in of the generated client is now on by default; setting it to false still refuses plain HTTP. The contract decides, as it does for a declared server's scheme.

An HTTP server on `localhost` alone changes nothing: that is where the API's own developers run it.

## Considered Options

- Keep the opt-in everywhere: rejected. It would be the first thing every user of such an API has to look up, and an option that everyone turns on protects nobody.
- Allow plain HTTP to private address ranges: rejected. It is a guess about the network, names like `nas.local` would need another guess, and the APIs that declare only HTTPS would lose the check.

## Consequences

Go has no default for a boolean option, so `AllowInsecureHTTP` has no effect in such a client.
