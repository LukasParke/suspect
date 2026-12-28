//! Package/model rendering from retained Dart descriptors and checked instructions.
use super::{
    Plan, http_emit,
    models::{DartModel, Extras, Shape},
    validation,
};
use crate::OutFile;
use serde_json::Value;
use std::fmt::Write;

pub(super) fn quote(value: &str) -> String {
    serde_json::to_string(value)
        .unwrap()
        .replace('$', "\\$")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}
pub(super) fn literal(value: &Value) -> String {
    match value {
        Value::Null => "const JsonNull()".into(),
        Value::Bool(v) => format!("const JsonBoolean({v})"),
        Value::Number(v) => format!(
            "JsonNumber.parse({}, maxBytes: 65536)",
            quote(&v.to_string())
        ),
        Value::String(v) => format!("JsonString({})", quote(v)),
        Value::Array(v) => format!(
            "JsonArray([{}])",
            v.iter().map(literal).collect::<Vec<_>>().join(", ")
        ),
        Value::Object(v) => format!(
            "JsonObject({{{}}})",
            v.iter()
                .map(|(k, v)| format!("{}: {}", quote(k), literal(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}
pub(super) fn doc(out: &mut String, value: &str, indent: &str) {
    let value = value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('[', "&#91;")
        .replace(']', "&#93;")
        .replace('`', "&#96;");
    for line in value.replace(['\r', '\u{2028}', '\u{2029}'], " ").lines() {
        writeln!(out, "{indent}/// {line}").unwrap();
    }
}
pub(super) fn package(plan: &Plan) -> Vec<OutFile> {
    let name = &plan.config.package.name;
    let version = &plan.config.package.version;
    let mut files = Vec::new();
    let mut push = |path: &str, content: String| {
        files.push(OutFile {
            path: format!("dart/{path}"),
            content,
        })
    };
    push(
        "pubspec.yaml",
        format!(
            "name: {name}\nversion: {version}\ndescription: Source-selected exact-value native OpenAPI SDK.\npublish_to: none\nenvironment:\n  sdk: '>=3.9.4 <4.0.0'\n"
        ),
    );
    push("analysis_options.yaml","analyzer:\n  language:\n    strict-casts: true\n    strict-inference: true\n    strict-raw-types: true\n  errors:\n    unused_import: error\n    unused_local_variable: error\n    unused_element: error\n    dead_code: error\n".into());
    let pagination = super::pagination::emission(plan);
    let oauth = super::oauth::emission(plan);
    let stream_events = super::stream_events::emission(plan);
    let incoming = super::incoming::emission(plan);
    let mut parts = vec![
        "json",
        "validation",
        "program",
        "codec",
        "models",
        "wire",
        "url",
        "auth",
        "forms",
        "framing",
        "attribution",
        "transport",
        "protocol",
        "client",
    ];
    if pagination.is_some() {
        parts.push("pagination");
    }
    if oauth.is_some() {
        parts.push("oauth");
    }
    if stream_events.is_some() {
        parts.push("stream_events");
    }
    if incoming.is_some() {
        parts.push("incoming");
    }
    let client_parameters = super::client_parameters::source(plan);
    if client_parameters.is_some() {
        parts.push("client_parameters");
    }
    let mut library = format!(
        "/// Exact native models, Future/Stream operations and portable transport.\nlibrary {name};\nimport 'dart:async' hide TimeoutException;\nimport 'dart:collection';\nimport 'dart:convert' show utf8, base64Encode;\nimport 'dart:math' as _math;\nimport 'dart:typed_data';\n"
    );
    if plan.credential_env().is_some() || oauth.is_some() {
        library.push_str("import 'src/environment_stub.dart' if (dart.library.io) 'src/environment_io.dart' as _environment;\n");
    }
    if oauth.is_some() {
        library.push_str("import 'dart:convert' show base64Url, jsonDecode;\nimport 'dart:math' show Random;\nimport 'src/oauth_transport_stub.dart' if (dart.library.io) 'src/oauth_transport_io.dart' as _oauth_transport;\n");
    }
    for part in parts {
        writeln!(library, "part 'src/{part}.dart';").unwrap();
    }
    if plan.credential_env().is_some() {
        library.push_str("part 'src/environment.dart';\n");
        push(
            "lib/src/environment.dart",
            format!(
                "// Generated from the bound runtime credential policy.\npart of '../{name}.dart';\n\n{}",
                super::environment::render(plan)
            ),
        );
    }
    if plan.credential_env().is_some() || oauth.is_some() {
        push(
            "lib/src/environment_io.dart",
            include_str!("environment_io.dart").into(),
        );
        push(
            "lib/src/environment_stub.dart",
            include_str!("environment_stub.dart").into(),
        );
    }
    push(&format!("lib/{name}.dart"), library);
    for (part, source) in [
        ("json", include_str!("json.dart").into()),
        (
            "validation",
            validation::runtime(&plan.program)
                .expect("immutable checked program")
                .into(),
        ),
        (
            "program",
            validation::render(&plan.program).expect("immutable checked program"),
        ),
        (
            "codec",
            format!("{}\n{}", codec_config(plan), include_str!("codec.dart")),
        ),
        ("models", models(plan)),
        ("wire", super::client_parameters::runtime(plan, "wire", include_str!("wire.dart"))),
        ("url", include_str!("url.dart").into()),
        ("auth", include_str!("auth.dart").into()),
        ("forms", include_str!("forms.dart").into()),
        ("framing", include_str!("framing.dart").into()),
        ("attribution", attribution(plan)),
        ("transport", super::client_parameters::runtime(plan, "transport", include_str!("transport.dart"))),
        ("protocol", http_emit::data(plan)),
        ("client", http_emit::client(plan, pagination.as_ref(), stream_events.as_ref())),
    ] {
        push(
            &format!("lib/src/{part}.dart"),
            format!(
                "// Generated from canonical source and checked plans.\npart of '../{name}.dart';\n\n{source}"
            ),
        );
    }
    if let Some(source) = &client_parameters {
        push(
            "lib/src/client_parameters.dart",
            format!("// Generated from the configured client parameters.\npart of '../{name}.dart';\n\n{source}"),
        );
    }
    if let Some(pagination) = &pagination {
        push(
            "lib/src/pagination.dart",
            format!(
                "// Generated from the configured pagination policy. Pointers resolve with\n// plain property access only; a page that satisfies the pattern's stop rule\n// ends the walk, and the first page of every walk is exactly the direct\n// call's result.\npart of '../{name}.dart';\n\n{}",
                pagination.part
            ),
        );
    }
    if let Some(oauth) = &oauth {
        push(
            "lib/src/oauth.dart",
            format!(
                "// Generated from the compiled OAuth lifecycle plan. Every endpoint is a\n// frozen compiled constant; environment variable names are compiled and\n// values are read at call time, and no OpenAPI is parsed at runtime.\npart of '../{name}.dart';\n\n{}",
                oauth.part
            ),
        );
        push(
            "lib/src/oauth_transport_io.dart",
            format!(
                "{}{}",
                "// Default VM endpoint transport for the generated OAuth lifecycle: one POST\n// per call with no redirects, cookies or proxies.\nimport 'dart:async';\nimport 'dart:convert';\nimport 'dart:io';\n\n/// One OAuth endpoint exchange response: status, response headers and body.\nfinal class OAuthEndpointResponse {\n  const OAuthEndpointResponse(this.status, this.headers, this.body);\n  final int status;\n  final Map<String, List<String>> headers;\n  final String body;\n}\n\n/// The default endpoint transport on VM builds. Callers may pass any function\n/// with the `OAuthTransport` shape instead; the injected transport stays\n/// caller-owned.\nFuture<OAuthEndpointResponse> oauthEndpointPost(Uri url, Map<String, String> headers, String body) async {\n  final client = HttpClient();\n  try {\n    client.autoUncompress = false;\n    client.findProxy = null;\n    client.userAgent = null;\n    final request = await client.openUrl('POST', url);\n    request.followRedirects = false;\n    request.maxRedirects = 0;\n    request.persistentConnection = false;\n    for (final entry in headers.entries) {\n      request.headers.set(entry.key, entry.value);\n    }\n    request.headers.set('content-type', 'application/x-www-form-urlencoded');\n    request.add(utf8.encode(body));\n    final response = await request.close();\n    final responseHeaders = <String, List<String>>{};\n    response.headers.forEach((responseName, values) {\n      responseHeaders[responseName] = List.of(values);\n    });\n    final payload = await response.transform(utf8.decoder).join();\n    return OAuthEndpointResponse(response.statusCode, responseHeaders, payload);\n  } finally {\n    client.close(force: true);\n  }\n}\n",
                if oauth.discovery {
                    "\n/// The default VM document transport for the generated OAuth lifecycle: one\n/// GET per call with no redirects, cookies or proxies.\nFuture<OAuthEndpointResponse> oauthEndpointGet(Uri url, Map<String, String> headers) async {\n  final client = HttpClient();\n  try {\n    client.autoUncompress = false;\n    client.findProxy = null;\n    client.userAgent = null;\n    final request = await client.openUrl('GET', url);\n    request.followRedirects = false;\n    request.maxRedirects = 0;\n    request.persistentConnection = false;\n    for (final entry in headers.entries) {\n      request.headers.set(entry.key, entry.value);\n    }\n    final response = await request.close();\n    final responseHeaders = <String, List<String>>{};\n    response.headers.forEach((responseName, values) {\n      responseHeaders[responseName] = List.of(values);\n    });\n    final payload = await response.transform(utf8.decoder).join();\n    return OAuthEndpointResponse(response.statusCode, responseHeaders, payload);\n  } finally {\n    client.close(force: true);\n  }\n}\n"
                } else {
                    ""
                }
            ),
        );
        push(
            "lib/src/oauth_transport_stub.dart",
            format!(
                "{}{}",
                "// Portable and browser builds have no implicit endpoint transport for the\n// generated OAuth lifecycle; callers inject one instead.\n\n/// One OAuth endpoint exchange response: status, response headers and body.\nfinal class OAuthEndpointResponse {\n  const OAuthEndpointResponse(this.status, this.headers, this.body);\n  final int status;\n  final Map<String, List<String>> headers;\n  final String body;\n}\n\n/// The portable-build default: no implicit HTTP client exists, so the helpers\n/// fail with a transport failure until a caller passes [transport:].\nFuture<OAuthEndpointResponse> oauthEndpointPost(Uri url, Map<String, String> headers, String body) async {\n  throw UnsupportedError('no default OAuth endpoint transport on this platform; pass transport:');\n}\n",
                if oauth.discovery {
                    "\n/// The portable-build default for the document transport: no implicit HTTP\n/// client exists, so the helpers fail with a transport failure until a caller\n/// passes [discoveryTransport:].\nFuture<OAuthEndpointResponse> oauthEndpointGet(Uri url, Map<String, String> headers) async {\n  throw UnsupportedError('no default OAuth document transport on this platform; pass discoveryTransport:');\n}\n"
                } else {
                    ""
                }
            ),
        );
    }
    if let Some(stream_events) = &stream_events {
        push(
            "lib/src/stream_events.dart",
            format!(
                "// Generated from the compiled typed-stream semantics plan. The existing\n// untyped stream item iteration stays the transport: the events streams reuse\n// the direct call's wire preparation and the runtime framer with a lenient\n// frame reader, then apply the compiled per-kind decode, sentinel and\n// completion semantics themselves.\npart of '../{name}.dart';\n\n{}",
                stream_events.part
            ),
        );
    }
    if let Some(incoming) = &incoming {
        push(
            "lib/src/incoming.dart",
            format!(
                "// Generated incoming receipt helpers for this package's declared webhooks and\n// callbacks. HTTP semantics are inverted for these receipts: the declared\n// method is the verb the provider sends and the declared responses are what\n// the handler returns. Decoders presence-check the declared required headers\n// and decode the declared body through the same compiled model codecs the\n// client uses; constructors build the declared 2xx reply. Route expressions\n// ({{$request...}}) are carried verbatim; their substitution is a\n// runtime/framework concern.\npart of '../{name}.dart';\n\n{}",
                incoming
            ),
        );
    }
    push(
        &format!("lib/{name}_io.dart"),
        format!(
            "/// Optional standard-library VM transport.\nlibrary;\nimport 'dart:async';\nimport 'dart:convert' show latin1;\nimport 'dart:io';\nimport 'dart:typed_data';\nimport '{name}.dart';\nexport '{name}.dart';\n{}\n{}",
            include_str!("io_transport.dart"),
            include_str!("io_exact.dart")
        ),
    );
    let example = http_emit::quickstart(plan);
    for (file, program) in example.iter().flat_map(|example| {
        [
            ("quickstart", &example.program),
            ("errors", &example.failure_program),
        ]
    }) {
        push(&format!("example/{file}.dart"), program.clone());
    }
    let readme = crate::first_request::Readme {
        package: name,
        language: "Dart",
        requires: "Dart 3.9.4 or newer",
        install: format!("```sh\ndart pub add {name}\n```"),
        fence: "dart",
        example,
        files: [Some("example/quickstart.dart"), Some("example/errors.dart")],
        client: format!("Use one client for many calls. The package has no dependencies. `{name}_io.dart` includes the transport for `dart:io`; import `{name}.dart` to bring your own, in a browser for example."),
        parameters: format!(
            "final client = Client(\n  transport: IoTransport(),\n  parameters: {},\n);",
            super::client_parameters::literal(
                &crate::http_protocol::client_parameters::shown(&plan.protocol)
            )
        ),
        from_environment: "`Client(transport: IoTransport())`",
        credentials: "To pass credentials yourself, give `credentials: Credentials(...)` to `Client`; it has a field for each one that the API declares.".into(),
        errors: ["an `ApiException`", "another `SdkException`"],
        behaviour: "\
- When an operation can succeed in only one way, `response.data` is the answer. Otherwise the result is a sealed class: use a `switch`.
- Each declared error response is a class of its own below `ApiException`, with the decoded body in `data`.
- An optional input is `Absent()` unless you pass `Present(value)`, and an absent one isn't sent.
- `cancellation:` takes a `CancellationToken` that cancels the call.
- `ServerSelection` chooses a server from the API description; `Client(server: ...)` replaces it.
- An event stream is a `Stream`: listening to it makes the call, and cancelling the subscription closes the connection.
- `dart:async` also has a `TimeoutException`; hide one of the two if you import both.
- Requests, responses and stream items have size limits. Client options can lower them."
            .into(),
        timeout: "A call may take 30 seconds, with its retries and the whole body or stream. Set `timeout` on the client or on a call to change that; at most one day.".into(),
        retries: plan.retries.guide("maxRetries"),
        reference: "\
- [GUIDE.md](GUIDE.md): values, credentials, servers, forms, streams and limits in detail
- `dart doc` builds the full reference, and pub.dev shows it"
            .into(),
    }
    .render(&plan.protocol, plan.credential_env());
    // dartdoc shows the README without the files next to it, and warns about
    // links to them. A package that names its repository gets links to there.
    let readme = readme
        .replace("[API.md](API.md)", "`API.md`")
        .replace("[GUIDE.md](GUIDE.md)", "`GUIDE.md`");
    push("README.md", readme);
    push(
        crate::first_request::GUIDE,
        crate::first_request::guide(
            name,
            &format!(
                "{}{}{}",
                include_str!("README.md")
                    .replace("__PACKAGE__", name)
                    .replace("__VERSION__", version),
                if plan.program.version == suspect_schema::OwnedProgram::V3_VERSION {
                    format!(
                        "\n{}",
                        include_str!("RESOURCE-VALIDATION.md").replacen(
                            "# Resource and dynamic validation",
                            "## Resource and dynamic validation",
                            1
                        )
                    )
                } else if plan.program.version == suspect_schema::OwnedProgram::V2_VERSION {
                    format!(
                        "\n{}",
                        include_str!("SCOPED-VALIDATION.md").replacen(
                            "# Scoped schema validation",
                            "## Scoped schema validation",
                            1
                        )
                    )
                } else {
                    String::new()
                },
                if plan.credential_env().is_some() {
                    format!("\n{}", super::environment::guide(plan))
                } else {
                    String::new()
                }
            ),
        ),
    );
    push(crate::first_request::INDEX, index(plan));
    // Dart reads this instead of .gitignore, so it also names what builds leave.
    push(
        ".pubignore",
        ".dart_tool/\nbuild/\npubspec.lock\nsdk-manifest.json\ndoc/validation-program.json\n".into(),
    );
    push(
        "CHANGELOG.md",
        format!("# {version}\n\nGenerated from the OpenAPI description of the API.\n"),
    );
    push("dartdoc_options.yaml","dartdoc:\n  showUndocumentedCategories: true\n  linkToSource:\n    excludes: ['**/*.dart']\n".into());
    for doc in http_emit::reference(plan) {
        push(&doc.path, doc.content);
    }
    if plan.credential_env().is_some() {
        push("doc/CREDENTIAL-ENV.md", super::environment::guide(plan));
    }
    if plan.program.version == suspect_schema::OwnedProgram::V2_VERSION {
        push(
            "doc/SCOPED-VALIDATION.md",
            include_str!("SCOPED-VALIDATION.md").into(),
        );
    }
    if plan.program.version == suspect_schema::OwnedProgram::V3_VERSION {
        push(
            "doc/RESOURCE-VALIDATION.md",
            include_str!("RESOURCE-VALIDATION.md").into(),
        );
    }
    push(
        "doc/validation-program.json",
        format!("{}\n", crate::shared_json::evidence(&plan.program)),
    );
    push("example/source_examples.dart", http_emit::examples(plan));
    push("sdk-manifest.json", http_emit::manifest(plan));
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files
}
/// Compiled ua/v1 attribution constants for the generated library. A missing
/// descriptor emits the disabled sentinel: an empty suspect version keeps the
/// runtime resolver inert.
fn attribution(plan: &Plan) -> String {
    match &plan.config.attribution {
        Some(attribution) => format!(
            "// ua/v1 attribution: every request identifies suspect as the generator and the\n// SDK or a caller-supplied application as the client.\nconst userAgentSuspectVersion = {};\nconst userAgentSdkName = {};\nconst userAgentSdkVersion = {};\nconst userAgentSpecVersion = {};\n",
            quote(&attribution.suspect_version),
            quote(&attribution.sdk_name),
            quote(&attribution.sdk_version),
            quote(&attribution.spec_version),
        ),
        None => "// ua/v1 attribution is disabled for this package; an empty suspect\n// version sentinel keeps the automatic attribution header inert.\nconst userAgentSuspectVersion = '';\nconst userAgentSdkName = '';\nconst userAgentSdkVersion = '';\nconst userAgentSpecVersion = '';\n".into(),
    }
}
fn codec_config(plan: &Plan) -> String {
    let c = &plan.config;
    format!(
        "const _decodeLimits = JsonLimits(maxBytes: {}, maxDepth: {}, maxSteps: {}, maxNumberBytes: {});\nconst _encodeLimits = JsonLimits(maxBytes: {}, maxDepth: {}, maxSteps: {}, maxNumberBytes: {});\nconst _maxConversionDepth = {};\nconst _maxConversionSteps = {};\n",
        c.max_response_bytes.max(c.max_request_bytes),
        c.max_json_depth,
        c.max_json_steps,
        c.schema.max_number_bytes,
        c.max_request_bytes,
        c.max_json_depth,
        c.max_json_steps,
        c.schema.max_number_bytes,
        c.max_conversion_depth,
        c.max_conversion_steps
    )
}
fn extra_target(value: Extras) -> Option<usize> {
    match value {
        Extras::Typed(index) => Some(index),
        _ => None,
    }
}
fn extra_type(plan: &Plan, value: Extras) -> String {
    plan.models.optional_ty(extra_target(value))
}
fn decode_expr(target: Option<usize>, value: &str) -> String {
    target.map_or_else(
        || format!("c.json({value})"),
        |index| format!("_decode{index}({value}, c)"),
    )
}
fn encode_expr(target: Option<usize>, value: &str) -> String {
    target.map_or_else(
        || format!("c.json({value})"),
        |index| format!("_encode{index}({value}, c)"),
    )
}
fn nullable(plan: &Plan, model: &DartModel) -> bool {
    plan.models.uses_native_null(model.index)
}
fn models(plan: &Plan) -> String {
    let mut out = String::new();
    if plan.credential_env().is_some() && plan.models.symbols().iter().any(|m| m.deprecated) {
        // Required deprecated source types still participate in generated codecs.
        // Keep the unconfigured emitter's existing bytes and public annotations.
        out.push_str("// Generated codecs must reference required deprecated source types.\n// ignore_for_file: deprecated_member_use_from_same_package\n");
    }
    for model in plan.models.symbols() {
        let name = &model.name;
        doc(&mut out, &model.description, "");
        doc(
            &mut out,
            &format!(
                "Source: {}#{}",
                model.source.document(),
                model.source.pointer()
            ),
            "",
        );
        if model.deprecated {
            out.push_str("@Deprecated('Deprecated by the source contract')\n");
        }
        match &model.shape {
            Shape::Object { fields, extras } => {
                writeln!(
                    out,
                    "final class {name}{} {{",
                    if model.parents.is_empty() {
                        String::new()
                    } else {
                        format!(" implements {}", model.parents.join(", "))
                    }
                )
                .unwrap();
                for field in fields {
                    let ty = plan.models.optional_ty(field.target);
                    if let Some(target) = field.target {
                        doc(&mut out, &plan.models.symbols()[target].description, "  ");
                    }
                    doc(
                        &mut out,
                        &format!(
                            "Wire member {:?}; {}.",
                            field.wire_name,
                            if field.required {
                                "required"
                            } else {
                                "explicit absence/null"
                            }
                        ),
                        "  ",
                    );
                    if let Some(value) = &field.fixed {
                        writeln!(
                            out,
                            "  {ty} get {} => {};",
                            field.name,
                            field.target.map_or_else(
                                || literal(value),
                                |index| native_value(plan, index, value)
                            )
                        )
                        .unwrap();
                    } else {
                        writeln!(
                            out,
                            "  {} {};",
                            if field.required {
                                ty
                            } else {
                                format!("Presence<{ty}>")
                            },
                            field.name
                        )
                        .unwrap();
                    }
                }
                if !matches!(extras, Extras::Closed) {
                    let note = if matches!(extras, Extras::Checked) {
                        "Pattern/scoped wire fields; complete-object codecs check every value."
                    } else {
                        "Additional wire fields; validated again when encoded."
                    };
                    writeln!(
                        out,
                        "  /// {note}\n  final Map<String,{}> extraFields;",
                        extra_type(plan, *extras)
                    )
                    .unwrap();
                }
                if matches!(extras, Extras::Closed) && fields.iter().all(|f| f.fixed.is_some()) {
                    writeln!(out, "  {name}();").unwrap();
                } else {
                    writeln!(out, "  {name}({{").unwrap();
                    for field in fields.iter().filter(|f| f.fixed.is_none()) {
                        writeln!(
                            out,
                            "    {},",
                            if field.required {
                                format!("required this.{}", field.name)
                            } else {
                                format!("this.{} = const Absent()", field.name)
                            }
                        )
                        .unwrap();
                    }
                    if matches!(extras, Extras::Closed) {
                        out.push_str("  });\n");
                    } else {
                        let ty = extra_type(plan, *extras);
                        writeln!(out,"    Map<String,{ty}>? extraFields,\n  }}) : extraFields = Map.of(extraFields ?? <String,{ty}>{{}});").unwrap();
                    }
                }
                out.push_str("}\n");
            }
            Shape::Enum(values) => {
                writeln!(out, "enum {name} {{").unwrap();
                for (wire, member) in values {
                    doc(&mut out, &format!("Wire value {wire:?}."), "  ");
                    writeln!(out, "  {member}({}),", quote(wire)).unwrap();
                }
                writeln!(
                    out,
                    "  ;\n  const {name}(this.wireValue);\n  final String wireValue;\n}}"
                )
                .unwrap();
            }
            Shape::Union {
                targets,
                direct,
                variants,
            } => {
                writeln!(out, "sealed class {name} {{ const {name}._(); }}").unwrap();
                if !direct {
                    for (target, variant) in targets.iter().zip(variants) {
                        writeln!(out,"final class {variant} extends {name} {{\n  {} value;\n  {variant}(this.value) : super._();\n}}",plan.models.ty(*target)).unwrap();
                    }
                }
            }
            Shape::Checked => {
                writeln!(out,"final class {name} {{\n  {name}._(this.value);\n  final JsonValue value;\n  factory {name}.fromJson(JsonValue value) => {}.fromJson(value);\n}}",model.codec_name).unwrap();
            }
            _ => {
                writeln!(out, "typedef {name} = {};", plan.models.ty(model.index)).unwrap();
            }
        }
        writeln!(out,"/// Source-bound codec; every encode validates current mutable values.\nfinal {} = ModelCodec<{}>._({}, {}, _decode{}, _encode{});\n",model.codec_name,plan.models.ty(model.index),validation::source(&plan.program.nodes[model.index].source),model.index,model.index,model.index).unwrap();
        decode(plan, model, &mut out);
        encode(plan, model, &mut out);
    }
    out
}
fn decode(plan: &Plan, model: &DartModel, out: &mut String) {
    let i = model.index;
    let ty = plan.models.ty(i);
    writeln!(
        out,
        "{ty} _decode{i}(JsonValue value, _Conversion c) => c.nest(() {{"
    )
    .unwrap();
    if nullable(plan, model) {
        out.push_str("  if (value is JsonNull) { return null; }\n");
    }
    match &model.shape{
        Shape::Any|Shape::Contextual=>out.push_str("  return c.json(value);\n"),Shape::Never=>out.push_str("  return c.fail('false schema has no native value');\n"),Shape::Null=>out.push_str("  return null;\n"),
        Shape::Boolean=>out.push_str("  return (value as JsonBoolean).value;\n"),Shape::String=>out.push_str("  return c.string((value as JsonString).value);\n"),
        Shape::Number=>out.push_str("  c.json(value); return value as JsonNumber;\n"),Shape::Integer=>out.push_str("  c.json(value); return JsonInteger.parse((value as JsonNumber).token, maxBytes: _decodeLimits.maxNumberBytes);\n"),
        Shape::Alias(target)=>{writeln!(out,"  return _decode{target}(value, c){};",if plan.models.ty(*target).ends_with('?')&&!ty.ends_with('?'){"!"}else{""}).unwrap();}
        Shape::Array(target)=>{writeln!(out,"  final items = (value as JsonArray).values;\n  final result = <{}>[];\n  for (var n=0; n<items.length; n++) {{ result.add(c.child('$n', () => {})); }}\n  return result;",plan.models.optional_ty(*target),decode_expr(*target,"items[n]")).unwrap();}
        Shape::Object{fields,extras}=>{
            if !matches!(extras,Extras::Closed)||fields.iter().any(|f|f.fixed.is_none()){out.push_str("  final object = (value as JsonObject).values;\n");}
            writeln!(out,"  return {}(",model.name).unwrap();
            for f in fields.iter().filter(|f|f.fixed.is_none()){
                let key=quote(&f.wire_name);let expr=format!("c.child({key}, () => {})",decode_expr(f.target,&format!("object[{key}]!")));
                writeln!(out,"    {}: {},",f.name,if f.required{expr}else{format!("object.containsKey({key}) ? Present({expr}) : const Absent()")}).unwrap();
            }
            if !matches!(extras,Extras::Closed){writeln!(out,"    extraFields: <String,{}>{{ for (final entry in object.entries) if (!const <String>[{}].contains(entry.key)) c.string(entry.key): c.child(entry.key, () => {}) }},",extra_type(plan,*extras),fields.iter().map(|f|quote(&f.wire_name)).collect::<Vec<_>>().join(", "),decode_expr(extra_target(*extras),"entry.value")).unwrap();}
            out.push_str("  );\n");
        }
        Shape::Enum(values)=>{out.push_str("  final wire = (value as JsonString).value;\n");for(wire,member)in values{writeln!(out,"  if (wire == {}) {{ return {}.{member}; }}",quote(wire),model.name).unwrap();}out.push_str("  return c.fail('unknown enum value');\n");}
        Shape::Union{targets,direct,variants}=>{
            for(n,target)in targets.iter().enumerate(){writeln!(out,"  if (c.matches({target}, value)) {{ return {}; }}",if *direct{format!("_decode{target}(value,c)")}else{format!("{}(_decode{target}(value,c))",variants[n])}).unwrap();}
            out.push_str("  return c.fail('no union alternative accepted');\n");
        }
        Shape::Checked=>{writeln!(out,"  return {}._(c.json(value));",model.name).unwrap();}
    }
    out.push_str("});\n");
}
fn encode(plan: &Plan, model: &DartModel, out: &mut String) {
    let i = model.index;
    let ty = plan.models.ty(i);
    if ty == "Never" {
        writeln!(
            out,
            "JsonValue _encode{i}(Never value, _Conversion c) => value;\n"
        )
        .unwrap();
        return;
    }
    writeln!(
        out,
        "JsonValue _encode{i}({ty} value, _Conversion c) => c.nest(() {{"
    )
    .unwrap();
    if nullable(plan, model) {
        out.push_str("  if (value == null) { return const JsonNull(); }\n");
    }
    match &model.shape {
        Shape::Any | Shape::Contextual => out.push_str("  return c.json(value);\n"),
        Shape::Never => unreachable!(),
        Shape::Null => out.push_str("  return const JsonNull();\n"),
        Shape::Boolean => out.push_str("  return JsonBoolean(value);\n"),
        Shape::String => out.push_str("  return JsonString(c.string(value));\n"),
        Shape::Number | Shape::Integer => out.push_str("  return c.json(value);\n"),
        Shape::Alias(target) => {
            writeln!(out, "  return _encode{target}(value,c);").unwrap();
        }
        Shape::Array(target) => {
            writeln!(out,"  return c.object(value, () {{ final items=<JsonValue>[];\n    for (var n=0;n<value.length;n++) {{ items.add(c.child('$n', () => {})); }}\n    return JsonArray(items);\n  }});",encode_expr(*target,"value[n]")).unwrap();
        }
        Shape::Object { fields, extras } => {
            out.push_str("  return c.object(value, () {\n    final object=<String,JsonValue>{};\n");
            for (n, f) in fields.iter().enumerate() {
                let key = quote(&f.wire_name);
                if let Some(fixed) = &f.fixed {
                    writeln!(
                        out,
                        "    object[{key}] = c.child({key}, () => c.json({}));",
                        literal(fixed)
                    )
                    .unwrap();
                } else if f.required {
                    writeln!(
                        out,
                        "    object[{key}] = c.child({key}, () => {});",
                        encode_expr(f.target, &format!("value.{}", f.name))
                    )
                    .unwrap();
                } else {
                    writeln!(out,"    final member{n}=value.{}; if(member{n} is Present<{}>) {{ object[{key}] = c.child({key}, () => {}); }}",f.name,plan.models.optional_ty(f.target),encode_expr(f.target,&format!("member{n}.value"))).unwrap();
                }
            }
            if !matches!(extras, Extras::Closed) {
                writeln!(out,"    for(final entry in value.extraFields.entries) {{ c.spend();\n      if(const <String>[{}].contains(entry.key)) {{ c.fail('extra field collides with declared member'); }}\n      object[c.string(entry.key)] = c.child(entry.key, () => {});\n    }}",fields.iter().map(|f|quote(&f.wire_name)).collect::<Vec<_>>().join(", "),encode_expr(extra_target(*extras),"entry.value")).unwrap();
            }
            out.push_str("    return JsonObject(object);\n  });\n");
        }
        Shape::Enum(_) => out.push_str("  return JsonString(value.wireValue);\n"),
        Shape::Union {
            targets,
            direct,
            variants,
        } => {
            if !direct {
                out.push_str("  return c.object(value, () {\n");
            }
            out.push_str("    switch(value) {\n");
            for (n, target) in targets.iter().enumerate() {
                let name = if *direct {
                    &plan.models.symbols()[plan.models.concrete(*target)].name
                } else {
                    &variants[n]
                };
                writeln!(
                    out,
                    "      case {name}(): return _encode{target}({},c);",
                    if *direct { "value" } else { "value.value" }
                )
                .unwrap();
            }
            out.push_str("    }\n");
            if !direct {
                out.push_str("  });\n");
            }
        }
        Shape::Checked => out.push_str("  return c.json(value.value);\n"),
    }
    out.push_str("});\n");
}
pub(super) fn native_value(plan: &Plan, index: usize, value: &Value) -> String {
    let model = &plan.models.symbols()[index];
    if value.is_null() && nullable(plan, model) {
        return "null".into();
    }
    match &model.shape {
        Shape::Alias(target) => native_value(plan, *target, value),
        Shape::Null | Shape::Boolean => value.to_string(),
        Shape::String => quote(value.as_str().expect("validated string")),
        Shape::Number => format!("JsonNumber.parse({})", quote(&value.to_string())),
        Shape::Integer => format!("JsonInteger.parse({})", quote(&value.to_string())),
        Shape::Any | Shape::Contextual => literal(value),
        Shape::Array(target) => format!(
            "<{}>[{}]",
            plan.models.optional_ty(*target),
            value
                .as_array()
                .unwrap()
                .iter()
                .map(|v| target.map_or_else(|| literal(v), |i| native_value(plan, i, v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Shape::Enum(values) => format!(
            "{}.{}",
            model.name,
            values
                .iter()
                .find(|(wire, _)| Some(wire.as_str()) == value.as_str())
                .unwrap()
                .1
        ),
        Shape::Object { fields, extras } => {
            let object = value.as_object().unwrap();
            let mut args = Vec::new();
            for f in fields.iter().filter(|f| f.fixed.is_none()) {
                if let Some(value) = object.get(&f.wire_name) {
                    let v = f
                        .target
                        .map_or_else(|| literal(value), |i| native_value(plan, i, value));
                    args.push(format!(
                        "{}: {}",
                        f.name,
                        if f.required {
                            v
                        } else {
                            format!("Present({v})")
                        }
                    ));
                }
            }
            let extra = object
                .iter()
                .filter(|(key, _)| !fields.iter().any(|f| &f.wire_name == *key))
                .map(|(key, v)| {
                    format!(
                        "{}: {}",
                        quote(key),
                        extra_target(*extras)
                            .map_or_else(|| literal(v), |i| native_value(plan, i, v))
                    )
                })
                .collect::<Vec<_>>();
            if !extra.is_empty() {
                args.push(format!("extraFields: {{{}}}", extra.join(", ")));
            }
            format!("{}({})", model.name, args.join(", "))
        }
        Shape::Union {
            targets,
            direct,
            variants,
        } => {
            for (n, target) in targets.iter().enumerate() {
                if matches!(
                    plan.compiled
                        .validate(&plan.models.symbols()[*target].source, value),
                    suspect_schema::OwnedOutcome::Valid
                ) {
                    let v = native_value(plan, *target, value);
                    return if *direct {
                        v
                    } else {
                        format!("{}({v})", variants[n])
                    };
                }
            }
            format!("{}.fromJson({})", model.codec_name, literal(value))
        }
        Shape::Checked => format!("{}.fromJson({})", model.name, literal(value)),
        Shape::Never => format!("{}.fromJson({})", model.codec_name, literal(value)),
    }
}

fn index(plan: &Plan) -> String {
    use crate::first_request::Call;
    crate::first_request::index(
        &plan.config.package.name,
        plan.operations.iter().map(|op| {
            let parameters = op.parameters.iter().filter(|p| p.required);
            let body = op.body.iter().filter(|body| body.required);
            let call = Call {
                name: op.method_name.clone(),
                required: parameters
                    .map(|p| p.name.clone())
                    .chain(body.map(|_| "body".to_owned()))
                    .collect(),
            };
            (&op.wire, call)
        }),
    )
}
