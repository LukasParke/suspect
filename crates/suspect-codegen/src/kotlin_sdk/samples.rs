//! Native constructor examples from the shared protocol example plan.
use super::{
    emit::{header, quote},
    models::{Additional, Shape},
    *,
};
use crate::examples::{ExampleEntry, ExampleRole};
use serde_json::Value;
use std::fmt::Write;
use suspect_ir::contract::SchemaId;
use suspect_schema::{Config, OwnedCompiler, OwnedOutcome, OwnedSchema};

pub(super) struct NativeValue {
    codec: String,
    expression: String,
    json: String,
}
pub(super) struct NativeCall {
    operation: usize,
    invocation: String,
    response: Option<String>,
}
pub(super) struct Samples<'a> {
    values: Vec<NativeValue>,
    calls: Vec<NativeCall>,
    first: Option<usize>,
    marker: std::marker::PhantomData<&'a Plan>,
}

pub(super) fn plan(plan: &Plan) -> Result<Samples<'_>, Vec<HttpDiagnostic>> {
    let roots = plan
        .models
        .symbols()
        .iter()
        .map(|s| s.source.clone())
        .collect::<Vec<_>>();
    let compiler = OwnedCompiler::new(Config {
        max_depth: 128,
        ..Default::default()
    });
    let validator = if plan.program.version == suspect_schema::OwnedProgram::V3_VERSION {
        compiler.compile_v3(plan.contract.clone(), &roots)
    } else if plan.program.version == suspect_schema::OwnedProgram::V2_VERSION {
        compiler.compile_v2(plan.contract.clone(), &roots)
    } else {
        compiler.compile(plan.contract.clone(), &roots)
    }
    .map_err(|errors| {
        errors
            .into_iter()
            .map(|e| HttpDiagnostic {
                source: e.source,
                at: e.span.unwrap_or(0..0),
                code: "kotlin-example-validation",
                message: e.message,
            })
            .collect::<Vec<_>>()
    })?;
    let mut result = Samples {
        values: Vec::new(),
        calls: Vec::new(),
        first: None,
        marker: std::marker::PhantomData,
    };
    let mut budget = 100_000;
    for (i, op) in plan.operations.iter().enumerate() {
        let Some(examples) = plan
            .examples
            .operations()
            .iter()
            .find(|e| e.source == op.source)
        else {
            continue;
        };
        for entry in &examples.entries {
            if let Some(symbol) = plan.models.symbol(&entry.schema)
                && let Some(expression) = lower(
                    plan,
                    &validator,
                    &entry.schema,
                    &entry.value,
                    &mut budget,
                    0,
                )
            {
                result.values.push(NativeValue {
                    codec: symbol.codec_name.clone(),
                    expression,
                    json: entry.value.to_string(),
                });
            }
        }
        let mut args = Vec::new();
        let mut request_media = None;
        let mut complete = true;
        for p in op.parameters.iter().filter(|p| p.required) {
            if let Some(entry) = examples
                .entries
                .iter()
                .find(|e| e.schema == p.schema && matches!(e.role, ExampleRole::Parameter { .. }))
            {
                if let Some(value) = lower(
                    plan,
                    &validator,
                    &entry.schema,
                    &entry.value,
                    &mut budget,
                    0,
                ) {
                    args.push(format!("{} = {value}", p.name));
                } else {
                    complete = false;
                }
            } else {
                complete = false;
            }
        }
        if let Some(body) = &op.body
            && body.required
        {
            let mut chosen = None;
            for m in &body.media {
                if let Some(value) =
                    media_expression(plan, &validator, m, &examples.entries, None, &mut budget)
                {
                    chosen = Some(if let Some(choice) = &body.choice_type {
                        format!("{choice}.{}({value})", m.name)
                    } else {
                        value
                    });
                    if !matches!(
                        m.wire.media_type().range(),
                        wire::MediaRange::Concrete { .. }
                    ) {
                        request_media =
                            Some(concrete(m.wire.media_type(), "application/octet-stream"));
                    }
                    break;
                }
            }
            if let Some(value) = chosen {
                args.push(format!("body = {value}"));
            } else {
                complete = false;
            }
        }
        if !complete {
            continue;
        }
        let mut call_args = if args.is_empty() {
            Vec::new()
        } else {
            vec![call(&op.input_type, &args)]
        };
        if let Some(media) = request_media {
            call_args.push(format!(
                "requestOptions = RequestOptions(requestMedia = {})",
                quote(&media)
            ));
        }
        let invocation = call(&format!("client.{}", op.method_name), &call_args);
        let response = op.responses.iter().filter(|r| r.success).find_map(|r| {
            response_expression(plan, &validator, op, i, r, &examples.entries, &mut budget)
        });
        result.calls.push(NativeCall {
            operation: i,
            invocation,
            response,
        });
    }
    result.first = crate::first_request::ranked(&plan.protocol, &result.calls, |call| {
        plan.operations[call.operation]
            .wire
            .source()
            .use_site()
            .source()
    })
    .into_iter()
    .next()
    .and_then(|first| {
        result
            .calls
            .iter()
            .position(|call| call.operation == first.operation)
    });
    Ok(result)
}

