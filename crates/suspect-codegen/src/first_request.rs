//! What a developer meets first: the top of a package's README and the call it
//! shows. The choices are shared, so every language opens with the same request
//! and the same sections; each backend writes that request in its own syntax.

use std::collections::BTreeMap;
use std::fmt::Write;

use crate::credential_env::CredentialEnvPlan;
use crate::http_protocol::{
    CredentialHook, CredentialRequirement, OperationPlan, ParameterLocation, ProtocolPlan,
    Representation, ResponsePlan, ResponseStatus, client_parameters,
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

/// The programs of a README: the first request, and the same call with its
/// failures handled.
pub(crate) struct Example<'a> {
    pub(crate) operation: &'a OperationPlan,
    /// The complete program that makes the first request.
    pub(crate) program: String,
    /// The lines that make the call and handle its failures.
    pub(crate) failure: String,
    /// The complete program around these lines.
    pub(crate) failure_program: String,
}

/// A package's README. Every language has the same sections in the same order,
/// so whoever knows one package finds everything in the others.
pub(crate) struct Readme<'a> {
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
    pub(crate) example: Option<Example<'a>>,
    /// The files in the package that hold the example's two programs.
    pub(crate) files: [Option<&'a str>; 2],
    /// What to know about the client, below the first request.
    pub(crate) client: String,
    /// How a program sets the client parameters; unused when there are none.
    pub(crate) parameters: String,
    /// How a client is made that reads its credentials from the environment.
    pub(crate) from_environment: &'a str,
    /// How a program passes credentials itself: a sentence.
    pub(crate) credentials: String,
    /// The error of a declared error response, and the one of any other failure.
    pub(crate) errors: [&'a str; 2],
    /// A Markdown list that says how calls behave.
    pub(crate) behaviour: String,
    /// How long a call may take, and what changes that.
    pub(crate) timeout: String,
    /// The section's text about repeated calls.
    pub(crate) retries: String,
    /// A Markdown list of what else there is to read.
    pub(crate) reference: String,
}

impl Readme<'_> {
    pub(crate) fn render(
        &self,
        plan: &ProtocolPlan,
        environment: Option<&CredentialEnvPlan>,
    ) -> String {
        let mut text = self.first_request(plan, environment);
        if !self.client.is_empty() {
            write!(text, "{}\n\n", self.client.trim()).unwrap();
        }
        text.push_str(&client_parameters::guide(
            plan,
            self.fence,
            &self.parameters,
        ));
        self.credentials(&mut text, plan, environment);
        self.failures(&mut text);
        write!(
            text,
            "## How calls behave\n\n{}\n\n## Timeouts and retries\n\n{}\n\n{}\n\n## Find an operation\n\n[API.md]({INDEX}) lists {} with the method that calls it, one line each, so you can search it by name, path or description.\n\n## Reference\n\n{}\n",
            self.behaviour.trim(),
            self.timeout,
            self.retries.trim(),
            match plan.operations().len() {
                1 => "the operation".to_owned(),
                count => format!("all {count} operations"),
            },
            self.reference.trim(),
        )
        .unwrap();
        text
    }

    fn credentials(
        &self,
        text: &mut String,
        plan: &ProtocolPlan,
        environment: Option<&CredentialEnvPlan>,
    ) {
        let mut schemes = BTreeMap::new();
        for requirement in plan
            .operations()
            .iter()
            .flat_map(|operation| operation.security().alternatives())
            .flat_map(|alternative| alternative.requirements())
        {
            schemes
                .entry(requirement.name())
                .or_insert_with(|| what(requirement.credential()));
        }
        if schemes.is_empty() {
            return;
        }
        text.push_str("## Credentials\n\n");
        let bindings = environment.map_or(&[][..], CredentialEnvPlan::bindings);
        if bindings.is_empty() {
            write!(
                text,
                "{}\n\n| Name | What it is |\n| --- | --- |\n",
                self.credentials
            )
            .unwrap();
        } else {
            write!(
                text,
                "{} reads these variables once, when it creates the client:\n\n| Variable | What it is |\n| --- | --- |\n",
                self.from_environment
            )
            .unwrap();
            for binding in bindings {
                let kind = schemes.remove(binding.name());
                writeln!(
                    text,
                    "| `{}` | {} |",
                    binding.variable(),
                    kind.as_deref().unwrap_or("A credential")
                )
                .unwrap();
            }
            write!(
                text,
                "\n{} The environment isn't read then.\n\n",
                self.credentials
            )
            .unwrap();
            if !schemes.is_empty() {
                text.push_str(
                    "These credentials have no variable:\n\n| Name | What it is |\n| --- | --- |\n",
                );
            }
        }
        for (name, kind) in &schemes {
            writeln!(text, "| `{}` | {kind} |", name.replace('|', "\\|")).unwrap();
        }
        if !schemes.is_empty() {
            text.push('\n');
        }
        text.push_str("A call that needs a credential you didn't supply fails before it is sent. The client doesn't fetch or refresh tokens.\n\n");
    }

    fn failures(&self, text: &mut String) {
        let [declared, other] = self.errors;
        write!(
            text,
            "## When a call fails\n\nThe server answered with an error that the API describes: that is {declared}. It holds the status and the decoded body. Anything else that goes wrong is {other}: the connection failed, the call took too long, the input isn't valid, or the answer doesn't match the API description.\n\n"
        )
        .unwrap();
        if let Some(example) = &self.example {
            write!(
                text,
                "```{}\n{}\n```\n\n",
                self.fence,
                example.failure.trim_end()
            )
            .unwrap();
            if let Some(file) = self.files[1] {
                write!(text, "The complete program is in `{file}`.\n\n").unwrap();
            }
        }
        text.push_str("The message names the operation, the place and the reason. It never holds a value that was sent or received, so it is safe to log.\n\n");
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
        let Some(Example {
            operation, program, ..
        }) = &self.example
        else {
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
        write!(
            text,
            "\n\n```{}\n{}\n```\n\n",
            self.fence,
            program.trim_end()
        )
        .unwrap();
        if let Some(file) = self.files[0] {
            write!(text, "The same program is in `{file}`.\n\n").unwrap();
        }
        text
    }
}

/// What a caller has to have for a credential.
fn what(credential: &CredentialHook) -> String {
    match credential {
        CredentialHook::Bearer { .. } => "A bearer token".to_owned(),
        CredentialHook::Basic => "A user name and a password".to_owned(),
        CredentialHook::ApiKey { location, name } => {
            let place = match location {
                ParameterLocation::Header => "header",
                ParameterLocation::Cookie => "cookie",
                _ => "query parameter",
            };
            format!(
                "The key that is sent as the {place} `{}`",
                name.value().replace('|', "\\|")
            )
        }
        CredentialHook::OAuth2 { .. } => "An OAuth 2.0 access token".to_owned(),
        CredentialHook::OpenIdConnect { .. } => "An OpenID Connect access token".to_owned(),
    }
}

/// The operation index, next to the README.
pub(crate) const INDEX: &str = "API.md";

/// Where a package keeps what is too long for its README.
pub(crate) const GUIDE: &str = "GUIDE.md";

/// The guide of a package, from its sections.
pub(crate) fn guide(package: &str, sections: &str) -> String {
    format!(
        "# {package}: guide\n\nThe details behind the [README](README.md).\n\n{}\n",
        sections.trim()
    )
}

/// How a package calls one operation.
pub(crate) struct Call {
    /// The method's name.
    pub(crate) name: String,
    /// The native names of the inputs that a call has to pass.
    pub(crate) required: Vec<String>,
}

/// Every operation on a line of its own, for a search by name, path or
/// description.
pub(crate) fn index<'a>(
    package: &str,
    calls: impl IntoIterator<Item = (&'a OperationPlan, Call)>,
) -> String {
    let mut groups = BTreeMap::<String, Vec<String>>::new();
    for (operation, Call { name, required }) in calls {
        let mut line = format!(
            "- `{name}`: `{} {}`",
            operation.method().as_str(),
            operation.path()
        );
        if let Some(summary) = operation.summary() {
            let summary = escape(summary.value());
            if !summary.is_empty() {
                write!(line, " {}.", summary.trim_end_matches('.')).unwrap();
            }
        }
        if !required.is_empty() {
            let inputs = required
                .iter()
                .map(|input| format!("`{input}`"))
                .collect::<Vec<_>>();
            write!(line, " Needs {}.", inputs.join(", ")).unwrap();
        }
        if operation.deprecated() {
            line.push_str(" Deprecated.");
        }
        // One tag is enough: a line that appears twice only makes a search longer.
        let tag = operation
            .tags()
            .first()
            .map_or_else(|| "Other".to_owned(), |tag| escape(tag.value()));
        groups.entry(tag).or_default().push(line);
    }
    let mut text = format!("# {package}: every operation\n");
    for (tag, lines) in groups {
        write!(text, "\n## {tag}\n\n{}\n", lines.join("\n")).unwrap();
    }
    text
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
