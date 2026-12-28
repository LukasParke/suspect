//! The `ClientParameters` struct: header parameters that a client sends itself.
use super::{SdkPlan, single_line, string};
use crate::http_protocol::{ClientParameterPlan, client_parameters};

/// One of the runtime files, with what it needs to send the parameters.
pub(super) fn runtime(plan: &SdkPlan, path: &str, runtime: &str) -> String {
    let hooked = |hooks: &[(&str, &str)]| client_parameters::hooked(plan.protocol(), runtime, hooks);
    match path.rsplit('/').next() {
        Some("http.hpp") => hooked(&[
            (
                "using CredentialProvider = std::function<Result<Authorization, TransportError>(const CredentialRequest&)>;\n",
                &type_source(plan),
            ),
            (
                "absent keeps the SDK's default. See the guide. */\n    Presence<unsigned> max_retries;\n",
                "    /** Sent with every operation that declares them. */\n    ClientParameters parameters;\n",
            ),
        ]),
        Some("protocol.hpp") => hooked(&[(
            "    Presence<std::size_t> security_alternative;\n    Presence<unsigned> max_retries;\n",
            "    ClientParameters parameters;\n",
        )]),
        Some("http.cpp") => hooked(&[(
            "result.user_agent=client.user_agent;result.application_id=client.application_id;\n",
            "    result.parameters=client.parameters;\n",
        )]),
        Some("wire.cpp") => hooked(&[
            ("::detail {\n", &uses_source(plan)),
            (
                "            case Location::Path:break;\n        }\n    }\n",
                r#"    for(const auto& used:client_parameters(operation.id)){
        const auto& value=settings.parameters.*used.value;
        if(!value){if(used.required)http_fail(SdkError::Kind::RequestValidation,operation.source,used.member+" is required: set it in ClientOptions::parameters");continue;}
        if(!header_value(*value))http_fail(SdkError::Kind::RequestRepresentation,operation.source,"control character in the client parameter "+used.member);
        header(used.name,*value,operation.source);
    }
"#,
            ),
        ]),
        _ => runtime.to_owned(),
    }
}

fn type_source(plan: &SdkPlan) -> String {
    let mut code = String::from(
        "\n/** Values that belong to the client and not to one call. The client sends each\n * one with every operation that declares it. */\nstruct ClientParameters {\n",
    );
    for parameter in plan.protocol().client_parameters() {
        code.push_str(&format!(
            "    /// {}\n    Presence<std::string> {};\n",
            single_line(&parameter.summary()),
            parameter.member()
        ));
    }
    code.push_str("};\n");
    code
}

fn uses_source(plan: &SdkPlan) -> String {
    let mut code = String::from(
        "struct ClientParameterUse {\n    Presence<std::string> ClientParameters::*value;\n    std::string member, name;\n    bool required;\n};\nstatic const std::vector<ClientParameterUse>& client_parameters(std::string_view operation){\n    static const std::vector<ClientParameterUse> none;\n",
    );
    let groups = client_parameters::groups(plan.protocol());
    for (index, (uses, _)) in groups.iter().enumerate() {
        let list: Vec<_> = uses
            .iter()
            .map(|used| {
                format!(
                    "        {{&ClientParameters::{}, {}, {}, {}}},\n",
                    used.member(),
                    string(used.member()),
                    string(used.name()),
                    used.required()
                )
            })
            .collect();
        code.push_str(&format!(
            "    static const std::vector<ClientParameterUse> group{index}{{\n{}    }};\n",
            list.concat()
        ));
    }
    code.push_str("    static const std::map<std::string,const std::vector<ClientParameterUse>*,std::less<>> declared{\n");
    for (index, (_, operations)) in groups.iter().enumerate() {
        for operation in operations {
            // An operation without an identifier is not part of an SDK.
            let Some(id) = operation.operation_id() else {
                continue;
            };
            code.push_str(&format!(
                "        {{{}, &group{index}}},\n",
                string(id.value())
            ));
        }
    }
    code.push_str("    };\n    const auto found=declared.find(operation);\n    return found==declared.end()?none:*found->second;\n}\n");
    code
}

/// `options.parameters.client_identifier = "abc123";`, one statement each.
pub(super) fn assignments(indent: &str, parameters: &[&ClientParameterPlan]) -> String {
    parameters
        .iter()
        .map(|parameter| {
            format!(
                "{indent}options.parameters.{} = {};\n",
                parameter.member(),
                plain(parameter.sample())
            )
        })
        .collect()
}

/// An example reads best as a plain literal, which only simple text can be.
fn plain(value: &str) -> String {
    if value
        .bytes()
        .all(|b| b.is_ascii_graphic() && !b"\"\\?".contains(&b) || b == b' ')
    {
        format!("\"{value}\"")
    } else {
        string(value)
    }
}
