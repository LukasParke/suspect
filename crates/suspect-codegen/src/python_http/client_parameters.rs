//! The `ClientParameters` class: header parameters that a client sends itself.
use super::HttpPlan;
use super::native_examples::quote;

pub(super) const EXPORT: (&str, &str, &str) = (
    "_client_parameters",
    "ClientParameters",
    "Values that belong to the client and not to one call. Pass them as parameters= to Client or AsyncClient.",
);

pub(super) fn module(plan: &HttpPlan) -> Option<String> {
    let parameters = plan.protocol().client_parameters();
    if parameters.is_empty() {
        return None;
    }
    let mut code = String::from(
        "\"\"\"Header parameters that a client sends with every call that declares them.\"\"\"\nfrom __future__ import annotations\nimport dataclasses\n\n\n@dataclasses.dataclass(frozen=True, kw_only=True, slots=True)\nclass ClientParameters:\n    \"\"\"Values that belong to the client and not to one call.\"\"\"\n",
    );
    for parameter in parameters {
        code.push_str(&if parameter.required() {
            format!("\n    {}: str\n", parameter.member())
        } else {
            format!("\n    {}: str | None = None\n", parameter.member())
        });
        code.push_str(&format!("    {}\n", quote(&parameter.summary())));
    }
    Some(code)
}

/// `ClientParameters(client_identifier="abc123")`
pub(super) fn literal(parameters: &[&crate::http_protocol::ClientParameterPlan]) -> String {
    let arguments: Vec<_> = parameters
        .iter()
        .map(|parameter| format!("{}={}", parameter.member(), quote(parameter.sample())))
        .collect();
    format!("ClientParameters({})", arguments.join(", "))
}
