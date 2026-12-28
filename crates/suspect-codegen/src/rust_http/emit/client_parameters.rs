//! The `ClientParameters` struct: header parameters that a client sends itself.
use super::HttpPlan;
use crate::http_protocol::{ClientParameterPlan, client_parameters};
use crate::rust_models::prose;

const HOOKS: &[(&str, &str)] = &[
    ("mod descriptors;\n", "mod client_parameters;\n"),
    (
        "pub use descriptors::*;\n",
        "pub use client_parameters::ClientParameters;\n",
    ),
    (
        "    pub max_retries: Option<u32>,\n",
        "    /// Sent with every operation that declares them.\n    pub parameters: ClientParameters,\n",
    ),
    (
        "            max_retries: None,\n",
        "            parameters: ClientParameters::default(),\n",
    ),
    (
        "        self.credentials\n            .attach(op, &mut query, &mut cookies, &mut headers)?;\n",
        "        self.options.parameters.apply(op, &mut headers)?;\n",
    ),
];

pub(super) fn runtime(plan: &HttpPlan, runtime: &str) -> String {
    client_parameters::hooked(plan.protocol(), runtime, HOOKS)
}

pub(super) fn module(plan: &HttpPlan) -> Option<String> {
    let parameters = plan.protocol().client_parameters();
    if parameters.is_empty() {
        return None;
    }
    let mut code = String::from(
        "//! Header parameters that a client sends with every operation that declares them.\nuse super::{Operation, SdkError, representation_error, validation_error};\n\n/// Values that belong to the client and not to one call.\n#[derive(Debug, Clone, Default, PartialEq, Eq)]\npub struct ClientParameters {\n",
    );
    for parameter in parameters {
        code.push_str(&format!(
            "    /// {}\n    pub {}: Option<String>,\n",
            prose(&parameter.summary()),
            parameter.member()
        ));
    }
    code.push_str("}\n\nimpl ClientParameters {\n    fn value(&self, member: &str) -> Option<&str> {\n        match member {\n");
    for parameter in parameters {
        let member = parameter.member();
        code.push_str(&format!(
            "            {member:?} => self.{member}.as_deref(),\n"
        ));
    }
    code.push_str("            _ => None,\n        }\n    }\n\n    pub(super) fn apply(\n        &self,\n        op: &Operation,\n        headers: &mut Vec<(String, Vec<u8>)>,\n    ) -> Result<(), SdkError> {\n        for (member, name, required) in declared(op.operation_id) {\n            match self.value(member) {\n                Some(value) if value.contains(|c: char| c != '\\t' && c.is_control()) => {\n                    return Err(representation_error(\n                        op.source,\n                        op.source,\n                        format!(\"control character in the client parameter {member}\"),\n                    ));\n                }\n                Some(value) => headers.push(((*name).into(), value.as_bytes().to_vec())),\n                None if *required => {\n                    return Err(validation_error(\n                        op.source,\n                        op.source,\n                        format!(\"{member} is required: set it in ClientOptions::parameters\"),\n                    ));\n                }\n                None => {}\n            }\n        }\n        Ok(())\n    }\n}\n\n/// Member, header and whether the operation needs it.\nfn declared(operation: &str) -> &'static [(&'static str, &'static str, bool)] {\n    match operation {\n");
    for (uses, operations) in client_parameters::groups(plan.protocol()) {
        let list: Vec<_> = uses
            .iter()
            .map(|used| {
                format!(
                    "({:?}, {:?}, {})",
                    used.member(),
                    used.name(),
                    used.required()
                )
            })
            .collect();
        let operations: Vec<_> = operations
            .iter()
            .filter_map(|operation| operation.operation_id())
            .map(|id| format!("{:?}", id.value()))
            .collect();
        code.push_str(&format!(
            "        {} => &[{}],\n",
            operations.join("\n        | "),
            list.join(", ")
        ));
    }
    code.push_str("        _ => &[],\n    }\n}\n");
    Some(code)
}

/// `ClientParameters { client_identifier: Some("abc123".into()), ..Default::default() }`
pub(super) fn literal(plan: &HttpPlan, parameters: &[&ClientParameterPlan]) -> String {
    let mut fields: Vec<_> = parameters
        .iter()
        .map(|parameter| {
            format!(
                "{}: Some({:?}.into())",
                parameter.member(),
                parameter.sample()
            )
        })
        .collect();
    if fields.len() < plan.protocol().client_parameters().len() {
        fields.push("..Default::default()".into());
    }
    format!("ClientParameters {{ {} }}", fields.join(", "))
}
