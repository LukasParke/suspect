//! What a client does with a plain-HTTP address that its caller chose.
//!
//! Every SDK refuses one by default, because credentials would travel in the
//! clear by accident. An API that is served over HTTP on an address of the
//! caller's choice says so in its servers, and there the refusal would only
//! stand between the caller and their own server.

use suspect_ir::contract::{Contract, Operation, Server, SourceId};

use crate::{OutFile, backend::Backend};

/// Whether a selected operation declares an HTTP server whose host the caller
/// chooses, or that isn't on this machine.
pub(crate) fn is_declared(contract: &Contract, selected: &[SourceId]) -> bool {
    contract
        .operations()
        .filter(|operation| selected.contains(operation.source()))
        .flat_map(|operation: Operation<'_>| operation.effective_servers())
        .any(|server| leaves_this_machine(&server))
}

fn leaves_this_machine(server: &Server<'_>) -> bool {
    let Some(template) = server.url() else {
        return false;
    };
    let variables = server.variables();
    let mut url = template.to_owned();
    let mut http = false;
    for (name, variable) in &variables {
        let expression = format!("{{{name}}}");
        // A scheme that can be chosen counts with every value it may have.
        http |= template.starts_with(&format!("{expression}:"))
            && variable
                .values()
                .is_some_and(|values| values.contains(&"http"));
        url = url.replace(&expression, variable.default().unwrap_or_default());
    }
    http |= url.starts_with("http://");
    let host = |url: &str| {
        let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        match authority.split_once(']') {
            Some((address, _)) => format!("{address}]"),
            None => authority.split(':').next().unwrap_or_default().to_owned(),
        }
    };
    http && (host(template).contains('{')
        || !matches!(host(&url).as_str(), "localhost" | "127.0.0.1" | "[::1]"))
}

/// The option of each SDK: the file it is in, how it reads when the caller has
/// to opt in, and how it reads when the source already did.
const OPTIONS: &[(&str, &str, &str, &str)] = &[
    (
        "typescript-http",
        "/types.ts",
        "    /** Explicit override: HTTPS, or plain HTTP to a loopback host unless allowInsecureHttp is set (ADR 0035). Declared servers keep their scheme. */\n",
        "    /** The server's address. This API declares HTTP servers, so both `https:` and `http:` work. */\n",
    ),
    (
        "typescript-http",
        "/types.ts",
        "    /** Opt in to a plain-HTTP serverURL on a non-loopback host. Defaults to false. */\n",
        "    /** Set to false to refuse a plain-HTTP serverURL on a non-loopback host. Defaults to true, because this API declares HTTP servers. */\n",
    ),
    (
        "typescript-http",
        "/security.ts",
        "client.allowInsecureHttp !== true",
        "client.allowInsecureHttp === false",
    ),
    (
        "python-http",
        ".py",
        "allow_insecure_http: bool = False, max_retries: int | None = None) -> None:",
        "allow_insecure_http: bool = True, max_retries: int | None = None) -> None:",
    ),
    (
        "python-http",
        ".md",
        "HTTPS, or plain HTTP to a loopback host unless ``allow_insecure_http=True`` (ADR 0035);",
        "HTTPS or plain HTTP, because this API declares HTTP servers (``allow_insecure_http=False`` refuses plain HTTP);",
    ),
    (
        "python-http",
        "/authentication.rst",
        "HTTPS, or plain HTTP to a loopback host unless ``allow_insecure_http=True`` (ADR 0035);",
        "HTTPS or plain HTTP, because this API declares HTTP servers (``allow_insecure_http=False`` refuses plain HTTP);",
    ),
    (
        "typescript-http",
        ".md",
        "HTTPS, or plain HTTP to a loopback host unless `allowInsecureHttp: true` is set (ADR 0035).",
        "HTTPS or plain HTTP, because this API declares HTTP servers (`allowInsecureHttp: false` refuses plain HTTP).",
    ),
    (
        "rust-http",
        ".md",
        "HTTPS, or plain HTTP to a loopback host unless `allow_insecure_http` is set (ADR 0035).",
        "HTTPS or plain HTTP, because this API declares HTTP servers (`allow_insecure_http: false` refuses plain HTTP).",
    ),
    (
        "swift-http",
        ".md",
        "serverURL overrides use HTTPS or loopback\nHTTP unless the caller explicitly sets allowHTTP (ADR 0035).",
        "serverURL overrides use HTTPS or HTTP,\nand allowHTTP: false refuses cleartext ones.",
    ),
    (
        "cpp-http",
        ".md",
        "HTTPS, or plain HTTP to a loopback\nhost unless `allow_insecure_http` is set (ADR 0035);",
        "HTTPS or plain HTTP, because\nthis API declares HTTP servers;",
    ),
    (
        "kotlin-http",
        ".md",
        "must be HTTPS, or HTTP to a loopback host unless\n`allowInsecureHttp = true`;",
        "is HTTPS or plain HTTP, because this API declares\nHTTP servers (`allowInsecureHttp = false` refuses plain HTTP);",
    ),
    (
        "go-http",
        "/http_runtime.go",
        "\t// ServerURL is an explicit override: HTTPS, or plain HTTP to a loopback\n\t// host unless AllowInsecureHTTP is set. Declared servers keep their scheme.\n",
        "\t// ServerURL is the server's address. This API declares HTTP servers, so both\n\t// https and http work.\n",
    ),
    (
        "go-http",
        "/http_runtime.go",
        "\t// AllowInsecureHTTP opts in to a plain-HTTP ServerURL on a non-loopback host.\n",
        "\t// AllowInsecureHTTP has no effect: this API declares HTTP servers.\n",
    ),
    (
        "go-http",
        "/http_runtime.go",
        "httpServerURL(options.ServerURL, !options.AllowInsecureHTTP)",
        "httpServerURL(options.ServerURL, false)",
    ),
    (
        "java-http",
        "/HttpRuntime.java",
        "private boolean allowInsecureHttp;",
        "private boolean allowInsecureHttp=true;",
    ),
    (
        "java-http",
        "/HttpRuntime.java",
        "(default false: overrides use HTTPS or loopback HTTP). Source-declared servers keep their scheme regardless. @param value opt-in @return builder",
        "(default true, because this API declares HTTP servers). @param value false to require HTTPS @return builder",
    ),
    (
        "kotlin-http",
        "/Http.kt",
        "(default false). Source-declared servers keep their scheme regardless. */\n    public val allowInsecureHttp: Boolean = false,",
        "(default true, because this API declares HTTP servers). */\n    public val allowInsecureHttp: Boolean = true,",
    ),
    (
        "csharp-http",
        "/HttpRuntime.cs",
        "Default false; source-declared servers keep their scheme regardless.</summary>\n    public bool AllowInsecureHttp { get; init; }",
        "Default true, because this API declares HTTP servers.</summary>\n    public bool AllowInsecureHttp { get; init; } = true;",
    ),
    (
        "ruby-http",
        "/http.rb",
        "    # `allow_insecure_http: true` permits a plain-HTTP `server_url:` to a\n    # non-loopback host; source-declared servers keep their scheme regardless.\n",
        "    # `allow_insecure_http: false` refuses a plain-HTTP `server_url:` to a\n    # non-loopback host. It is allowed because this API declares HTTP servers.\n",
    ),
    (
        "ruby-http",
        "/http.rb",
        "allow_insecure_http: false,\n",
        "allow_insecure_http: true,\n",
    ),
    (
        "php-http",
        "/Http.php",
        "(ADR 0035). Source-declared servers keep their scheme regardless. */\n        public bool $allowInsecureHttp = false,",
        "(allowed by default, because this API declares HTTP servers). */\n        public bool $allowInsecureHttp = true,",
    ),
    (
        "rust-http",
        "/http.rs",
        "    /// Opt in to a plain-HTTP `server_url` on a non-loopback host.\n",
        "    /// Allow a plain-HTTP `server_url` on a non-loopback host. True by\n    /// default, because this API declares HTTP servers.\n",
    ),
    (
        "rust-http",
        "/http.rs",
        "            allow_insecure_http: false,\n",
        "            allow_insecure_http: true,\n",
    ),
    (
        "dart-http",
        "/client.dart",
        "bool allowInsecureHttp = false",
        "bool allowInsecureHttp = true",
    ),
    (
        "dart-http",
        "/client.dart",
        "/// A `server` override is HTTPS, or plain HTTP to a loopback host unless\n/// `allowInsecureHttp` is true (ADR 0035); declared servers keep their scheme.\n",
        "/// `server` is the server's address. This API declares HTTP servers, so both\n/// HTTPS and HTTP work unless `allowInsecureHttp` is false.\n",
    ),
    (
        "dart-http",
        "/auth.dart",
        "this.allowInsecureHttp=false",
        "this.allowInsecureHttp=true",
    ),
    (
        "cpp-http",
        "/http.hpp",
        "    /** Opt in to a plain-HTTP server_url on a non-loopback host. */\n    bool allow_insecure_http = false;",
        "    /** Allow a plain-HTTP server_url on a non-loopback host. This API declares\n     * HTTP servers, so it is allowed by default. */\n    bool allow_insecure_http = true;",
    ),
    (
        "swift-http",
        "/HTTPTransport.swift",
        "allowHTTP: Bool = false",
        "allowHTTP: Bool = true",
    ),
    (
        "swift-http",
        "/HTTPTransport.swift",
        "Cleartext overrides\n/// require loopback or allowHTTP; declared server URLs retain their scheme (ADR 0035).\n",
        "This API declares\n/// HTTP servers, so a cleartext serverURL is refused only when allowHTTP is false.\n",
    ),
];

/// Lets the caller of a generated client choose a plain-HTTP address.
pub(crate) fn allow(backend: Backend, files: &mut [OutFile]) {
    for (_, path, before, after) in OPTIONS.iter().filter(|option| option.0 == backend.name()) {
        let mut found = false;
        for file in files.iter_mut().filter(|file| file.path.ends_with(path)) {
            if file.content.contains(before) {
                file.content = file.content.replace(before, after);
                found = true;
            }
        }
        assert!(
            found,
            "{}: the HTTP option in {path} has changed",
            backend.name()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn declared(servers: serde_json::Value) -> bool {
        let contract = contract(servers);
        let selected = selected(&contract);
        is_declared(&contract, &selected)
    }

    fn contract(servers: serde_json::Value) -> Contract {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("api.json");
        let document = serde_json::json!({"openapi": "3.1.1", "info": {"title": "Home", "version": "1"},
            "servers": servers, "security": [], "paths": {"/things": {"get": {"operationId": "listThings",
                "responses": {"200": {"description": "Things", "content": {"application/json": {
                    "schema": {"type": "object", "properties": {"id": {"type": "string"}}}}}}}}}}});
        std::fs::write(&path, document.to_string()).unwrap();
        let path = path.canonicalize().unwrap();
        let workspace = Arc::new(suspect_ref::WorkspaceBuilder::new().build().unwrap());
        Contract::from_workspace(&workspace, &suspect_source::Uri::from_path(&path).unwrap())
            .unwrap()
    }

    fn selected(contract: &Contract) -> Vec<SourceId> {
        contract
            .operations()
            .map(|operation| operation.source().clone())
            .collect()
    }

    #[test]
    fn a_source_declares_http_for_other_machines() {
        let json = |text: &str| serde_json::from_str::<serde_json::Value>(text).unwrap();
        for (servers, expected) in [
            (r#"[{"url":"https://api.example.com"}]"#, false),
            // Where the API's own developers run it.
            (
                r#"[{"url":"https://api.example.com"},{"url":"http://localhost:8080/v1"}]"#,
                false,
            ),
            (r#"[{"url":"http://[::1]:8080"}]"#, false),
            (
                r#"[{"url":"http://localhost:{port}","variables":{"port":{"default":"80"}}}]"#,
                false,
            ),
            (r#"[{"url":"/v1"}]"#, false),
            (r#"[{"url":"http://intranet.example/v1"}]"#, true),
            (
                r#"[{"url":"{scheme}://{host}:{port}","variables":{"scheme":{"default":"http"},"host":{"default":"localhost"},"port":{"default":"80"}}}]"#,
                true,
            ),
            (
                r#"[{"url":"{scheme}://{host}","variables":{"scheme":{"default":"https","enum":["https","http"]},"host":{"default":"localhost"}}}]"#,
                true,
            ),
            (
                r#"[{"url":"{scheme}://{host}","variables":{"scheme":{"default":"https","enum":["https"]},"host":{"default":"localhost"}}}]"#,
                false,
            ),
            (
                r#"[{"url":"{server}","variables":{"server":{"default":"http://localhost:80"}}}]"#,
                true,
            ),
        ] {
            assert_eq!(declared(json(servers)), expected, "{servers}");
        }
    }

    fn target(backend: Backend) -> crate::backend::TargetConfig {
        let (package_name, import_name) = match backend.name() {
            "java-http" | "kotlin-http" => ("com.example:home", Some("com.example.home")),
            "go-http" => ("example.com/home", None),
            "php-http" => ("example/home", Some("Example\\Home")),
            "ruby-http" | "csharp-http" => ("home", Some("Home")),
            "swift-http" => ("Home", None),
            _ => ("home", None),
        };
        crate::backend::TargetConfig {
            backend,
            package_name: package_name.into(),
            package_version: "1.0.0".into(),
            import_name: import_name.map(Into::into),
        }
    }

    /// The options are found in what every backend generates today.
    #[test]
    fn every_backend_has_the_option() {
        let contract = Arc::new(contract(
            serde_json::json!([{"url": "http://intranet.example"}]),
        ));
        for backend in Backend::ALL {
            let config = target(*backend);
            let files = crate::backend::generate(contract.clone(), &selected(&contract), &config)
                .unwrap_or_else(|errors| panic!("{}: {errors:?}", backend.name()));
            for (_, path, _, after) in OPTIONS.iter().filter(|option| option.0 == backend.name()) {
                assert!(
                    files
                        .iter()
                        .any(|file| file.path.ends_with(path) && file.content.contains(after)),
                    "{}: {path}",
                    backend.name()
                );
            }
        }
    }
}
