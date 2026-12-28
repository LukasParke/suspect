//! What a developer meets first: the top of a package's README and the call it
//! shows. The choices are shared, so every language opens with the same request
//! and the same sections; each backend writes that request in its own syntax.

use std::collections::BTreeMap;
use std::fmt::Write;

use crate::credential_env::CredentialEnvPlan;
use crate::http_protocol::{
    CredentialHook, CredentialRequirement, OperationPlan, ProtocolPlan, Representation,
    ResponsePlan, ResponseStatus, client_parameters,
};
use suspect_ir::contract::SourceId;

/// The environment variable that an example reads the server's address from.
pub(crate) const SERVER: &str = "API_SERVER";
/// The environment variable that an example reads its only token from.
const TOKEN: &str = "API_TOKEN";

/// The operations, best first example first. A backend shows the first one it
/// can write a complete call for.
///
/// `x-speakeasy-usage-example: true` on an operation settles it. Otherwise the
/// best example is the simplest one that shows what most calls need: a GET that
/// answers with JSON, uses the API's usual credential and asks for few inputs.
pub(crate) fn order(plan: &ProtocolPlan) -> Vec<SourceId> {
    let mut uses = BTreeMap::<Vec<&str>, usize>::new();
    for operation in plan.operations() {
        *uses.entry(schemes(operation)).or_default() += 1;
    }
    // On a tie the scheme that is declared by the earliest name wins, so that
    // the choice doesn't depend on the order of operations.
    let usual = uses
        .iter()
        .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
        .map(|(schemes, _)| schemes.clone())
        .unwrap_or_default();
    let mut ranked = plan.operations().iter().collect::<Vec<_>>();
    ranked.sort_by_key(|operation| {
        (
            !marked(operation),
            operation.deprecated(),
            !answers_with_json(operation),
            operation.method().as_str() != "GET",
            operation.body().is_some_and(|body| body.required()),
            schemes(operation) != usual,
            operation
                .parameters()
                .iter()
                .filter(|parameter| parameter.required())
                .count(),
            operation
                .path()
                .split('/')
                .filter(|part| !part.is_empty())
                .count(),
        )
    });
    ranked
        .into_iter()
        .map(|operation| operation.source().use_site().source().clone())
        .collect()
}

/// Sorts a backend's own operations into [`order`].
pub(crate) fn ranked<'a, T>(
    plan: &ProtocolPlan,
    operations: &'a [T],
    source: impl Fn(&'a T) -> &'a SourceId,
) -> Vec<&'a T> {
    let rank = order(plan)
        .into_iter()
        .enumerate()
        .map(|(rank, source)| (source, rank))
        .collect::<BTreeMap<_, _>>();
    let mut operations = operations.iter().collect::<Vec<_>>();
    operations.sort_by_key(|operation| rank.get(source(operation)).copied().unwrap_or(usize::MAX));
    operations
}

fn marked(operation: &OperationPlan) -> bool {
    operation.annotations().iter().any(|annotation| {
        annotation
            .source()
            .source()
            .pointer()
            .ends_with("/x-speakeasy-usage-example")
            && !matches!(
                annotation.value(),
                serde_json::Value::Null | serde_json::Value::Bool(false)
            )
    })
}

/// The schema of the answer, when a call can only succeed with one JSON document.
/// Languages whose models don't print themselves use its codec.
pub(crate) fn answer(operation: &OperationPlan) -> Option<&SourceId> {
    let mut successes = operation.responses().iter().filter(|response| {
        matches!(
            response.status(),
            ResponseStatus::Exact(200..=299) | ResponseStatus::Range(2) | ResponseStatus::Default
        )
    });
    let (Some(response), None) = (successes.next(), successes.next()) else {
        return None;
    };
    let [media] = response.media() else {
        return None;
    };
    match media.representation() {
        Representation::Json { codec } => codec.as_ref().map(|codec| codec.schema().id()),
        _ => None,
    }
}

/// Whether the source declares a credential as a bearer token.
pub(crate) fn bearer(plan: &ProtocolPlan, credential: &Credential) -> bool {
    plan.operations()
        .iter()
        .flat_map(|operation| operation.security().alternatives())
        .flat_map(|alternative| alternative.requirements())
        .any(|requirement| {
            requirement.name() == credential.scheme
                && matches!(requirement.credential(), CredentialHook::Bearer { .. })
        })
}

