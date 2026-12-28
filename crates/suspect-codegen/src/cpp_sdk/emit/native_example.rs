//! Native constructor examples from the same descriptors and validated values.
use super::super::models::{Extras, Shape};
use super::super::{PlannedOperation, PlannedPart, ValueKind, ValueType};
use super::{SdkPlan, string};
use crate::examples::{ExampleEntry, ExampleRole};
use crate::http_protocol as w;
use std::fmt::Write;
use suspect_schema::{OwnedCompiler, OwnedOutcome, OwnedSchema};

pub(super) struct NativeExample {
    pub source: String,
}

pub(super) fn example(plan: &SdkPlan) -> Option<NativeExample> {
    let validator = validator(plan)?;
    let mut operations = plan.operations.iter().collect::<Vec<_>>();
    operations.sort_by_key(|op| op.body.is_none());
    for op in operations {
        let credential = if let Some(alternative) = op.wire.security().alternatives().first() {
            if alternative.is_anonymous() {
                None
            } else if alternative.requirements().len() == 1
                && matches!(
                    alternative.requirements()[0].credential(),
                    w::CredentialHook::Bearer { .. }
                )
            {
                Some(plan.credential_for(&alternative.requirements()[0]))
            } else {
                continue;
            }
        } else {
            None
        };
        let Some(examples) = plan
            .examples
            .operations()
            .iter()
            .find(|e| &e.source == op.wire.source().terminal().source())
        else {
            continue;
        };
        let Some(response) = response_fixture(op, &examples.entries) else {
            continue;
        };
        let mut out = format!(
            "/** @file client.cpp Native constructors from validated source examples.\n * Byte payloads, where present, are explicit demonstration Bytes.\n * Run without arguments for the explicitly configured fixture transport. */\n#include \"{}/sdk.hpp\"\n#include <iostream>\nusing namespace {};\nclass FixtureTransport final : public Transport {{\npublic:\n    Result<HttpResponse, TransportError> send(const HttpRequest& request, const TransportOptions& options) const override {{\n        if (request.method != {} || options.stop.stop_requested()) {{\n            TransportError error; error.message = \"fixture request mismatch\";\n            return Result<HttpResponse, TransportError>::failure(std::move(error));\n        }}\n        return Result<HttpResponse, TransportError>::success({response});\n    }}\n}};\n",
            plan.config.name,
            plan.config.namespace,
            string(op.wire.method().as_str()),
        );
        let mut callsite = String::from("int first_request(Client& client) {\n");
        let Some(values) = arguments(plan, &validator, op, &examples.entries) else {
            continue;
        };
        let mut args = Vec::new();
        for argument in values {
            writeln!(
                callsite,
                "    // Source-validated values; exact origins are in docs/coverage.json."
            )
            .unwrap();
            if argument.body {
                writeln!(callsite, "    auto body = {};", argument.expression).unwrap();
                args.push("std::move(body)".into());
            } else {
                args.push(argument.expression);
            }
        }
        let input = if args.is_empty() {
            String::new()
        } else {
            format!("{}({})", op.input_type, args.join(", "))
        };
        writeln!(callsite,"    auto result = client.{}({input});\n    if (!result) {{\n        std::cerr << describe(result.error()) << '\\n';\n        return 1;\n    }}\n    std::visit([](const auto& response) {{ std::cout << response.response.status << '\\n'; }}, result.value());\n    return 0;\n}}",op.method_name).unwrap();
        out.push_str(&callsite);
        writeln!(out,"\nint main(int argc, char** argv) {{\n    (void)argv; Credentials credentials;\n    {}\n    if (argc > 1) {{\n#if defined({}_HAS_CURL)\n        auto connected = Client::with_curl(std::move(credentials));\n        if (!connected) {{ std::cerr << connected.error().message; return 2; }}\n        return first_request(connected.value());\n#else\n        std::cerr << \"Build with SUSPECT_SDK_WITH_CURL for network execution\"; return 2;\n#endif\n    }}\n    ClientOptions fixture; fixture.server_url = \"https://fixture.invalid\";\n    Client client(std::make_shared<FixtureTransport>(), std::move(credentials), fixture);\n    return first_request(client);\n}}",credential.map(|c|format!("credentials.{} = argc > 1 ? argv[1] : \"example-fixture-token\";",c.field_name)).unwrap_or_default(),plan.config.name).unwrap();
        return Some(NativeExample {
            source: out,
        });
    }
    None
}

