//! Header parameters that a client sets once instead of taking with every call.
//!
//! `sdk_defaults.client_parameters` names them. They leave the operations'
//! inputs before anything else is planned, so no backend emits a member, a
//! codec or an example for them; an operation keeps only which of them it
//! declares and whether it needs them.
use super::model::{
    ClientParameterPlan, ClientParameterUse, OperationPlan, ParameterLocation, ParameterPlan,
    ProtocolPlan,
};
use super::planner::Planner;
use serde_json::Value;
use suspect_ir::contract::SourceId;

/// Schema keywords that describe a string without restricting it.
const ANNOTATIONS: &[&str] = &[
    "type",
    "title",
    "description",
    "default",
    "example",
    "examples",
    "deprecated",
    "format",
    "$comment",
];

fn plain_string(schema: &Value) -> bool {
    schema.get("type").and_then(Value::as_str) == Some("string")
        && schema.as_object().is_some_and(|fields| {
            fields
                .keys()
                .all(|key| ANNOTATIONS.contains(&key.as_str()) || key.starts_with("x-"))
        })
}

fn matches(parameter: &ParameterPlan, header: &str) -> bool {
    parameter.location == ParameterLocation::Header && parameter.name.eq_ignore_ascii_case(header)
}

/// Take the configured parameters out of `operations`.
pub(super) fn take(
    p: &mut Planner<'_>,
    operations: &mut [OperationPlan],
) -> Vec<ClientParameterPlan> {
    let configured = p.capabilities.client_parameters.clone();
    let mut taken = Vec::new();
    for (option, name) in &configured {
        let header = &name.header;
        let mut plan: Option<ClientParameterPlan> = None;
        for operation in operations.iter_mut() {
            let Some(at) = operation
                .parameters
                .iter()
                .position(|parameter| matches(parameter, header))
            else {
                continue;
            };
            let parameter = operation.parameters.remove(at);
            let schema = parameter.codec.schema.source.terminal().source().clone();
            if parameter.content_media.is_some()
                || !p
                    .contract
                    .schema(&schema)
                    .is_some_and(|schema| plain_string(schema.raw()))
            {
                p.unsupported(
                    parameter.source.terminal().source(),
                    "sdk-client-parameters-type",
                    format!("sdk_defaults.client_parameters.{option} names {header}, which is not a plain string: only a header whose schema is `type: string` without further rules can be set on the client"),
                );
                continue;
            }
            operation.client_parameters.push(ClientParameterUse {
                member: name.member.clone(),
                name: parameter.name.clone(),
                required: parameter.required,
            });
            let example = parameter
                .examples
                .inline()
                .and_then(|value| value.value().as_str().map(str::to_owned));
            let plan = plan.get_or_insert_with(|| ClientParameterPlan {
                member: name.member.clone(),
                name: parameter.name.clone(),
                description: parameter
                    .description
                    .as_ref()
                    .map(|text| text.value().clone()),
                example,
                deprecated: parameter.deprecated,
                operations: 0,
                required: 0,
            });
            plan.operations += 1;
            plan.required += usize::from(parameter.required);
        }
        match plan {
            Some(plan) => taken.push(plan),
            None if !operations.is_empty() => {
                let root = SourceId::new(p.contract.entry().clone(), Default::default());
                p.error(
                    &root,
                    "sdk-client-parameters-unknown",
                    format!("sdk_defaults.client_parameters.{option} names {header:?}, which no selected operation declares as a header parameter"),
                );
            }
            None => {}
        }
    }
    taken
}

/// The parameters that the first example sets: what `operation` needs, and what
/// every operation that declares it needs, so that the next call works as well.
pub(crate) fn needed<'a>(
    protocol: &'a ProtocolPlan,
    operation: &OperationPlan,
) -> Vec<&'a ClientParameterPlan> {
    protocol
        .client_parameters
        .iter()
        .filter(|parameter| {
            parameter.required()
                || operation
                    .client_parameters
                    .iter()
                    .any(|used| used.required && used.name == parameter.name)
        })
        .collect()
}

/// The parameters an example of the option sets: what is needed, or the first.
pub(crate) fn shown(protocol: &ProtocolPlan) -> Vec<&ClientParameterPlan> {
    let mut shown: Vec<_> = protocol
        .client_parameters
        .iter()
        .filter(|parameter| parameter.required())
        .collect();
    if shown.is_empty() {
        shown.extend(protocol.client_parameters.first());
    }
    shown
}

/// Most operations declare the same parameters, so a backend that writes them as
/// code writes every distinct list once: the lists, each with its operations.
pub(crate) fn groups(protocol: &ProtocolPlan) -> Vec<(&[ClientParameterUse], Vec<&OperationPlan>)> {
    let mut groups: Vec<(&[ClientParameterUse], Vec<&OperationPlan>)> = Vec::new();
    for operation in &protocol.operations {
        let uses = operation.client_parameters.as_slice();
        if uses.is_empty() {
            continue;
        }
        match groups.iter_mut().find(|(list, _)| *list == uses) {
            Some((_, operations)) => operations.push(operation),
            None => groups.push((uses, vec![operation])),
        }
    }
    groups
}

/// A hand-written runtime with generated text after each of its anchors. Only a
/// client with parameters gets the text, so every other output stays the same.
pub(crate) fn hooked(protocol: &ProtocolPlan, runtime: &str, hooks: &[(&str, &str)]) -> String {
    let mut code = runtime.to_owned();
    if protocol.client_parameters.is_empty() {
        return code;
    }
    for (anchor, text) in hooks {
        let found: Vec<_> = code.match_indices(anchor).map(|(at, _)| at).collect();
        let [at] = found[..] else {
            panic!("{} places in the runtime match {anchor:?}", found.len());
        };
        code.insert_str(at + anchor.len(), text);
    }
    code
}

/// The README's section about the option; empty for a client without one.
/// `code` sets the parameters of [`shown`] in the package's language.
pub(crate) fn guide(protocol: &ProtocolPlan, fence: &str, code: &str) -> String {
    if protocol.client_parameters.is_empty() {
        return String::new();
    }
    let mut text = format!(
        "## Client parameters\n\nSet these once. The client sends each one with the operations that declare it, so no operation takes them as input:\n\n```{fence}\n{}\n```\n\n| Name | What it is |\n| --- | --- |\n",
        code.trim_end()
    );
    for parameter in &protocol.client_parameters {
        let summary = parameter.summary().replace('|', "\\|").replace('<', "&lt;");
        text.push_str(&format!("| `{}` | {summary} |\n", parameter.member));
    }
    text.push_str("\nA call that needs a parameter you didn't set fails before it is sent. For other values, create another client.\n\n");
    text
}

/// `client_identifier` as `clientIdentifier`. Options are lower-case ASCII words
/// and never a reserved word of any language, so this needs no escaping.
pub(crate) fn camel(option: &str) -> String {
    let mut words = option.split('_');
    let first = words.next().unwrap_or_default().to_owned();
    words.fold(first, |name, word| name + &capitalized(word))
}

/// `client_identifier` as `ClientIdentifier`.
pub(crate) fn pascal(option: &str) -> String {
    option.split('_').map(capitalized).collect()
}

fn capitalized(word: &str) -> String {
    let (first, rest) = word.split_at(1.min(word.len()));
    first.to_ascii_uppercase() + rest
}