fn entry_for<'a>(
    entries: &'a [ExampleEntry],
    id: &SchemaId,
    status: Option<&str>,
) -> Option<&'a ExampleEntry> {
    entries.iter().find(|e| {
        e.schema == *id
            && match status {
                None => !e.role.is_response(),
                Some(status) => match &e.role {
                    ExampleRole::Response { status: n } => n.to_string() == status,
                    ExampleRole::ResponsePattern { status: s }
                    | ExampleRole::ResponseItem { status: s }
                    | ExampleRole::ResponsePart { status: s, .. }
                    | ExampleRole::ResponsePartHeader { status: s, .. }
                    | ExampleRole::ResponseHeader { status: s, .. } => s == status,
                    _ => false,
                },
            }
    })
}
fn media_expression(
    plan: &Plan,
    validator: &OwnedSchema,
    media: &PlannedMedia,
    entries: &[ExampleEntry],
    status: Option<&str>,
    budget: &mut usize,
) -> Option<String> {
    if let Some(form) = &media.form {
        return form_expression(plan, validator, form, entries, status, budget);
    }
    if let Some(id) = &media.schema {
        let entry = entry_for(entries, id, status)?;
        let minimal = if status.is_none() {
            minimal(plan, validator, id, &entry.value)
        } else {
            entry.value.clone()
        };
        let expression = lower(plan, validator, id, &minimal, budget, 0)?;
        return Some(if matches!(media.ty, NativeType::Flow(_)) {
            format!("kotlinx.coroutines.flow.flowOf({expression})")
        } else {
            expression
        });
    }
    Some(match media.ty {
        NativeType::Bytes => {
            let wire::Representation::Binary { bytes, .. } = media.wire.representation() else {
                return None;
            };
            if bytes.max_bytes() == 0 {
                "byteArrayOf()".into()
            } else {
                "byteArrayOf(0)".into()
            }
        }
        NativeType::Json => "JsonObject(emptyMap())".into(),
        NativeType::String => quote("example"),
        NativeType::Boolean => "false".into(),
        NativeType::Number => "JsonNumber.of(0L)".into(),
        NativeType::Unit => "Unit".into(),
        _ => return None,
    })
}
fn form_expression(
    plan: &Plan,
    validator: &OwnedSchema,
    form: &PlannedForm,
    entries: &[ExampleEntry],
    status: Option<&str>,
    budget: &mut usize,
) -> Option<String> {
    let minimum = form
        .rules
        .min_properties()
        .map_or(0, |v| *v.value() as usize);
    let mut args = Vec::new();
    for part in &form.fields {
        if !part.wire.required() && args.len() >= minimum {
            continue;
        }
        let mut value = if matches!(&part.value_type,NativeType::Named(n)if n=="Upload") {
            let wire::PartRepresentation::Binary { bytes } = part.wire.representation() else {
                return None;
            };
            format!(
                "Upload({}, filename = \"example.bin\")",
                if bytes.max_bytes() == 0 {
                    "byteArrayOf()"
                } else {
                    "byteArrayOf(0)"
                }
            )
        } else {
            let id = match &part.value_type {
                NativeType::Model(id) => id,
                _ => return None,
            };
            let entry = entry_for(entries, id, status)?;
            lower(plan, validator, id, &entry.value, budget, 0)?
        };
        if let Some(wrapper) = &part.wrapper {
            let mut parameters = vec![format!("value = {value}")];
            if let Some(name) = &part.headers_type {
                let mut headers = Vec::new();
                for h in part.headers.iter().filter(|h| h.wire.required()) {
                    let id = h.wire.codec().schema().id();
                    let entry = entry_for(entries, id, status)?;
                    headers.push(format!(
                        "{} = {}",
                        h.name,
                        lower(plan, validator, id, &entry.value, budget, 0)?
                    ));
                }
                parameters.push(format!("headers = {}", call(name, &headers)));
            }
            if part.wire.content_types().len() != 1
                || part
                    .wire
                    .content_types()
                    .first()
                    .is_some_and(|m| !matches!(m.range(), wire::MediaRange::Concrete { .. }))
            {
                let first = part.wire.content_types().first()?;
                parameters.push(format!(
                    "contentType = {}",
                    quote(&concrete(first, "application/octet-stream"))
                ));
            }
            value = call(wrapper, &parameters);
        }
        if part.wire.multiplicity() == wire::PartMultiplicity::RepeatedArrayItems {
            value = format!("listOf({value})");
        }
        args.push(format!(
            "{} = {}",
            part.name,
            if part.wire.required() {
                value
            } else {
                format!("Presence.Present({value})")
            }
        ));
    }
    if args.len() < minimum
        || form
            .rules
            .max_properties()
            .is_some_and(|v| args.len() as u64 > *v.value())
    {
        return None;
    }
    Some(call(&form.name, &args))
}
fn concrete(media: &wire::MediaType, fallback: &str) -> String {
    match media.range() {
        wire::MediaRange::Concrete { .. } => media.declared().into(),
        wire::MediaRange::Type { type_name } => format!(
            "{type_name}/{}",
            if type_name == "text" {
                "plain"
            } else {
                "octet-stream"
            }
        ),
        _ => fallback.into(),
    }
}
fn response_expression(
    plan: &Plan,
    validator: &OwnedSchema,
    op: &PlannedOperation,
    oi: usize,
    r: &PlannedResponse,
    entries: &[ExampleEntry],
    budget: &mut usize,
) -> Option<String> {
    let status = match r.status {
        wire::ResponseStatus::Exact(n) => n,
        wire::ResponseStatus::Range(n) => (n as u16) * 100,
        wire::ResponseStatus::Default => (200..300).find(|s| {
            op.wire.match_response(*s, None).is_err()
                || op
                    .wire
                    .responses()
                    .iter()
                    .all(|r| !matches!(r.status(),wire::ResponseStatus::Exact(n)if n==*s))
        })?,
    };
    let mut headers = Vec::new();
    for h in r.headers.iter().filter(|h| h.wire.required()) {
        let entry = entry_for(entries, h.wire.codec().schema().id(), Some(&r.status_key))?;
        headers.push(format!(
            "{} to listOf({})",
            quote(h.wire.name()),
            quote(h.wire.serialize(&entry.value).ok()?.value())
        ));
    }
    if r.disposition == wire::ResponseBodyDisposition::ForbiddenByHttp {
        return Some(format!(
            "HttpResponse({status}, mapOf({}), byteArrayOf())",
            headers.join(",")
        ));
    }
    let Some(media) = &r.media else {
        return Some(format!(
            "HttpResponse({status}, mapOf({}), byteArrayOf(0))",
            headers.join(",")
        ));
    };
    let actual = concrete(
        media.wire.media_type(),
        if matches!(media.ty, NativeType::Json | NativeType::Model(_)) {
            "application/json"
        } else {
            "application/octet-stream"
        },
    );
    let bytes = if r.stream {
        let id = media.schema.as_ref()?;
        let entry = entry_for(entries, id, Some(&r.status_key))?;
        let wire::Representation::Stream { stream } = media.wire.representation() else {
            return None;
        };
        let text = if stream.framing() == wire::StreamFraming::JsonLines {
            format!("{}\n", entry.value)
        } else {
            let value = entry.value.as_object()?;
            let mut text = String::new();
            for key in ["event", "id"] {
                if let Some(value) = value.get(key) {
                    let value = value.as_str()?;
                    if value.contains(['\n', '\r', '\0']) {
                        return None;
                    }
                    writeln!(text, "{key}: {value}").unwrap();
                }
            }
            if let Some(value) = value.get("retry") {
                writeln!(text, "retry: {}", value.as_u64()?).unwrap();
            }
            for line in value.get("data")?.as_str()?.split('\n') {
                writeln!(text, "data: {line}").unwrap();
            }
            text.push('\n');
            text
        };
        format!("{}.toByteArray(Charsets.UTF_8)", quote(&text))
    } else {
        let value = media_expression(plan, validator, media, entries, Some(&r.status_key), budget)?;
        let prepared = rich_emit::encode_type(plan, &media.ty, &value, "modelBudget", &r.source);
        let mi = r.media_index?;
        return Some(format!(
            "run {{ val modelBudget = ModelBudget(CodecLimits()) {{}}; val encoded = encodeBody((ProtocolData.operations[{oi}].array(\"responses\")[{}] as JsonObject).array(\"media\")[{mi}] as JsonObject, {prepared}, {}, ProtocolBudget(Json.MAX_BYTES) {{}}); HttpResponse({status}, mapOf({}\"Content-Type\" to listOf(encoded.second)), encoded.first) }}",
            r.response_index,
            quote(&actual),
            if headers.is_empty() {
                String::new()
            } else {
                headers.join(",") + ","
            }
        ));
    };
    headers.push(format!("\"Content-Type\" to listOf({})", quote(&actual)));
    Some(format!(
        "HttpResponse({status}, mapOf({}), {bytes})",
        headers.join(",")
    ))
}