fn validator(plan: &SdkPlan) -> Option<OwnedSchema> {
    let roots = plan
        .models
        .symbols()
        .map(|s| s.source.clone())
        .collect::<Vec<_>>();
    let compiler = OwnedCompiler::new(plan.config.validation.clone());
    if plan.program.version == suspect_schema::OwnedProgram::V3_VERSION {
        compiler.compile_v3(plan.contract.clone(), &roots)
    } else if plan.program.version == suspect_schema::OwnedProgram::V2_VERSION {
        compiler.compile_v2(plan.contract.clone(), &roots)
    } else {
        compiler.compile(plan.contract.clone(), &roots)
    }
    .ok()
}

/// One value of an input's constructor.
struct Argument {
    body: bool,
    expression: String,
}

/// The values an input's constructor takes, which are the ones the source
/// requires. `None` when one of them has no example.
fn arguments(
    plan: &SdkPlan,
    validator: &OwnedSchema,
    op: &PlannedOperation,
    entries: &[ExampleEntry],
) -> Option<Vec<Argument>> {
    let mut arguments = Vec::new();
    for argument in &op.constructor.parameters {
        let body = argument.member_name == "body";
        let expression = if body {
            let body = op.body.as_ref()?;
            let value = body
                .media
                .iter()
                .filter(|media| !media.requires_content_type)
                .find_map(|media| {
                    let value = protocol_value(
                        plan,
                        validator,
                        &media.value,
                        entries,
                        media.wire.media_type().declared(),
                        media.wire.representation(),
                    )?;
                    Some(if body.choice_type.is_some() {
                        format!("{}({value})", media.wrapper_type)
                    } else {
                        value
                    })
                })?;
            if argument.value.cpp_type == "std::string" {
                format!("std::string({value})")
            } else {
                value
            }
        } else {
            let schema = argument.value.schema()?;
            let entry = entries.iter().find(|entry| {
                &entry.schema == schema && matches!(entry.role, ExampleRole::Parameter { .. })
            })?;
            native_value(plan, validator, schema, &entry.value, 0)?
        };
        arguments.push(Argument { body, expression });
    }
    Some(arguments)
}

