//! The `ClientParameters` struct: header parameters that a client sends itself.
use super::{
    SdkPlan,
    emit::{doc, q},
};
use crate::http_protocol::{ClientParameterPlan, OperationPlan, client_parameters};

const TRANSPORT: &[(&str, &str)] = &[
    (
        "nil keeps the SDK's default. The documentation lists the rules.\n    public var maxRetries: Int?\n",
        "    /// Sent with every operation that declares them.\n    public var parameters: ClientParameters\n",
    ),
    (
        "userAgent: String? = nil, applicationId: String? = nil, maxRetries: Int? = nil",
        ",\n                parameters: ClientParameters = .init()",
    ),
    (
        "        self.userAgent = userAgent; self.applicationId = applicationId\n",
        "        self.parameters = parameters\n",
    ),
];
const PROTOCOL: &[(&str, &str)] = &[
    (
        "request: RequestOptions, maxRequest: Int, maxResponse: Int",
        ",\n                                    clientParameters: [ClientParameterUse] = []",
    ),
    (
        "        var headers = headers\n",
        r#"        for used in clientParameters {
            guard let value = options.parameters.value(used.member) else {
                if used.required { throw JsonError(.representation, "\(used.member) is required: set it in ClientOptions.parameters") }
                continue
            }
            guard !value.unicodeScalars.contains(where: { $0 != "\t" && $0.properties.generalCategory == .control }) else {
                throw JsonError(.representation, "control character in the client parameter \(used.member)")
            }
            try attach(HTTPHeader(used.name, value), to: &headers)
        }
"#,
    ),
];

/// One of the static runtime files, with what it needs to send the parameters.
pub(super) fn runtime(plan: &SdkPlan, name: &str, runtime: &str) -> String {
    let hooks = match name {
        "HTTPTransport.swift" => TRANSPORT,
        "HTTPProtocol.swift" => PROTOCOL,
        _ => &[],
    };
    client_parameters::hooked(&plan.protocol, runtime, hooks)
}

/// The last argument of an operation's `makeProtocolRequest`.
pub(super) fn argument(plan: &SdkPlan, operation: &OperationPlan) -> String {
    client_parameters::groups(&plan.protocol)
        .iter()
        .position(|(uses, _)| *uses == operation.client_parameters())
        .map_or_else(String::new, |group| {
            format!(", clientParameters: ClientParameterUse.group{group}")
        })
}

pub(super) fn source(plan: &SdkPlan) -> Option<String> {
    let parameters = plan.protocol.client_parameters();
    if parameters.is_empty() {
        return None;
    }
    let mut code = String::from(
        "/// Values that belong to the client and not to one call. The client sends each\n/// one with every operation that declares it.\npublic struct ClientParameters: Sendable, Equatable {\n",
    );
    for parameter in parameters {
        doc(&mut code, &parameter.summary(), "    ");
        if parameter.deprecated() {
            doc(
                &mut code,
                "Deprecated: the API description says so.",
                "    ",
            );
        }
        code.push_str(&format!("    public var {}: String?\n", parameter.member()));
    }
    let arguments: Vec<_> = parameters
        .iter()
        .map(|parameter| format!("{}: String? = nil", parameter.member()))
        .collect();
    code.push_str(&format!("    public init({}) {{\n", arguments.join(", ")));
    for parameter in parameters {
        code.push_str(&format!("        self.{0} = {0}\n", parameter.member()));
    }
    code.push_str(
        "    }\n    func value(_ member: String) -> String? {\n        switch member {\n",
    );
    for parameter in parameters {
        code.push_str(&format!(
            "        case {}: {}\n",
            q(parameter.member()),
            parameter.member()
        ));
    }
    code.push_str("        default: nil\n        }\n    }\n}\n\nstruct ClientParameterUse: Sendable {\n    let member: String, name: String, required: Bool\n");
    for (group, (uses, _)) in client_parameters::groups(&plan.protocol).iter().enumerate() {
        code.push_str(&format!("    static let group{group} = [\n"));
        for used in *uses {
            code.push_str(&format!(
                "        ClientParameterUse(member: {}, name: {}, required: {}),\n",
                q(used.member()),
                q(used.name()),
                used.required()
            ));
        }
        code.push_str("    ]\n");
    }
    code.push_str("}\n");
    Some(code)
}

/// `ClientParameters(clientIdentifier: "abc123")`
pub(super) fn literal(parameters: &[&ClientParameterPlan]) -> String {
    let arguments: Vec<_> = parameters
        .iter()
        .map(|parameter| format!("{}: {}", parameter.member(), q(parameter.sample())))
        .collect();
    format!("ClientParameters({})", arguments.join(", "))
}