/// Every example is a function of its own: the compiler's work on one coroutine
/// grows with the square of its size, and a JVM method holds at most 64 KiB.
pub(super) fn examples(plan: &Plan, samples: &Samples<'_>) -> String {
    let mut main = String::new();
    let mut functions = String::new();
    for (i, v) in samples.values.iter().enumerate() {
        writeln!(main, "        value{i}()").unwrap();
        writeln!(
            functions,
            "    private fun value{i}() {{\n        val value = {}\n        check(Json.parse(Codecs.{}.encode(value)) == Json.parse({}))\n    }}",
            v.expression.replace('\n', "\n        "),
            v.codec,
            quote(&v.json)
        )
        .unwrap();
    }
    let mut count = 0;
    for (c, call) in samples.calls.iter().enumerate() {
        let Some(response) = &call.response else {
            continue;
        };
        let invocation = if samples.first == Some(c) {
            "Quickstart.firstRequest(client)"
        } else {
            &call.invocation
        };
        let invocation = if plan.operations[call.operation].flow {
            format!("check({invocation}.toList().isNotEmpty())")
        } else {
            invocation.to_owned()
        };
        let credentials = fixture_credentials(plan);
        let needed =
            wire::client_parameters::needed(plan.protocol(), &plan.operations[call.operation].wire);
        let parameters = if needed.is_empty() {
            String::new()
        } else {
            format!(
                ", parameters = {}",
                super::client_parameters::literal(&needed)
            )
        };
        writeln!(main, "        call{c}()").unwrap();
        writeln!(
            functions,
            "    private suspend fun call{c}() {{\n        Client({credentials}, Transport {{ {response} }}, ClientOptions(serverUrl = java.net.URI(\"http://127.0.0.1/api\"){parameters})).use {{ client ->\n            {invocation}\n        }}\n    }}"
        )
        .unwrap();
        count += 1;
    }
    header(plan)
        + "import kotlinx.coroutines.runBlocking\nimport kotlinx.coroutines.flow.toList\n\n/** Executable native constructors and protocol calls from validated source values. */\npublic object GeneratedExamples {\n    /** Run the packaged source examples. */\n    @JvmStatic public fun main(args: Array<String>) = runBlocking {\n"
        + &main
        + &format!("        println(\"Kotlin protocol constructor examples passed: {count} calls\")\n    }}\n\n")
        + &functions
        + "}\n"
}

