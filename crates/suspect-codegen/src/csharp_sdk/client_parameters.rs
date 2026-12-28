//! The `ClientParameters` record: header parameters that a client sends itself.
use super::{
    SdkPlan,
    emit::{header, quote, xml},
};
use crate::http_protocol::{ClientParameterPlan, client_parameters};

const HOOKS: &[(&str, &str)] = &[
    (
        "    /// <summary>How often a failed call is sent again when that is safe, 0 through 10. Null keeps the SDK's default; see the README.</summary>\n    public int? MaxRetries { get; init; }\n",
        "    /// <summary>Sent with every operation that declares them.</summary>\n    public ClientParameters Parameters { get; init; } = new();\n",
    ),
    (
        "            var server=ProtocolRuntime.SelectServer(operation,_options,options);\n",
        r#"            if(operation.TryGetProperty("client_parameters",out var clientParameters))foreach(var used in clientParameters.EnumerateArray())
            {
                var member=used.GetProperty("member").GetString()!;var value=_options.Parameters.Value(member);
                if(value is null){if(used.GetProperty("required").GetBoolean())throw new SdkException(SdkErrorKind.RequestValidation,source,detail:member+" is required: set it in ClientOptions.Parameters");continue;}
                if(value.Any(c=>char.IsControl(c)&&c!='\t'))throw new SdkException(SdkErrorKind.RequestRepresentation,source,detail:"control character in the client parameter "+member);
                prepared.AddHeader(used.GetProperty("name").GetString()!,value);
            }
"#,
    ),
];

pub(super) fn runtime(plan: &SdkPlan, runtime: &str) -> String {
    client_parameters::hooked(&plan.protocol, runtime, HOOKS)
}

pub(super) fn source(plan: &SdkPlan) -> Option<String> {
    let parameters = plan.protocol.client_parameters();
    if parameters.is_empty() {
        return None;
    }
    let mut code = header(plan);
    code.push_str("/// <summary>Values that belong to the client and not to one call. The client sends each one with every operation that declares it.</summary>\npublic sealed record ClientParameters\n{\n");
    for parameter in parameters {
        let deprecated = if parameter.deprecated() {
            "    [Obsolete(\"The API description says so.\")]\n"
        } else {
            ""
        };
        code.push_str(&format!(
            "    /// <summary>{}</summary>\n{deprecated}    public string? {} {{ get; init; }}\n",
            xml(&parameter.summary()),
            parameter.member()
        ));
    }
    code.push_str("#pragma warning disable CS0612, CS0618\n    internal string? Value(string member) => member switch\n    {\n");
    for parameter in parameters {
        let member = parameter.member();
        code.push_str(&format!("        {} => {member},\n", quote(member)));
    }
    code.push_str("        _ => null,\n    };\n#pragma warning restore CS0612, CS0618\n}\n");
    Some(code)
}

/// `new ClientParameters { ClientIdentifier = "abc123" }`
pub(super) fn literal(parameters: &[&ClientParameterPlan]) -> String {
    let fields: Vec<_> = parameters
        .iter()
        .map(|parameter| format!("{} = {}", parameter.member(), quote(parameter.sample())))
        .collect();
    format!("new ClientParameters {{ {} }}", fields.join(", "))
}
