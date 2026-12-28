//! The `ClientParameters` class: header parameters that a client sends itself.
use super::{Plan, emit::quote as q, http_emit::doc};
use crate::http_protocol::{ClientParameterPlan, OperationPlan, client_parameters};

const TRANSPORT: &[(&str, &str)] = &[
    (
        "abstract class _ClientBase {\n",
        "  ClientParameters get _parameters;\n",
    ),
    (
        "    if(values.body!=null){builder.body(values.body!);}\n",
        r"    for(final (member,name,required) in op.clientParameters){
      final value=_parameters._value(member);
      if(value==null){if(required){throw ConfigurationException('$member is required: set it with Client(parameters: ClientParameters(...))');}continue;}
      if(value.codeUnits.any((c)=>c<32&&c!=9||c==127)){throw ConfigurationException('control character in the client parameter $member');}
      builder.header(name,value);
    }
",
    ),
];
const WIRE: &[(&str, &str)] = &[
    (
        "this.responses, this.retries",
        ", [this.clientParameters = const []]",
    ),
    (
        "  final int? retries;\n",
        "  /// Member, header and whether the operation needs it.\n  final List<(String, String, bool)> clientParameters;\n",
    ),
];

/// One of the static runtime parts, with what it needs to send the parameters.
pub(super) fn runtime(plan: &Plan, part: &str, runtime: &str) -> String {
    let hooks = match part {
        "transport" => TRANSPORT,
        "wire" => WIRE,
        _ => &[],
    };
    client_parameters::hooked(&plan.protocol, runtime, hooks)
}

/// The last argument of an operation's descriptor.
pub(super) fn descriptor(operation: &OperationPlan) -> String {
    let uses: Vec<_> = operation
        .client_parameters()
        .iter()
        .map(|used| format!("({}, {}, {})", q(used.member()), q(used.name()), used.required()))
        .collect();
    if uses.is_empty() {
        String::new()
    } else {
        format!(", [{}]", uses.join(", "))
    }
}

pub(super) fn source(plan: &Plan) -> Option<String> {
    let parameters = plan.protocol.client_parameters();
    if parameters.is_empty() {
        return None;
    }
    let mut code = String::from(
        "/// Values that belong to the client and not to one call. The client sends each\n/// one with every operation that declares it.\nfinal class ClientParameters {\n  const ClientParameters({\n",
    );
    for parameter in parameters {
        code.push_str(&format!("    this.{},\n", parameter.member()));
    }
    code.push_str("  });\n");
    for parameter in parameters {
        doc(&mut code, &parameter.summary());
        if parameter.deprecated() {
            code.push_str("  @Deprecated('The API description says so.')\n");
        }
        code.push_str(&format!("  final String? {};\n", parameter.member()));
    }
    code.push_str("  String? _value(String member) => switch (member) {\n");
    for parameter in parameters {
        code.push_str(&format!(
            "    {} => {},\n",
            q(parameter.member()),
            parameter.member()
        ));
    }
    code.push_str("    _ => null,\n  };\n}\n");
    Some(code)
}

/// `const ClientParameters(clientIdentifier: 'abc123')`
pub(super) fn literal(parameters: &[&ClientParameterPlan]) -> String {
    let arguments: Vec<_> = parameters
        .iter()
        .map(|parameter| format!("{}: {}", parameter.member(), q(parameter.sample())))
        .collect();
    format!("const ClientParameters({})", arguments.join(", "))
}
