//! The credentials and servers of a package, as text for a person to read.
//!
//! Most operations of a contract share one security policy and one server list,
//! so the guide states the common case once and lists the exceptions.

use serde_json::Value;
use std::fmt::Write;

/// How the target format marks code: one backtick in Markdown, two in reStructuredText.
#[derive(Clone, Copy)]
pub(crate) struct Style(pub &'static str);

impl Style {
    fn code(self, text: &str) -> String {
        // Neither format can hold its own mark or a line break inside.
        let text = text.replace('`', "'").replace(['\n', '\r'], " ");
        format!("{0}{text}{0}", self.0)
    }
}

/// `records` holds one `{method, security, servers}` object per operation, with
/// the serialized protocol descriptors.
pub(crate) fn render(records: &[Value], style: Style) -> String {
    let mut out = String::new();
    let mut schemes: Vec<(&str, &Value)> = Vec::new();
    for requirement in records.iter().flat_map(alternatives).flat_map(requirements) {
        let name = requirement["name"].as_str().unwrap_or_default();
        if !schemes.iter().any(|(known, _)| *known == name) {
            schemes.push((name, requirement));
        }
    }
    if !schemes.is_empty() {
        out.push_str("Credentials:\n\n");
        for (name, requirement) in schemes {
            let kind = credential(&requirement["credential"], style);
            write!(out, "- {}: {kind}.", style.code(name)).unwrap();
            if let Some(text) = summary(&requirement["description"]) {
                write!(out, " {text}").unwrap();
            }
            out.push('\n');
        }
        out.push('\n');
    }
    out.push_str("Credentials that each operation takes:\n\n");
    group(&mut out, records, style, |record| {
        let choices: Vec<String> = alternatives(record)
            .map(|alternative| {
                let names: Vec<_> = requirements(alternative)
                    .map(|r| style.code(r["name"].as_str().unwrap_or_default()))
                    .collect();
                if names.is_empty() {
                    "none".into()
                } else {
                    names.join(" and ")
                }
            })
            .collect();
        if choices.is_empty() {
            "none".into()
        } else {
            choices.join(", or ")
        }
    });
    out.push_str("\nServers that each operation uses, by index:\n\n");
    group(&mut out, records, style, |record| {
        let servers: Vec<_> = list(&record["servers"]["candidates"])
            .enumerate()
            .map(|(index, server)| {
                let mut text = format!(
                    "{index} {}",
                    style.code(server["template"].as_str().unwrap_or_default())
                );
                let variables: Vec<_> = list(&server["variables"])
                    .map(|variable| {
                        format!(
                            "{} = {}",
                            style.code(variable["name"].as_str().unwrap_or_default()),
                            style.code(variable["default"]["value"].as_str().unwrap_or_default())
                        )
                    })
                    .collect();
                if !variables.is_empty() {
                    write!(text, " (defaults {})", variables.join(", ")).unwrap();
                }
                text
            })
            .collect();
        servers.join("; ")
    });
    out
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}
fn alternatives(record: &Value) -> impl Iterator<Item = &Value> {
    list(&record["security"]["alternatives"])
}
fn requirements(alternative: &Value) -> impl Iterator<Item = &Value> {
    list(&alternative["requirements"])
}

/// One line per distinct answer, the most common one first and without its
/// operations when there are others to tell it from.
fn group(out: &mut String, records: &[Value], style: Style, key: impl Fn(&Value) -> String) {
    let mut groups: Vec<(String, Vec<&str>)> = Vec::new();
    for record in records {
        let key = key(record);
        let method = record["method"].as_str().unwrap_or_default();
        match groups.iter_mut().find(|(known, _)| *known == key) {
            Some((_, methods)) => methods.push(method),
            None => groups.push((key, vec![method])),
        }
    }
    groups.sort_by_key(|(_, methods)| std::cmp::Reverse(methods.len()));
    let only = groups.len() == 1;
    for (index, (key, methods)) in groups.iter().enumerate() {
        let who = if only {
            "every operation".into()
        } else if index == 0 {
            "every operation not listed below".into()
        } else {
            methods
                .iter()
                .map(|method| style.code(method))
                .collect::<Vec<_>>()
                .join(", ")
        };
        writeln!(out, "- {key}: {who}.").unwrap();
    }
}

fn credential(credential: &Value, style: Style) -> String {
    match credential["kind"].as_str() {
        Some("api-key") => format!(
            "API key in the {} {}",
            credential["location"].as_str().unwrap_or("request"),
            style.code(credential["name"]["value"].as_str().unwrap_or_default())
        ),
        Some(kind) => format!("{} credential", kind.replace('-', " ")),
        None => "credential".into(),
    }
}

/// The first paragraph of a description, on one line and without markup that
/// would mean something else in the target format.
fn summary(description: &Value) -> Option<String> {
    let text = description["value"].as_str()?;
    let paragraph = text.trim().split("\n\n").next()?;
    let line = paragraph
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(['`', '*', '|', '<', '>', '\\'], "");
    (!line.is_empty()).then_some(line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn record(method: &str, scheme: Option<&str>, server: &str) -> Value {
        let requirements: Vec<_> = scheme
            .map(|name| {
                json!({"name":name,"description":{"value":"The `token`.\nFrom *plex.tv*.\n\nMore."},
                    "credential":{"kind":"api-key","location":"header","name":{"value":"X-Token"}}})
            })
            .into_iter()
            .collect();
        json!({"method":method,"security":{"alternatives":[{"requirements":requirements}]},
            "servers":{"candidates":[{"template":server,"variables":[{"name":"port","default":{"value":"1"}}]}]}})
    }

    #[test]
    fn the_common_case_is_stated_once() {
        let mut records: Vec<_> = (0..300)
            .map(|index| record(&format!("op_{index}"), Some("token"), "https://{port}"))
            .collect();
        records.push(record("sign_in", None, "https://plex.tv"));
        let text = render(&records, Style("`"));
        assert_eq!(
            text,
            "Credentials:\n\n\
             - `token`: API key in the header `X-Token`. The token. From plex.tv.\n\n\
             Credentials that each operation takes:\n\n\
             - `token`: every operation not listed below.\n- none: `sign_in`.\n\n\
             Servers that each operation uses, by index:\n\n\
             - 0 `https://{port}` (defaults `port` = `1`): every operation not listed below.\n\
             - 0 `https://plex.tv` (defaults `port` = `1`): `sign_in`.\n"
        );
    }
}