/// The response a successful call returns.
fn success(operation: &OperationPlan) -> Option<&ResponsePlan> {
    operation.responses().iter().find(|response| {
        matches!(
            response.status(),
            ResponseStatus::Exact(200..=299) | ResponseStatus::Range(2)
        )
    })
}

fn answers_with_json(operation: &OperationPlan) -> bool {
    success(operation)
        .and_then(|response| response.media().first())
        .is_some_and(|media| matches!(media.representation(), Representation::Json { .. }))
}

fn requirements(operation: &OperationPlan) -> &[CredentialRequirement] {
    operation
        .security()
        .alternatives()
        .first()
        .map_or(&[], |alternative| alternative.requirements())
}

fn schemes(operation: &OperationPlan) -> Vec<&str> {
    requirements(operation)
        .iter()
        .map(CredentialRequirement::name)
        .collect()
}

/// How a credential is written in an example.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CredentialKind {
    /// One string: a bearer token or an API key.
    Token,
    /// A user name and a password, read from two variables.
    Basic,
    /// A complete `Authorization` value for OAuth 2.0 or OpenID Connect.
    Authorization,
}

/// One credential of the example call and the variable it is read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Credential {
    /// The scheme's name in the source.
    pub(crate) scheme: String,
    pub(crate) kind: CredentialKind,
    /// The variable; for [`CredentialKind::Basic`] the one with the password.
    pub(crate) variable: String,
}

impl Credential {
    /// The variable with the user name of a [`CredentialKind::Basic`] credential.
    pub(crate) fn user_variable(&self) -> String {
        self.variable.replace("PASSWORD", "USERNAME")
    }
}

/// The credentials an example has to pass. Empty when the call needs none, or
/// when the client reads all of them from its environment by itself.
pub(crate) fn credentials(
    operation: &OperationPlan,
    environment: Option<&CredentialEnvPlan>,
) -> Vec<Credential> {
    if environment.is_some_and(|plan| !bound(operation, plan).is_empty()) {
        return Vec::new();
    }
    let requirements = requirements(operation);
    let only = requirements.len() == 1;
    requirements
        .iter()
        .map(|requirement| {
            let kind = match requirement.credential() {
                CredentialHook::Bearer { .. } | CredentialHook::ApiKey { .. } => {
                    CredentialKind::Token
                }
                CredentialHook::Basic => CredentialKind::Basic,
                CredentialHook::OAuth2 { .. } | CredentialHook::OpenIdConnect { .. } => {
                    CredentialKind::Authorization
                }
            };
            let prefix = if only {
                "API".to_owned()
            } else {
                variable(requirement.name())
            };
            Credential {
                scheme: requirement.name().to_owned(),
                kind,
                variable: match kind {
                    CredentialKind::Basic => format!("{prefix}_PASSWORD"),
                    _ if only => TOKEN.to_owned(),
                    _ => prefix,
                },
            }
        })
        .collect()
}

/// The variables the client reads for this call, when it can read them all.
fn bound<'a>(operation: &OperationPlan, plan: &'a CredentialEnvPlan) -> Vec<&'a str> {
    requirements(operation)
        .iter()
        .map(|requirement| {
            plan.bindings()
                .iter()
                .find(|binding| binding.name() == requirement.name())
                .map(|binding| binding.variable())
        })
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default()
}

/// `API_KEY` for `apiKey`: a scheme's name as an environment variable.
fn variable(scheme: &str) -> String {
    let mut name = String::new();
    let mut lower = false;
    for character in scheme.chars() {
        if character.is_ascii_uppercase() && lower {
            name.push('_');
        }
        lower = character.is_ascii_lowercase() || character.is_ascii_digit();
        name.push(if character.is_ascii_alphanumeric() {
            character.to_ascii_uppercase()
        } else {
            '_'
        });
    }
    if !name.starts_with(|first: char| first.is_ascii_alphabetic()) {
        name.insert_str(0, "API_");
    }
    name
}

/// Whether the caller has to say where the server is. The source answers that
/// only with one complete, absolute address.
pub(crate) fn needs_server(operation: &OperationPlan) -> bool {
    operation
        .servers()
        .candidates()
        .first()
        .is_none_or(|server| {
            let template = server.template();
            !server.variables().is_empty()
                || !(template.starts_with("https://") || template.starts_with("http://"))
        })
}

