//! The `ClientParameters` class: header parameters that a client sends itself.
use super::{
    Plan,
    emit::{header, kdoc, quote},
};
use crate::http_protocol::{ClientParameterPlan, client_parameters};

const HTTP: &[(&str, &str)] = &[(
    "    public val maxRetries: Int? = null,\n",
    "    /** Sent with every operation that declares them. */\n    public val parameters: ClientParameters = ClientParameters(),\n",
)];
const PROTOCOL: &[(&str, &str)] = &[(
    "else->error(\"unsupported planned location\")}\n        }\n",
    r#"        for(used in op.list("client_parameters")) {
            val member=(used as JsonObject).text("member");val value=options.parameters.value(member)
            if(value==null){if(used.flag("required"))throw SdkException(FailureKind.REQUEST_VALIDATION,"$member is required: set it in ClientOptions.parameters");continue}
            if(value.any{it!='\t'&&it.isISOControl()})throw SdkException(FailureKind.REQUEST_REPRESENTATION,"control character in the client parameter $member")
            protocolHeader(headers,used.text("name"),value)
        }
"#,
)];

/// One of the static runtime files, with what it needs to send the parameters.
pub(super) fn runtime(plan: &Plan, name: &str, runtime: &str) -> String {
    let hooks = match name {
        "Http.kt" => HTTP,
        "Protocol.kt" => PROTOCOL,
        _ => &[],
    };
    client_parameters::hooked(plan.protocol(), runtime, hooks)
}

pub(super) fn source(plan: &Plan) -> Option<String> {
    let parameters = plan.protocol().client_parameters();
    if parameters.is_empty() {
        return None;
    }
    let mut code = header(plan);
    code.push_str("/** Values that belong to the client and not to one call. The client sends each one with every operation that declares it. */\npublic data class ClientParameters(\n");
    for parameter in parameters {
        let deprecated = if parameter.deprecated() {
            "    @Deprecated(\"The API description says so.\")\n"
        } else {
            ""
        };
        code.push_str(&format!(
            "    /** {} */\n{deprecated}    public val {}: String? = null,\n",
            kdoc(&parameter.summary()),
            parameter.member()
        ));
    }
    code.push_str(") {\n    internal fun value(member: String): String? = when (member) {\n");
    for parameter in parameters {
        let member = parameter.member();
        let suppress = if parameter.deprecated() {
            "@Suppress(\"DEPRECATION\") "
        } else {
            ""
        };
        code.push_str(&format!(
            "        {} -> {suppress}{member}\n",
            quote(member)
        ));
    }
    code.push_str("        else -> null\n    }\n}\n");
    Some(code)
}

/// `ClientParameters(clientIdentifier = "abc123")`
pub(super) fn literal(parameters: &[&ClientParameterPlan]) -> String {
    let arguments: Vec<_> = parameters
        .iter()
        .map(|parameter| format!("{} = {}", parameter.member(), quote(parameter.sample())))
        .collect();
    format!("ClientParameters({})", arguments.join(", "))
}