fn fixture_credentials(plan: &Plan) -> String {
    format!(
        "Credentials({})",
        plan.credentials
            .values()
            .map(|c| format!(
                "{} = {}",
                c.name,
                match c.wire.credential() {
                    wire::CredentialHook::Basic =>
                        "BasicCredentials(\"example-user\", \"example-token\")",
                    wire::CredentialHook::OAuth2 { .. }
                    | wire::CredentialHook::OpenIdConnect { .. } =>
                        "CredentialProvider { \"Bearer example-token\" }",
                    _ => "\"example-token\"",
                }
            ))
            .collect::<Vec<_>>()
            .join(",")
    )
}
/// The operation of the first request and a complete program that calls it:
/// credentials and the server come from the environment, and the answer is
/// printed.
pub(super) fn quickstart<'a>(
    plan: &'a Plan,
    samples: &Samples<'_>,
) -> Option<crate::first_request::Example<'a>> {
    use crate::first_request::{CredentialKind, SERVER, credentials, needs_server};
    let sample = &samples.calls[samples.first?];
    let op = &plan.operations[sample.operation];
    let mut arguments = Vec::new();
    let credentials = credentials(&op.wire, plan.credential_env());
    let environment = plan.credential_env().is_some() && credentials.is_empty();
    if !environment {
        let requirements = op
            .wire
            .security()
            .alternatives()
            .first()
            .map_or(&[][..], |alternative| alternative.requirements());
        let values = credentials
            .iter()
            .zip(requirements)
            .map(|(credential, requirement)| {
                let name = &plan.credentials[plan.credential_source(requirement)].name;
                let variable = format!("System.getenv({})", quote(&credential.variable));
                match credential.kind {
                    CredentialKind::Token => format!("{name} = {variable}"),
                    CredentialKind::Basic => format!(
                        "{name} = BasicCredentials(System.getenv({}), {variable})",
                        quote(&credential.user_variable())
                    ),
                    CredentialKind::Authorization => {
                        format!("{name} = CredentialProvider {{ \"Bearer \" + {variable} }}")
                    }
                }
            })
            .collect::<Vec<_>>();
        arguments.push(format!("Credentials({})", values.join(", ")));
    }
    let mut options = Vec::new();
    if needs_server(&op.wire) {
        options.push(format!(
            "serverUrl = java.net.URI(System.getenv({}))",
            quote(SERVER)
        ));
    }
    let needed = wire::client_parameters::needed(plan.protocol(), &op.wire);
    if !needed.is_empty() {
        options.push(format!(
            "parameters = {}",
            super::client_parameters::literal(&needed)
        ));
    }
    if !options.is_empty() {
        arguments.push(format!("options = ClientOptions({})", options.join(", ")));
    }
    let arguments = if arguments.len() > 1 {
        format!(
            "(\n{}        )",
            arguments
                .iter()
                .map(|argument| format!("            {argument},\n"))
                .collect::<String>()
        )
    } else {
        format!("({})", arguments.concat())
    };
    let answer = if op.result_data_type.is_some() {
        "data"
    } else {
        "response.status"
    };
    let (print, function, result) = if op.flow {
        (
            format!("firstRequest(client).collect {{ println(it.{answer}) }}"),
            "fun",
            format!("Flow<{}>", op.result_type),
        )
    } else {
        (
            format!("println(firstRequest(client).{answer})"),
            "suspend fun",
            op.result_type.clone(),
        )
    };
    let flow = if op.flow {
        "import kotlinx.coroutines.flow.Flow\nimport kotlinx.coroutines.flow.collect\n"
    } else {
        ""
    };
    let program = |object: &str, about: &str, body: &str| {
        format!(
            "{flow}import kotlinx.coroutines.runBlocking\n\n/** {about} */\npublic object {object} {{\n    /** Create a client, call the API and print the answer. */\n    @JvmStatic\n    public fun main(args: Array<String>): Unit = runBlocking {{\n        Client{}{arguments}.use {{ client ->\n{body}        }}\n    }}\n\n    /** Call the API. */\n    public {function} firstRequest(client: Client): {result} =\n        {}\n}}\n",
            if environment { ".fromEnv" } else { "" },
            sample.invocation.replace('\n', "\n        ")
        )
    };
    // The program calls its own function, the snippet the client itself.
    let failure = |print: &str| {
        format!(
            "try {{\n    {print}\n}} catch (error: ApiException) {{\n    System.err.println(\"HTTP ${{error.response.status}}\")\n}} catch (error: SdkException) {{\n    System.err.println(\"${{error.kind}}: ${{error.message}}\")\n}}\n"
        )
    };
    let indented = failure(&print)
        .lines()
        .map(|line| format!("            {line}\n"))
        .collect::<String>();
    Some(crate::first_request::Example {
        operation: &op.wire,
        program: program(
            "Quickstart",
            "The first request from the README.",
            &format!("            {print}\n"),
        ),
        failure_program: program(
            "HandleErrors",
            "The failures of a call, from the README.",
            &indented,
        ),
        failure: failure(&print.replace(
            "firstRequest(client)",
            &sample.invocation.replace('\n', "\n    "),
        )),
    })
}

