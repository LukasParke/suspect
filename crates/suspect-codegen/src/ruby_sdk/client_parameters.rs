//! The `ClientParameters` class: header parameters that a client sends itself.
use super::{
    SdkPlan,
    emit::{esc, q},
};
use crate::http_protocol::{ClientParameterPlan, client_parameters};

const HOOKS: &[(&str, &str)] = &[
    (
        "timeout: 30.0, max_retries: nil,",
        " parameters: ClientParameters.new,",
    ),
    (
        "    # 0 through 10; nil keeps the SDK's default.\n",
        "    # `parameters:` are the ClientParameters, sent with every operation that\n    # declares them.\n",
    ),
    (
        "      @max_retries = max_retries\n",
        "      raise ArgumentError, 'parameters must be ClientParameters' unless parameters.instance_of?(ClientParameters)\n      @parameters = parameters\n",
    ),
    (
        "          ownership[['cookie', p['name']]] = true; cookies << serialized\n        end\n      end\n",
        r"      op[:wire].fetch('client_parameters', []).each do |used|
        member = used['member']
        value = @parameters.public_send(member)
        if value.nil?
          raise RequestError.new(member + ' is required: set it with parameters: ClientParameters.new', source: op[:source], operation_id: op[:id]) if used['required']
          next
        end
        raise RequestError.new('control character in the client parameter ' + member, source: op[:source], operation_id: op[:id]) if /[\x00-\x08\x0a-\x1f\x7f]/n.match?(value.b)
        attach(headers, queries, cookies, ownership, 'header', used['name'], value, op[:source])
      end
",
    ),
];

pub(super) fn runtime(plan: &SdkPlan, runtime: &str) -> String {
    client_parameters::hooked(plan.protocol(), runtime, HOOKS)
}

/// The RBS signatures of the class and of the client's option.
pub(super) fn signatures(plan: &SdkPlan, signatures: String) -> String {
    let parameters = plan.protocol().client_parameters();
    if parameters.is_empty() {
        return signatures;
    }
    let mut class = String::from("  class ClientParameters\n");
    for parameter in parameters {
        class.push_str(&format!("    attr_reader {}: String?\n", parameter.member()));
    }
    let options: Vec<_> = parameters
        .iter()
        .map(|parameter| format!("?{}: String?", parameter.member()))
        .collect();
    class.push_str(&format!(
        "    def initialize: ({}) -> void\n  end\n  class Client\n",
        options.join(", ")
    ));
    signatures
        .replacen("  class Client\n", &class, 1)
        .replace(
            "?max_retries: Integer?,",
            "?max_retries: Integer?, ?parameters: ClientParameters,",
        )
}

pub(super) fn source(plan: &SdkPlan, namespace: &str) -> Option<String> {
    let parameters = plan.protocol().client_parameters();
    if parameters.is_empty() {
        return None;
    }
    let mut code = format!(
        "# frozen_string_literal: true\nmodule {namespace}\n  # Values that belong to the client and not to one call. The client sends each\n  # one with every operation that declares it.\n  class ClientParameters\n"
    );
    for parameter in parameters {
        code.push_str(&format!("    # {}\n", esc(&parameter.summary())));
        if parameter.deprecated() {
            code.push_str("    # @deprecated The API description says so.\n");
        }
        code.push_str(&format!(
            "    # @return [String, nil]\n    attr_reader :{}\n",
            parameter.member()
        ));
    }
    let members: Vec<_> = parameters.iter().map(|p| p.member()).collect();
    let options: Vec<_> = members.iter().map(|m| format!("{m}: nil")).collect();
    code.push_str(&format!(
        "    def initialize({})\n",
        options.join(", ")
    ));
    for member in &members {
        code.push_str(&format!(
            "      @{member} = checked({}, {member})\n",
            q(member)
        ));
    }
    code.push_str("      freeze\n    end\n\n    private\n\n    def checked(name, value)\n      raise ArgumentError, name + ' must be a String or nil' unless value.nil? || value.instance_of?(String)\n      value&.dup&.freeze\n    end\n  end\nend\n");
    Some(code)
}

/// `PlexSdk::ClientParameters.new(client_identifier: "abc123")`
pub(super) fn literal(namespace: &str, parameters: &[&ClientParameterPlan]) -> String {
    let arguments: Vec<_> = parameters
        .iter()
        .map(|parameter| format!("{}: {}", parameter.member(), q(parameter.sample())))
        .collect();
    format!(
        "{namespace}::ClientParameters.new({})",
        arguments.join(", ")
    )
}