/// The top of a README.
pub(crate) struct Opening<'a> {
    /// The package's name, as it is installed.
    pub(crate) package: &'a str,
    /// The language, as in "Python".
    pub(crate) language: &'a str,
    /// What the package needs, as in "Python 3.11 or newer".
    pub(crate) requires: &'a str,
    /// Install instructions in Markdown.
    pub(crate) install: String,
    /// The Markdown name of the language.
    pub(crate) fence: &'a str,
    /// The operation in the example, with the complete program that calls it.
    pub(crate) example: Option<(&'a OperationPlan, String)>,
    /// The file in the package that holds the same program.
    pub(crate) file: Option<&'a str>,
    /// How a program sets the client parameters; unused when there are none.
    pub(crate) parameters: String,
}

impl Opening<'_> {
    pub(crate) fn render(
        &self,
        plan: &ProtocolPlan,
        environment: Option<&CredentialEnvPlan>,
    ) -> String {
        self.first_request(plan, environment)
            + &client_parameters::guide(plan, self.fence, &self.parameters)
    }

    fn first_request(
        &self,
        plan: &ProtocolPlan,
        environment: Option<&CredentialEnvPlan>,
    ) -> String {
        let api = plan.title().trim();
        let api = if api.is_empty() {
            "this API".to_owned()
        } else if api.ends_with("API") {
            format!("the {}", escape(api))
        } else {
            format!("the {} API", escape(api))
        };
        let mut text = format!(
            "# {}\n\nA typed {} client for {api}. Needs {}.\n\n## Install\n\n{}\n\n## First request\n\n",
            self.package,
            self.language,
            self.requires,
            self.install.trim()
        );
        let Some((operation, code)) = &self.example else {
            text.push_str(
                "The API description has no examples for the inputs its operations need, so \
                 there is no complete call to show here. The reference lists every operation with \
                 its inputs.\n\n",
            );
            return text;
        };
        let mut variables = Vec::new();
        for credential in credentials(operation, environment) {
            match credential.kind {
                CredentialKind::Token => variables.push(format!(
                    "`{}` to your {}",
                    credential.variable,
                    if credential.variable == TOKEN {
                        "token".to_owned()
                    } else {
                        format!("`{}` credential", credential.scheme)
                    }
                )),
                CredentialKind::Basic => {
                    variables.push(format!(
                        "`{}` to your user name",
                        credential.user_variable()
                    ));
                    variables.push(format!("`{}` to your password", credential.variable));
                }
                CredentialKind::Authorization => {
                    variables.push(format!("`{}` to your access token", credential.variable));
                }
            }
        }
        if let Some(environment) = environment {
            for variable in bound(operation, environment) {
                variables.push(format!("`{variable}` to your token"));
            }
        }
        if needs_server(operation) {
            variables.push(format!("`{SERVER}` to the server's address"));
        }
        let call = format!(
            "calls `{} {}`{}",
            operation.method().as_str(),
            operation.path(),
            operation
                .summary()
                .map_or_else(String::new, |summary| format!(
                    " ({})",
                    escape(summary.value().trim().trim_end_matches('.'))
                ))
        );
        if let Some((last, rest)) = variables.split_last() {
            let list = if rest.is_empty() {
                last.clone()
            } else {
                format!("{} and {last}", rest.join(", "))
            };
            write!(
                text,
                "Set {list}. This program {call} and prints the answer:"
            )
            .unwrap();
        } else {
            write!(text, "This program {call} and prints the answer:").unwrap();
        }
        write!(text, "\n\n```{}\n{}\n```\n\n", self.fence, code.trim_end()).unwrap();
        if let Some(file) = self.file {
            write!(text, "The same program is in `{file}`.\n\n").unwrap();
        }
        text
    }
}

/// Source text on one line, without Markdown or HTML of its own.
fn escape(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut escaped = String::new();
    for character in text.chars() {
        match character {
            '<' => escaped.push_str("&lt;"),
            '&' => escaped.push_str("&amp;"),
            '\\' | '`' | '*' | '_' | '[' | ']' => {
                escaped.push('\\');
                escaped.push(character);
            }
            _ => escaped.push(character),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scheme_names_become_variables() {
        for (scheme, expected) in [
            ("apiKey", "API_KEY"),
            ("X-Token", "X_TOKEN"),
            ("OAuth2", "OAUTH2"),
            ("2fa", "API_2FA"),
        ] {
            assert_eq!(variable(scheme), expected);
        }
    }

    #[test]
    fn source_text_adds_no_markup() {
        assert_eq!(escape("Get\n <b>`all`</b>"), "Get &lt;b>\\`all\\`&lt;/b>");
    }
}
