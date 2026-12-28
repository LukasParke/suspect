//! What a parameter means, for the documentation of every language.

use crate::http_protocol::{ParameterLocation, ParameterPlan};

/// The description of a parameter and where it is sent, on one line:
/// ``The name of the client product. Sent as the header `X-Plex-Product`.``
///
/// The text is unescaped. Each backend escapes it for its own comments.
pub(crate) fn line(parameter: &ParameterPlan) -> String {
    let mut line = parameter.description().map_or_else(String::new, |text| {
        text.value()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    });
    if !line.is_empty() {
        if !line.ends_with(['.', '!', '?', ':']) {
            line.push('.');
        }
        line.push(' ');
    }
    if parameter.deprecated() {
        line.insert_str(0, "Deprecated. ");
    }
    let place = match parameter.location() {
        ParameterLocation::Path => "in the path as",
        ParameterLocation::Query => "as the query parameter",
        ParameterLocation::Querystring => "as the whole query string",
        ParameterLocation::Header => "as the header",
        ParameterLocation::Cookie => "as the cookie",
    };
    line.push_str(&format!("Sent {place} `{}`.", parameter.name()));
    line
}