pub(super) fn quickstart_manifest(plan: &Plan, samples: &Samples<'_>) -> Option<Value> {
    let call = &samples.calls[samples.first?];
    let op = &plan.operations[call.operation];
    let response = op.responses.iter().find(|r| {
        r.success && !r.stream && matches!(r.disposition, wire::ResponseBodyDisposition::Declared)
    })?;
    let wire::ResponseStatus::Exact(status) = response.status else {
        return None;
    };
    let id = response.schema.as_ref()?;
    let examples = plan
        .examples
        .operations()
        .iter()
        .find(|e| e.source == op.source)?;
    let entry = entry_for(&examples.entries, id, Some(&response.status_key))?;
    Some(
        serde_json::json!({"operationId":op.operation_id,"method":op.wire.method().as_str(),"response":{"status":status,"value":entry.value}}),
    )
}
fn minimal(plan: &Plan, validator: &OwnedSchema, id: &SchemaId, value: &Value) -> Value {
    let target = plan.models.target(id);
    if let Shape::Object { fields, .. } = &target.shape
        && let Some(object) = value.as_object()
    {
        let candidate = Value::Object(
            fields
                .iter()
                .filter(|f| f.required)
                .filter_map(|f| {
                    object
                        .get(&f.wire_name)
                        .map(|v| (f.wire_name.clone(), v.clone()))
                })
                .collect(),
        );
        if validator.validate(id, &candidate) == OwnedOutcome::Valid {
            return candidate;
        }
    }
    value.clone()
}
fn call(name: &str, args: &[String]) -> String {
    let text = args.join(", ");
    if text.len() < 100 && !text.contains('\n') {
        format!("{name}({text})")
    } else {
        format!(
            "{name}(\n    {}\n)",
            args.join(",\n").replace('\n', "\n    ")
        )
    }
}
fn lower(
    plan: &Plan,
    validator: &OwnedSchema,
    id: &SchemaId,
    value: &Value,
    remaining: &mut usize,
    depth: usize,
) -> Option<String> {
    *remaining = remaining.checked_sub(1)?;
    if depth >= 128 {
        return None;
    }
    let s = plan.models.get(id);
    if value.is_null() && (s.nullable || matches!(s.shape, Shape::Null)) {
        return Some("null".into());
    }
    let mut child = |id, value| lower(plan, validator, id, value, remaining, depth + 1);
    Some(match &s.shape {
        Shape::Any => json_value(value),
        Shape::CheckedJson => call(&s.name, &[format!("value = {}", json_value(value))]),
        Shape::Never | Shape::Null => return None,
        Shape::Boolean => value.as_bool()?.to_string(),
        Shape::String => quote(value.as_str()?),
        Shape::Number => number(value),
        Shape::Alias(id) => child(id, value)?,
        Shape::Array(item) => {
            let values = value.as_array()?;
            if values.is_empty() {
                format!(
                    "emptyList<{}>()",
                    item.as_ref().map_or("JsonValue", |id| plan
                        .models
                        .get(id)
                        .kotlin_type
                        .as_str())
                )
            } else {
                call(
                    "listOf",
                    &values
                        .iter()
                        .map(|v| {
                            item.as_ref()
                                .map_or_else(|| Some(json_value(v)), |id| child(id, v))
                        })
                        .collect::<Option<Vec<_>>>()?,
                )
            }
        }
        Shape::StringEnum(values) => {
            let (name, _) = values
                .iter()
                .find(|(_, wire)| Some(wire.as_str()) == value.as_str())?;
            format!("{}.{name}", s.name)
        }
        Shape::Object { fields, additional } => {
            let object = value.as_object()?;
            let mut args = Vec::new();
            for f in fields {
                if f.constant.is_some() {
                    continue;
                }
                if let Some(value) = object.get(&f.wire_name) {
                    let value = child(&f.schema, value)?;
                    args.push(format!(
                        "{} = {}",
                        f.name,
                        if f.required {
                            value
                        } else {
                            format!("Presence.Present({value})")
                        }
                    ));
                } else if f.required {
                    return None;
                }
            }
            let mut extra = Vec::new();
            for (key, value) in object {
                if fields.iter().any(|f| f.wire_name == *key) {
                    continue;
                }
                let value = match additional {
                    Additional::Closed => return None,
                    Additional::Any | Additional::Scoped => json_value(value),
                    Additional::Typed(id) => child(id, value)?,
                };
                extra.push(format!("{} to {value}", quote(key)));
            }
            if !extra.is_empty() {
                args.push(format!("additionalProperties = {}", call("mapOf", &extra)));
            }
            call(&s.name, &args)
        }
        Shape::Union { variants, .. } => {
            let mut selected = None;
            for (name, id) in variants {
                match validator.validate(id, value) {
                    OwnedOutcome::Valid if selected.is_none() => selected = Some((name, id)),
                    OwnedOutcome::EvaluationFailure(_) => return None,
                    _ => {}
                }
            }
            let (name, id) = selected?;
            call(&format!("{}.{name}", s.name), &[child(id, value)?])
        }
    })
}
fn number(value: &Value) -> String {
    let token = value.to_string();
    if let Ok(value) = token.parse::<i64>()
        && value != i64::MIN
        && token == value.to_string()
    {
        format!("JsonNumber.of({value}L)")
    } else {
        format!("JsonNumber.parse({})", quote(&token))
    }
}
fn json_value(value: &Value) -> String {
    match value {
        Value::Null => "JsonNull".into(),
        Value::Bool(v) => format!("JsonBoolean({v})"),
        Value::String(v) => format!("JsonString({})", quote(v)),
        Value::Number(_) => number(value),
        Value::Array(v) => format!(
            "JsonArray({})",
            if v.is_empty() {
                "emptyList()".into()
            } else {
                call("listOf", &v.iter().map(json_value).collect::<Vec<_>>())
            }
        ),
        Value::Object(v) => format!(
            "JsonObject({})",
            if v.is_empty() {
                "emptyMap()".into()
            } else {
                call(
                    "mapOf",
                    &v.iter()
                        .map(|(k, v)| format!("{} to {}", quote(k), json_value(v)))
                        .collect::<Vec<_>>(),
                )
            }
        ),
    }
}