/// The operation of the first request and a complete program that calls it with
/// the bundled libcurl transport.
pub(super) fn first_request(plan: &SdkPlan) -> Option<crate::first_request::Example<'_>> {
    use crate::first_request::{CredentialKind, SERVER, credentials, needs_server, ranked};
    let validator = validator(plan)?;
    let (op, arguments) = ranked(&plan.protocol, &plan.operations, |op| {
        op.wire.source().use_site().source()
    })
    .into_iter()
    .filter(|op| {
        !op.wire.responses().iter().any(|response| {
            response
                .media()
                .iter()
                .any(|media| matches!(media.representation(), w::Representation::Stream { .. }))
        })
    })
    .find_map(|op| {
        let entries = plan
            .examples
            .operations()
            .iter()
            .find(|examples| &examples.source == op.wire.source().terminal().source())
            .map_or(&[][..], |examples| &examples.entries);
        Some((op, arguments(plan, &validator, op, entries)?))
    })?;
    // Every variable that the program reads, with the name it has in the program.
    let mut variables = Vec::<(String, String)>::new();
    let mut setup = String::new();
    let mut options = String::new();
    let mut read = |variable: &str| {
        let local = variable.to_ascii_lowercase();
        variables.push((variable.to_owned(), local.clone()));
        local
    };
    if plan.credential_env().is_none() {
        let requirements = op
            .wire
            .security()
            .alternatives()
            .first()
            .map_or(&[][..], |alternative| alternative.requirements());
        let credentials = credentials(&op.wire, None);
        if !credentials.is_empty() {
            setup.push_str("    Credentials credentials;\n");
        }
        for (credential, requirement) in credentials.iter().zip(requirements) {
            let field = &plan.credential_for(requirement).field_name;
            let value = match credential.kind {
                CredentialKind::Token => read(&credential.variable),
                CredentialKind::Basic => {
                    let user = read(&credential.user_variable());
                    format!("BasicCredentials({user}, {})", read(&credential.variable))
                }
                CredentialKind::Authorization => {
                    let token = read(&credential.variable);
                    format!(
                        "[{token} = std::string({token})](const CredentialRequest&) {{\n        return Result<Authorization, TransportError>::success(Authorization(\"Bearer\", {token}));\n    }}"
                    )
                }
            };
            writeln!(setup, "    credentials.{field} = {value};").unwrap();
        }
        options = if credentials.is_empty() {
            "{}".into()
        } else {
            "std::move(credentials)".into()
        };
    }
    let needed = w::client_parameters::needed(&plan.protocol, &op.wire);
    let server = needs_server(&op.wire).then(|| read(SERVER));
    if server.is_some() || !needed.is_empty() {
        setup.push_str("    ClientOptions options;\n");
        if let Some(server) = server {
            writeln!(setup, "    options.server_url = {server};").unwrap();
        }
        setup.push_str(&super::client_parameters::assignments("    ", &needed));
        if !options.is_empty() {
            options.push_str(", ");
        }
        options.push_str("std::move(options)");
    } else if options == "{}" {
        options.clear();
    }
    let constructor = if plan.credential_env().is_some() {
        "from_env"
    } else {
        "with_curl"
    };
    let mut reads = String::new();
    if !variables.is_empty() {
        for (variable, local) in &variables {
            writeln!(
                reads,
                "    const char* {local} = std::getenv(\"{variable}\");"
            )
            .unwrap();
        }
        let missing = variables
            .iter()
            .map(|(_, local)| format!("!{local}"))
            .collect::<Vec<_>>()
            .join(" || ");
        let names = variables
            .iter()
            .map(|(variable, _)| variable.as_str())
            .collect::<Vec<_>>()
            .join(" and ");
        write!(
            reads,
            "    if ({missing}) {{\n        std::cerr << \"Set {names}.\\n\";\n        return 2;\n    }}\n"
        )
        .unwrap();
    }
    let input = if arguments.is_empty() {
        String::new()
    } else {
        format!(
            "{}({})",
            op.input_type,
            arguments
                .iter()
                .map(|argument| argument.expression.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    let print = crate::first_request::answer(&op.wire)
        .and_then(|schema| plan.models.symbol(schema))
        .map_or_else(
            || {
                "    std::visit([](const auto& answer) { std::cout << answer.response.status << '\\n'; }, result.value());\n".to_owned()
            },
            |model| {
                format!(
                    "    const auto& answer = std::get<0>(result.value());\n    std::cout << {}::encode(answer.data).value() << '\\n';\n",
                    model.codec_name
                )
            },
        );
    let standard = if variables.is_empty() {
        ""
    } else {
        "#include <cstdlib>\n"
    };
    let call = format!("auto result = client.value().{}({input});", op.method_name);
    let program = |body: &str| {
        format!(
            "{standard}#include <iostream>\n#include <{}/sdk.hpp>\n\nint main() {{\n    using namespace {};\n{reads}{setup}    auto client = Client::{constructor}({options});\n    if (!client) {{\n        std::cerr << client.error().message << '\\n';\n        return 1;\n    }}\n{body}{print}}}\n",
            plan.config.name, plan.config.namespace
        )
    };
    let failure = format!(
        "{call}\nif (!result) {{\n    // The status is there when the server answered.\n    if (const auto status = http_status(result.error()))\n        std::cerr << \"HTTP \" << *status << '\\n';\n    else\n        std::cerr << describe(result.error()) << '\\n';\n    return 1;\n}}\n"
    );
    let indented = failure
        .lines()
        .map(|line| format!("    {line}\n"))
        .collect::<String>();
    Some(crate::first_request::Example {
        operation: &op.wire,
        program: program(&format!(
            "    {call}\n    if (!result) {{\n        std::cerr << describe(result.error()) << '\\n';\n        return 1;\n    }}\n"
        )),
        failure,
        failure_program: program(&indented),
    })
}

// Use v2 roles to select real codec samples. In particular a RequestPart sample
// cannot accidentally become a whole-body JSON example or a response fixture.
fn protocol_value(
    plan: &SdkPlan,
    validator: &OwnedSchema,
    value: &ValueType,
    entries: &[ExampleEntry],
    media: &str,
    representation: &w::Representation,
) -> Option<String> {
    match &value.kind {
        ValueKind::Model(schema) => entries
            .iter()
            .filter(|e| {
                e.role == ExampleRole::RequestBody && &e.schema == schema && e.media_type == media
            })
            .find_map(|entry| native_value(plan, validator, schema, &entry.value, 0)),
        ValueKind::Json => Some("JsonValue(JsonValue::Object{})".into()),
        ValueKind::Scalar(kind) => Some(
            match kind {
                w::ScalarType::String => "std::string(\"example\")",
                w::ScalarType::Boolean => "true",
                w::ScalarType::Integer => "JsonInteger(0)",
                w::ScalarType::Number => "JsonNumber(0)",
            }
            .into(),
        ),
        ValueKind::Bytes => {
            let w::Representation::Binary { bytes, .. } = representation else {
                return None;
            };
            Some(byte_recipe(
                bytes.max_bytes().min(plan.config.max_request_bytes as u64),
            ))
        }
        ValueKind::Aggregate(name) => {
            let aggregate = plan.aggregates.iter().find(|a| &a.type_name == name)?;
            let mut selected = std::collections::BTreeMap::new();
            for part in aggregate.fields.iter().filter(|p| p.wire.required()) {
                selected.insert(
                    part.field_name.clone(),
                    part_recipe(plan, validator, part, entries)?,
                );
            }
            let minimum = aggregate.rules.min_properties().map_or(0, |v| *v.value()) as usize;
            for part in aggregate.fields.iter().filter(|p| !p.wire.required()) {
                if selected.len() >= minimum {
                    break;
                }
                if let Some(value) = part_recipe(plan, validator, part, entries) {
                    selected.insert(part.field_name.clone(), value);
                }
            }
            if selected.len() < minimum
                || aggregate
                    .rules
                    .max_properties()
                    .is_some_and(|v| selected.len() as u64 > *v.value())
                || aggregate.rules.required().iter().any(|key| {
                    !aggregate
                        .fields
                        .iter()
                        .any(|p| p.name.as_ref() == Some(key.value()))
                })
            {
                return None;
            }
            let args = aggregate
                .fields
                .iter()
                .filter(|p| p.wire.required())
                .map(|p| selected[&p.field_name].clone())
                .collect::<Vec<_>>();
            let assignments = aggregate
                .fields
                .iter()
                .filter(|p| !p.wire.required())
                .filter_map(|p| {
                    selected
                        .get(&p.field_name)
                        .map(|v| format!("value.{} = {v};", p.field_name))
                })
                .collect::<Vec<_>>();
            let construct = format!("{name}({})", args.join(", "));
            Some(if assignments.is_empty() {
                construct
            } else {
                format!(
                    "[] {{ auto value = {construct}; {} return value; }}()",
                    assignments.join(" ")
                )
            })
        }
        ValueKind::Stream {
            schema,
            framing,
            max_item_bytes,
        } => {
            let entry = entries.iter().find(|e| {
                e.role == ExampleRole::RequestItem && &e.schema == schema && e.media_type == media
            })?;
            if frame_bytes(&entry.value, *framing)?.len() > *max_item_bytes {
                return None;
            }
            Some(format!(
                "std::vector<{}>{{{}}}",
                plan.models.get(schema).cpp_type,
                native_value(plan, validator, schema, &entry.value, 0)?
            ))
        }
        ValueKind::Unit | ValueKind::Choice(_) => None,
    }
}

fn byte_recipe(limit: u64) -> String {
    match limit {
        0 => "Bytes{}",
        1 => "Bytes{0x00}",
        _ => "Bytes{0x00, 0xff}",
    }
    .into()
}

fn part_recipe(
    plan: &SdkPlan,
    validator: &OwnedSchema,
    part: &PlannedPart,
    entries: &[ExampleEntry],
) -> Option<String> {
    let data = match &part.value.kind {
        ValueKind::Bytes => {
            let w::PartRepresentation::Binary { bytes } = part.wire.representation() else {
                return None;
            };
            byte_recipe(bytes.max_bytes().min(plan.config.max_part_bytes as u64))
        }
        ValueKind::Model(schema) => {
            let entry = entries.iter().find(|e| &e.schema == schema && matches!(&e.role, ExampleRole::RequestPart { name, .. } if name == &part.name))?;
            if matches!(
                part.wire.representation(),
                w::PartRepresentation::Style { .. }
            ) && (entry.value.as_array().is_some_and(Vec::is_empty)
                || entry
                    .value
                    .as_object()
                    .is_some_and(serde_json::Map::is_empty))
            {
                return None;
            }
            native_value(plan, validator, schema, &entry.value, 0)?
        }
        _ => return None,
    };
    let mut item = data;
    if let Some(name) = &part.part_type {
        let mut args = vec![item];
        let header_values = part.headers.iter().filter(|h| h.wire.required()).map(|h| {
            let schema = h.value.schema()?;
            let entry = entries.iter().find(|e| &e.schema == schema && matches!(&e.role, ExampleRole::RequestPartHeader { part: p, wire_name } if p == &part.name && wire_name == h.wire.name()))?;
            native_value(plan, validator, schema, &entry.value, 0)
        }).collect::<Option<Vec<_>>>()?;
        if !header_values.is_empty() {
            args.push(format!(
                "{}({})",
                part.headers_type.as_ref()?,
                header_values.join(", ")
            ));
        }
        item = format!("{name}({})", args.join(", "));
        if part.wire.content_types().len() > 1 {
            let media = part
                .wire
                .content_types()
                .iter()
                .find(|m| matches!(m.range(), w::MediaRange::Concrete { .. }))?;
            item = format!(
                "[] {{ auto value = {item}; value.content_type = {}; return value; }}()",
                text(media.declared())
            );
        }
    }
    if part.wire.multiplicity() == w::PartMultiplicity::RepeatedArrayItems {
        let count = part.wire.min_items().map_or(1, |n| *n.value()).max(1);
        if count > 16 || part.wire.max_items().is_some_and(|n| count > *n.value()) {
            return None;
        }
        let ty = part.part_type.as_deref().unwrap_or(&part.value.cpp_type);
        item = format!(
            "std::vector<{ty}>{{{}}}",
            vec![item; count as usize].join(", ")
        );
    }
    Some(item)
}

fn response_fixture(operation: &PlannedOperation, entries: &[ExampleEntry]) -> Option<String> {
    for status in 200..300 {
        // Pick a concrete fixture status without attributing it to a range/default
        // source declaration. The same shared precedence resolves the sample.
        let response = operation
            .responses
            .iter()
            .filter(|r| match r.status {
                w::ResponseStatus::Exact(s) => s == status,
                w::ResponseStatus::Range(c) => u16::from(c) == status / 100,
                w::ResponseStatus::Default => true,
            })
            .max_by_key(|r| match r.status {
                w::ResponseStatus::Exact(_) => 3,
                w::ResponseStatus::Range(_) => 2,
                w::ResponseStatus::Default => 1,
            });
        let Some(response) = response else {
            continue;
        };
        let headers = response.headers.iter().filter(|h| h.wire.required()).map(|h| {
            let entry = entries.iter().find(|e| e.role.is_response() && matches!(&e.role, ExampleRole::ResponseHeader { status, wire_name } if status == &response.status_key && wire_name == h.wire.name()))?;
            Some(format!("{{{}, {}}}", string(h.wire.name()), string(h.wire.serialize(&entry.value).ok()?.value())))
        }).collect::<Option<Vec<_>>>();
        let Some(mut headers) = headers else {
            continue;
        };
        let forbidden = operation.wire.method() == w::Method::Head || matches!(status, 204 | 205);
        if forbidden || response.wire.media().is_empty() {
            return Some(format!(
                "HttpResponse{{{status}, {{{}}}, {{}}}}",
                headers.join(", ")
            ));
        }
        for case in &response.cases {
            let Some(media) = &case.media else {
                continue;
            };
            if !matches!(media.media_type().range(), w::MediaRange::Concrete { .. }) {
                continue;
            }
            let sample = entries.iter().find(|e| {
                e.role.is_response()
                    && e.media_type == media.media_type().declared()
                    && match &e.role {
                        ExampleRole::Response { status: s } => s.to_string() == response.status_key,
                        ExampleRole::ResponsePattern { status: s }
                        | ExampleRole::ResponseItem { status: s } => s == &response.status_key,
                        _ => false,
                    }
            });
            let bytes = match media.representation() {
                w::Representation::Json { codec } => {
                    if codec.is_none() {
                        Some("{}".into())
                    } else {
                        sample.map(|e| e.value.to_string())
                    }
                }
                w::Representation::Text { codec, .. } => {
                    if codec.is_none() {
                        Some("example".into())
                    } else {
                        sample.map(|e| {
                            e.value
                                .as_str()
                                .map_or_else(|| e.value.to_string(), str::to_owned)
                        })
                    }
                }
                w::Representation::Stream { stream } => {
                    sample.and_then(|e| frame_bytes(&e.value, stream.framing()))
                }
                w::Representation::Binary { .. } => Some(String::new()),
                _ => None,
            };
            if let Some(bytes) = bytes {
                headers.push(format!(
                    "{{\"Content-Type\", {}}}",
                    string(media.media_type().declared())
                ));
                return Some(format!(
                    "HttpResponse{{{status}, {{{}}}, {}}}",
                    headers.join(", "),
                    string(&bytes)
                ));
            }
        }
    }
    None
}

fn frame_bytes(value: &serde_json::Value, framing: w::StreamFraming) -> Option<String> {
    if framing == w::StreamFraming::JsonLines {
        return Some(format!("{value}\n"));
    }
    let object = value.as_object()?;
    if object
        .keys()
        .any(|k| !["data", "event", "id", "retry"].contains(&k.as_str()))
    {
        return None;
    }
    let mut output = String::new();
    for key in ["event", "id", "retry"] {
        if let Some(value) = object.get(key) {
            let value = if key == "retry" {
                value.as_u64()?.to_string()
            } else {
                value.as_str()?.to_owned()
            };
            if value.contains(['\r', '\n']) || (key == "id" && value.contains('\0')) {
                return None;
            }
            writeln!(output, "{key}: {value}").unwrap();
        }
    }
    let data = object.get("data")?.as_str()?;
    if data.contains('\r') {
        return None;
    }
    for line in data.split('\n') {
        writeln!(output, "data: {line}").unwrap();
    }
    output.push('\n');
    Some(output)
}

fn text(value: &str) -> String {
    if value.contains('\0') || value.len() > 16384 {
        return string(value);
    }
    let mut out = String::from("\"");
    for byte in value.bytes() {
        match byte {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            32..=126 => out.push(byte as char),
            _ => write!(out, "\\{byte:03o}").unwrap(),
        }
    }
    out.push('"');
    out
}
fn number(value: &serde_json::Value, integer: bool) -> Option<String> {
    let number = value.as_number()?;
    let ty = if integer { "JsonInteger" } else { "JsonNumber" };
    if let Some(value) = number.as_i64().filter(|v| i32::try_from(*v).is_ok()) {
        return Some(format!("{ty}({value})"));
    }
    Some(format!(
        "{ty}::parse({}).value()",
        text(&number.to_string())
    ))
}
fn json(value: &serde_json::Value, depth: usize) -> Option<String> {
    if depth > 32 {
        return None;
    }
    Some(match value {
        serde_json::Value::Null => "JsonValue(Null{})".into(),
        serde_json::Value::Bool(value) => format!("JsonValue({value})"),
        serde_json::Value::Number(_) => format!("JsonValue({})", number(value, false)?),
        serde_json::Value::String(value) => format!("JsonValue({})", text(value)),
        serde_json::Value::Array(values) => format!(
            "JsonValue(JsonValue::Array{{{}}})",
            values
                .iter()
                .map(|v| json(v, depth + 1))
                .collect::<Option<Vec<_>>>()?
                .join(", ")
        ),
        serde_json::Value::Object(values) => format!(
            "JsonValue(JsonValue::Object{{{}}})",
            values
                .iter()
                .map(|(k, v)| Some(format!("{{{}, {}}}", text(k), json(v, depth + 1)?)))
                .collect::<Option<Vec<_>>>()?
                .join(", ")
        ),
    })
}
fn native_value(
    plan: &SdkPlan,
    validator: &OwnedSchema,
    schema: &suspect_ir::contract::SchemaId,
    value: &serde_json::Value,
    depth: usize,
) -> Option<String> {
    if depth > 32 {
        return None;
    }
    let symbol = plan.models.get(schema);
    if symbol.nullable && value.is_null() {
        return Some("Null{}".into());
    }
    Some(match &symbol.shape {
        Shape::Json | Shape::ValidatedJson => json(value, depth + 1)?,
        Shape::Never => return None,
        Shape::Null => "Null{}".into(),
        Shape::Boolean => value.as_bool()?.to_string(),
        Shape::String => text(value.as_str()?),
        Shape::Number => number(value, false)?,
        Shape::Integer => number(value, true)?,
        Shape::Enum(values) => format!(
            "{}::{}",
            symbol.definition,
            values
                .iter()
                .find(|(wire, _)| Some(wire.as_str()) == value.as_str())?
                .1
        ),
        Shape::Ref { target, boxed } => {
            let expression = native_value(plan, validator, target, value, depth + 1)?;
            if *boxed {
                let ty = &plan.models.get(target).cpp_type;
                format!("Box<{ty}>({ty}({expression}))")
            } else {
                expression
            }
        }
        Shape::Array(item) => {
            let values = value
                .as_array()?
                .iter()
                .map(|v| {
                    if let Some(item) = item {
                        native_value(plan, validator, item, v, depth + 1)
                    } else {
                        json(v, depth + 1)
                    }
                })
                .collect::<Option<Vec<_>>>()?;
            let ty = item
                .as_ref()
                .map(|i| plan.models.get(i).cpp_type.as_str())
                .unwrap_or("JsonValue");
            format!("std::vector<{ty}>{{{}}}", values.join(", "))
        }
        Shape::Union { branches, .. } => {
            let (index, branch) = branches
                .iter()
                .enumerate()
                .find(|(_, b)| matches!(validator.validate(b, value), OwnedOutcome::Valid))?;
            format!(
                "{}::alternative_{index}({})",
                symbol.definition,
                native_value(plan, validator, branch, value, depth + 1)?
            )
        }
        Shape::Object { fields, extras } => {
            let object = value.as_object()?;
            let args = symbol
                .constructor
                .as_ref()?
                .parameters
                .iter()
                .map(|arg| {
                    let field = fields.iter().find(|f| f.name == arg.member_name)?;
                    native_value(
                        plan,
                        validator,
                        &field.schema,
                        object.get(&field.wire)?,
                        depth + 1,
                    )
                })
                .collect::<Option<Vec<_>>>()?;
            let mut assignments = Vec::new();
            for field in fields.iter().filter(|f| !f.required) {
                if let Some(value) = object.get(&field.wire) {
                    assignments.push(format!(
                        "value.{} = {};",
                        field.name,
                        native_value(plan, validator, &field.schema, value, depth + 1)?
                    ));
                }
            }
            for (key, value) in object
                .iter()
                .filter(|(key, _)| !fields.iter().any(|f| &f.wire == *key))
            {
                let expression = match extras {
                    Extras::Closed => return None,
                    Extras::Any | Extras::Patterned => json(value, depth + 1)?,
                    Extras::Typed(schema) => {
                        native_value(plan, validator, schema, value, depth + 1)?
                    }
                };
                assignments.push(format!("value.extra.emplace({}, {expression});", text(key)));
            }
            let construct = format!("{}({})", symbol.definition, args.join(", "));
            if assignments.is_empty() {
                construct
            } else {
                format!(
                    "[] {{ auto value = {construct}; {} return value; }}()",
                    assignments.join(" ")
                )
            }
        }
    })
}
