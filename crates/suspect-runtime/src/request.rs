//! Request conformance: parameters and body against a declared operation.

use suspect_ir::{IrMedia, IrOperation, IrParameter, is_json_media_type, media_essence};

use crate::{Direction, Schemas, Violation, ViolationKind};

/// One inbound exchange, in the shape every caller already has.
#[derive(Debug, Clone, Copy)]
pub struct Exchange<'a> {
    /// Request path without the query string.
    pub path: &'a str,
    /// Raw query string, without the leading `?`.
    pub query: Option<&'a str>,
    /// Request headers in wire order.
    pub headers: &'a [(String, String)],
    /// Request body bytes.
    pub body: &'a [u8],
}

/// Validates a request against its operation: every declared parameter
/// (present, correctly typed, required ones present, including serialized
/// arrays and objects) and the request body against the declared schema.
///
/// Returns an empty vector when the request conforms. Every violation is
/// reported, not just the first, so a client fixing one problem does not
/// discover the next only after re-running.
#[must_use]
pub fn validate_request(
    operation: &IrOperation,
    schemas: &Schemas,
    exchange: Exchange<'_>,
) -> Vec<Violation> {
    let mut out = Vec::new();
    // A parameter or body declared by a reference nothing could follow
    // cannot be checked: say so, instead of passing what was not read.
    for reference in &operation.unresolved {
        out.push(Violation::indeterminate(
            format!(
                "the operation declares `{reference}`, a reference that could not be \
                 followed, so the request cannot be checked against it"
            ),
            "",
        ));
    }
    for parameter in &operation.parameters {
        let Some(schema) = parameter.schema.as_ref() else {
            continue;
        };
        let pointer = format!("/{}", parameter.name);
        match parameter.location {
            suspect_ir::ParamIn::Query => {
                check_query_parameter(
                    parameter,
                    schema,
                    schemas,
                    exchange.query,
                    &pointer,
                    &mut out,
                );
            }
            suspect_ir::ParamIn::Header => {
                let values: Vec<&str> = exchange
                    .headers
                    .iter()
                    .filter(|(name, _)| name.eq_ignore_ascii_case(&parameter.name))
                    .map(|(_, value)| value.as_str())
                    .collect();
                if values.is_empty() {
                    if parameter.required {
                        out.push(Violation::new(
                            format!("missing required header `{}`", parameter.name),
                            &pointer,
                        ));
                    }
                } else {
                    let combined = values.join(",");
                    check_serialized_value(
                        &combined,
                        schema,
                        schemas,
                        &pointer,
                        Direction::Request,
                        parameter.style.as_deref().unwrap_or("simple"),
                        parameter.explode.unwrap_or(false),
                        &mut out,
                    );
                }
            }
            suspect_ir::ParamIn::Path => {
                if let Some(raw) = segment_for(&operation.path, exchange.path, &parameter.name) {
                    check_path_value(
                        &raw,
                        &parameter.name,
                        schema,
                        schemas,
                        &pointer,
                        parameter.style.as_deref().unwrap_or("simple"),
                        parameter.explode.unwrap_or(false),
                        &mut out,
                    );
                } else if parameter.required {
                    out.push(Violation::new(
                        format!("missing required path parameter `{}`", parameter.name),
                        &pointer,
                    ));
                }
            }
            suspect_ir::ParamIn::Cookie => {
                let found = exchange
                    .headers
                    .iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case("cookie"));
                match found.and_then(|(_, value)| cookie_value(value, &parameter.name)) {
                    Some(raw) => check_serialized_value(
                        &raw,
                        schema,
                        schemas,
                        &pointer,
                        Direction::Request,
                        parameter.style.as_deref().unwrap_or("form"),
                        parameter.explode.unwrap_or(false),
                        &mut out,
                    ),
                    None if parameter.required => out.push(Violation::new(
                        format!("missing required cookie `{}`", parameter.name),
                        &pointer,
                    )),
                    None => {}
                }
            }
        }
    }

    // Request body: enforce requiredness, declared Content-Type, JSON and
    // application/x-www-form-urlencoded schemas.
    if exchange.body.is_empty() {
        if operation.request_body_required {
            out.push(Violation::new("required request body is missing", "/"));
        }
        return out;
    }

    let content_type = exchange
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
        .map(|(_, value)| media_essence(value))
        .filter(|essence| !essence.is_empty());

    if !operation.request_content.is_empty() {
        let media = match content_type.as_deref() {
            Some(essence) => match declared_media(&operation.request_content, essence) {
                Some(media) => Some((media, essence)),
                None => {
                    let declared: Vec<&str> = operation
                        .request_content
                        .iter()
                        .map(|m| m.media_type.as_str())
                        .collect();
                    out.push(
                        Violation::new(
                            format!(
                                "request content type `{essence}` is not declared (declared: {})",
                                declared.join(", ")
                            ),
                            "/",
                        )
                        .of_kind(ViolationKind::ContentType),
                    );
                    None
                }
            },
            None => suspect_ir::json_media(&operation.request_content)
                .map(|media| (media, "application/json")),
        };
        if let Some((media, _)) = &media
            && let Some(reference) = &media.unresolved
            && !operation.unresolved.contains(reference)
        {
            out.push(Violation::indeterminate(
                format!("the request body schema `{reference}` could not be resolved"),
                "/",
            ));
        }
        if let Some((media, essence)) = media
            && let Some(schema_name) = &media.schema
        {
            if essence == "application/x-www-form-urlencoded" {
                validate_form_body(
                    schema_name,
                    schemas,
                    exchange.body,
                    Direction::Request,
                    &mut out,
                );
            } else if is_json_media_type(essence) {
                validate_json_body(schema_name, schemas, exchange.body, &mut out);
            }
        }
    } else if let Some(schema_name) = &operation.body_schema {
        if content_type.as_deref() == Some("application/x-www-form-urlencoded") {
            validate_form_body(
                schema_name,
                schemas,
                exchange.body,
                Direction::Request,
                &mut out,
            );
        } else {
            validate_json_body(schema_name, schemas, exchange.body, &mut out);
        }
    }
    out
}

/// Validates a JSON request body against a component schema name.
fn validate_json_body(schema_name: &str, schemas: &Schemas, body: &[u8], out: &mut Vec<Violation>) {
    match serde_json::from_slice::<serde_json::Value>(body) {
        Ok(value) => match schemas.get(schema_name) {
            Some(schema) => {
                out.extend(schemas.validate_as(schema, &value, Direction::Request));
            }
            None => out.push(Violation::indeterminate(
                format!("request body schema `{schema_name}` is not in the component map"),
                "/",
            )),
        },
        Err(error) => out.push(Violation::new(
            format!("the request body is not valid JSON: {error}"),
            "/",
        )),
    }
}

/// Decodes and validates an `application/x-www-form-urlencoded` body against
/// its declared schema.
pub(crate) fn validate_form_body(
    schema_name: &str,
    schemas: &Schemas,
    body: &[u8],
    direction: Direction,
    out: &mut Vec<Violation>,
) {
    let Some(schema) = schemas.get(schema_name) else {
        out.push(Violation::indeterminate(
            format!("body schema `{schema_name}` is not in the component map"),
            "/",
        ));
        return;
    };
    let text = String::from_utf8_lossy(body);
    let pairs = parse_query_pairs(&text, true);
    let value = decode_object_from_pairs(&pairs, schema, schemas);
    out.extend(schemas.validate_as(schema, &value, direction));
}

/// The declared media type matching `essence` (exact, `type/*`, or `*/*`).
#[must_use]
pub fn declared_media<'c>(content: &'c [IrMedia], essence: &str) -> Option<&'c IrMedia> {
    let range = essence.split_once('/').map(|(kind, _)| format!("{kind}/*"));
    let find = |wanted: &str| {
        content
            .iter()
            .find(|media| media_essence(&media.media_type) == wanted)
    };
    find(essence)
        .or_else(|| range.as_deref().and_then(find))
        .or_else(|| find("*/*"))
}

/// Parses raw query or form string into `(key, value)` pairs.
fn parse_query_pairs(query: &str, plus_is_space: bool) -> Vec<(String, String)> {
    let dec = if plus_is_space {
        percent_decode_form
    } else {
        percent_decode
    };
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| match pair.split_once('=') {
            Some((key, value)) => (dec(key), dec(value)),
            None => (dec(pair), String::new()),
        })
        .collect()
}

/// Checks one query parameter (scalar, array, or object) honoring OpenAPI
/// `style` and `explode`.
fn check_query_parameter(
    parameter: &IrParameter,
    schema: &serde_json::Value,
    schemas: &Schemas,
    query: Option<&str>,
    pointer: &str,
    out: &mut Vec<Violation>,
) {
    let style = parameter.style.as_deref().unwrap_or("form");
    let explode = parameter.explode;
    let pairs = query
        .map(|q| parse_query_pairs(q, true))
        .unwrap_or_default();

    let mut types = Vec::new();
    declared_types(schema, schemas, 0, &mut types);

    if types.iter().any(|t| t == "object") {
        let obj_pairs: Vec<(String, String)> = match style {
            "deepObject" => {
                let prefix = format!("{}[", parameter.name);
                pairs
                    .iter()
                    .filter_map(|(k, v)| {
                        let inner = k.strip_prefix(&prefix)?.strip_suffix(']')?;
                        Some((inner.to_owned(), v.clone()))
                    })
                    .collect()
            }
            "form" if explode.unwrap_or(true) => {
                // Exploded object in query: `prop1=val1&prop2=val2`, or
                // fallback to `name=k1,v1,k2,v2` if the named key appears.
                let named: Vec<&str> = pairs
                    .iter()
                    .filter(|(k, _)| k == &parameter.name)
                    .map(|(_, v)| v.as_str())
                    .collect();
                if let [single] = named.as_slice() {
                    split_flat_kv(single, ',')
                } else {
                    let known = object_property_names(schema, schemas);
                    pairs
                        .iter()
                        .filter(|(k, _)| known.is_empty() || known.iter().any(|p| p == k))
                        .cloned()
                        .collect()
                }
            }
            _ => {
                let raw = pairs
                    .iter()
                    .find(|(k, _)| k == &parameter.name)
                    .map(|(_, v)| v.as_str());
                match raw {
                    Some(text) => split_flat_kv(text, delimiter_for(style)),
                    None => Vec::new(),
                }
            }
        };
        if obj_pairs.is_empty() {
            if parameter.required {
                out.push(Violation::new(
                    format!("missing required query parameter `{}`", parameter.name),
                    pointer,
                ));
            }
            return;
        }
        let value = decode_object_from_pairs(&obj_pairs, schema, schemas);
        validate_structured(&value, schema, schemas, pointer, Direction::Request, out);
        return;
    }

    let matched: Vec<&str> = pairs
        .iter()
        .filter(|(k, _)| k == &parameter.name)
        .map(|(_, v)| v.as_str())
        .collect();
    if matched.is_empty() {
        if parameter.required {
            out.push(Violation::new(
                format!("missing required query parameter `{}`", parameter.name),
                pointer,
            ));
        }
        return;
    }

    if types.iter().any(|t| t == "array") {
        let delim = delimiter_for(style);
        let items_schema = resolve_items_schema(schema, schemas);
        let to_array = |raws: &[&str]| -> serde_json::Value {
            serde_json::Value::Array(
                raws.iter()
                    .map(|raw| coerce_for_schema(raw, items_schema, schemas))
                    .collect(),
            )
        };
        let candidates: Vec<serde_json::Value> = match (style, explode, matched.as_slice()) {
            ("spaceDelimited" | "pipeDelimited", _, [single]) => {
                let parts: Vec<&str> = if single.is_empty() {
                    Vec::new()
                } else {
                    single.split(delim).collect()
                };
                vec![to_array(&parts)]
            }
            (_, Some(false), [single]) => {
                let parts: Vec<&str> = if single.is_empty() {
                    Vec::new()
                } else {
                    single.split(delim).collect()
                };
                vec![to_array(&parts)]
            }
            (_, Some(true), _) => vec![to_array(&matched)],
            (_, None, [single]) if single.contains(delim) => {
                // Default `explode` omitted: accept comma-separated single
                // value (common in specs) as well as literal single item.
                let split: Vec<&str> = single.split(delim).collect();
                vec![to_array(&split), to_array(&matched)]
            }
            _ => vec![to_array(&matched)],
        };
        validate_candidates(
            &candidates,
            schema,
            schemas,
            pointer,
            Direction::Request,
            out,
        );
        return;
    }

    check_scalar(
        matched[0],
        schema,
        schemas,
        pointer,
        Direction::Request,
        out,
    );
}

/// Checks a path parameter honoring `simple` (default), `label` (`.val`), and
/// `matrix` (`;name=val`) styles.
#[allow(clippy::too_many_arguments)]
fn check_path_value(
    raw: &str,
    name: &str,
    schema: &serde_json::Value,
    schemas: &Schemas,
    pointer: &str,
    style: &str,
    explode: bool,
    out: &mut Vec<Violation>,
) {
    let normalized = match style {
        "label" => raw.strip_prefix('.').unwrap_or(raw),
        "matrix" => {
            let trimmed = raw.strip_prefix(';').unwrap_or(raw);
            let prefix = format!("{name}=");
            trimmed.strip_prefix(&prefix).unwrap_or(trimmed)
        }
        _ => raw,
    };
    let effective_style = match style {
        "label" if explode => "label-explode",
        "matrix" if explode => "matrix-explode",
        _ => "simple",
    };
    check_serialized_value(
        normalized,
        schema,
        schemas,
        pointer,
        Direction::Request,
        effective_style,
        explode,
        out,
    );
}

/// Checks a single-string serialized parameter or header (scalar, array, or
/// object) according to its OpenAPI `style` and `explode`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn check_serialized_value(
    raw: &str,
    schema: &serde_json::Value,
    schemas: &Schemas,
    pointer: &str,
    direction: Direction,
    style: &str,
    explode: bool,
    out: &mut Vec<Violation>,
) {
    let mut types = Vec::new();
    declared_types(schema, schemas, 0, &mut types);

    if types.iter().any(|t| t == "array") {
        let items_schema = resolve_items_schema(schema, schemas);
        let parts: Vec<&str> = if raw.is_empty() {
            Vec::new()
        } else {
            match style {
                "label-explode" => raw.split('.').collect(),
                "matrix-explode" => raw
                    .split(';')
                    .map(|seg| seg.split_once('=').map_or(seg, |(_, v)| v))
                    .collect(),
                "spaceDelimited" => raw.split(' ').collect(),
                "pipeDelimited" => raw.split('|').collect(),
                _ => raw.split(',').collect(),
            }
        };
        let value = serde_json::Value::Array(
            parts
                .iter()
                .map(|part| coerce_for_schema(part.trim(), items_schema, schemas))
                .collect(),
        );
        validate_structured(&value, schema, schemas, pointer, direction, out);
        return;
    }

    if types.iter().any(|t| t == "object") {
        let pairs = if explode {
            let sep = match style {
                "label-explode" => '.',
                "matrix-explode" => ';',
                _ => ',',
            };
            raw.split(sep)
                .filter_map(|pair| {
                    let (k, v) = pair.split_once('=')?;
                    Some((k.trim().to_owned(), v.trim().to_owned()))
                })
                .collect()
        } else {
            split_flat_kv(raw, ',')
        };
        let value = decode_object_from_pairs(&pairs, schema, schemas);
        validate_structured(&value, schema, schemas, pointer, direction, out);
        return;
    }

    check_scalar(raw, schema, schemas, pointer, direction, out);
}

fn delimiter_for(style: &str) -> char {
    match style {
        "spaceDelimited" => ' ',
        "pipeDelimited" => '|',
        _ => ',',
    }
}

fn split_flat_kv(raw: &str, sep: char) -> Vec<(String, String)> {
    let parts: Vec<&str> = raw.split(sep).collect();
    parts
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[k, v]| (k.trim().to_owned(), v.trim().to_owned()))
        .collect()
}

fn resolve_schema<'s>(
    schema: &'s serde_json::Value,
    schemas: &'s Schemas,
) -> &'s serde_json::Value {
    let mut current = schema;
    for _ in 0..8 {
        let Some(reference) = current.get("$ref").and_then(serde_json::Value::as_str) else {
            break;
        };
        let Some(target) = crate::dialect::follow(reference, &|name| schemas.get(name)) else {
            break;
        };
        current = target;
    }
    current
}

fn resolve_items_schema<'s>(
    schema: &'s serde_json::Value,
    schemas: &'s Schemas,
) -> Option<&'s serde_json::Value> {
    resolve_schema(schema, schemas).get("items")
}

fn object_property_names(schema: &serde_json::Value, schemas: &Schemas) -> Vec<String> {
    resolve_schema(schema, schemas)
        .get("properties")
        .and_then(serde_json::Value::as_object)
        .map(|props| props.keys().cloned().collect())
        .unwrap_or_default()
}

fn decode_object_from_pairs(
    pairs: &[(String, String)],
    schema: &serde_json::Value,
    schemas: &Schemas,
) -> serde_json::Value {
    let resolved = resolve_schema(schema, schemas);
    let props = resolved
        .get("properties")
        .and_then(serde_json::Value::as_object);
    let mut grouped: std::collections::BTreeMap<&str, Vec<&str>> =
        std::collections::BTreeMap::new();
    for (k, v) in pairs {
        grouped.entry(k.as_str()).or_default().push(v.as_str());
    }
    let mut map = serde_json::Map::new();
    for (key, vals) in grouped {
        let prop_schema = props.and_then(|p| p.get(key));
        let mut prop_types = Vec::new();
        if let Some(ps) = prop_schema {
            declared_types(ps, schemas, 0, &mut prop_types);
        }
        let val = if prop_types.iter().any(|t| t == "array") {
            let item_schema = prop_schema.and_then(|ps| resolve_items_schema(ps, schemas));
            serde_json::Value::Array(
                vals.iter()
                    .map(|raw| coerce_for_schema(raw, item_schema, schemas))
                    .collect(),
            )
        } else {
            coerce_for_schema(vals[0], prop_schema, schemas)
        };
        map.insert(key.to_owned(), val);
    }
    serde_json::Value::Object(map)
}

fn coerce_for_schema(
    raw: &str,
    schema: Option<&serde_json::Value>,
    schemas: &Schemas,
) -> serde_json::Value {
    let Some(schema) = schema else {
        return serde_json::Value::String(raw.to_owned());
    };
    let mut types = Vec::new();
    declared_types(schema, schemas, 0, &mut types);
    for name in &types {
        match name.as_str() {
            "integer" | "number" => {
                if let Some(n) = number(raw) {
                    return n;
                }
            }
            "boolean" => {
                if let Some(b) = boolean(raw) {
                    return b;
                }
            }
            "string" => return serde_json::Value::String(raw.to_owned()),
            _ => {}
        }
    }
    if types.is_empty() {
        if let Some(n) = number(raw) {
            return n;
        }
        if let Some(b) = boolean(raw) {
            return b;
        }
    }
    serde_json::Value::String(raw.to_owned())
}

fn validate_structured(
    value: &serde_json::Value,
    schema: &serde_json::Value,
    schemas: &Schemas,
    pointer: &str,
    direction: Direction,
    out: &mut Vec<Violation>,
) {
    let violations = schemas.validate_as(schema, value, direction);
    out.extend(violations.into_iter().map(|violation| {
        let full_ptr = if violation.pointer.is_empty() || violation.pointer == "/" {
            pointer.to_owned()
        } else {
            format!("{pointer}{}", violation.pointer)
        };
        Violation {
            pointer: full_ptr,
            ..violation
        }
    }));
}

fn validate_candidates(
    candidates: &[serde_json::Value],
    schema: &serde_json::Value,
    schemas: &Schemas,
    pointer: &str,
    direction: Direction,
    out: &mut Vec<Violation>,
) {
    let mut first_errors: Option<Vec<Violation>> = None;
    for candidate in candidates {
        let mut errs = Vec::new();
        validate_structured(candidate, schema, schemas, pointer, direction, &mut errs);
        if errs.is_empty() {
            return;
        }
        first_errors.get_or_insert(errs);
    }
    out.extend(first_errors.unwrap_or_default());
}

/// A query parameter's raw value.
#[must_use]
pub fn query_value(query: Option<&str>, name: &str) -> Option<String> {
    let query = query?;
    for pair in query.split('&') {
        if let Some((key, value)) = pair.split_once('=')
            && percent_decode(key) == name
        {
            return Some(percent_decode(value));
        }
    }
    None
}

/// A cookie's value from a `Cookie` header.
#[must_use]
pub fn cookie_value(header: &str, name: &str) -> Option<String> {
    header.split(';').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key.trim() == name).then(|| value.trim().to_owned())
    })
}

/// The segment substituted for `{name}` given the operation's template.
#[must_use]
pub fn segment_for(template: &str, path: &str, name: &str) -> Option<String> {
    let template: Vec<&str> = template.split('/').filter(|s| !s.is_empty()).collect();
    let actual: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    if template.len() != actual.len() {
        return None;
    }
    template
        .iter()
        .zip(&actual)
        .filter_map(|(expected, got)| suspect_ir::path_captures(expected, got))
        .flatten()
        .find_map(|(parameter, value)| (parameter == name).then(|| percent_decode(value)))
}

/// Checks the text of a parameter or header against its schema.
///
/// Text on the wire has no JSON type of its own: `10` is the number ten
/// for an `integer` schema and the string `"10"` for a `string` one. The
/// text is read as each type the schema declares, and it conforms when one
/// reading does. A schema that declares no type (an `enum`, a composition
/// the type cannot be read from) is tried with every reading the text
/// allows. Text that cannot be read as a declared type is checked as a
/// string, which reports the honest type violation.
///
/// An `array` or `object` schema is not checked: how such a value is
/// serialized into one string depends on the parameter's `style` and
/// `explode`, which this runtime does not decode, and reading the raw text
/// as a string would report a type error for a well-formed value.
pub(crate) fn check_scalar(
    raw: &str,
    schema: &serde_json::Value,
    schemas: &Schemas,
    pointer: &str,
    direction: Direction,
    out: &mut Vec<Violation>,
) {
    let mut types = Vec::new();
    declared_types(schema, schemas, 0, &mut types);
    if types.iter().any(|name| name == "array" || name == "object") {
        return;
    }
    let text = || serde_json::Value::String(raw.to_owned());
    let mut readings: Vec<serde_json::Value> = Vec::new();
    let mut read = |value: Option<serde_json::Value>| {
        if let Some(value) = value
            && !readings.contains(&value)
        {
            readings.push(value);
        }
    };
    if types.is_empty() {
        read(number(raw));
        read(boolean(raw));
        read(Some(text()));
    }
    for name in &types {
        match name.as_str() {
            "integer" | "number" => read(number(raw)),
            "boolean" => read(boolean(raw)),
            "string" => read(Some(text())),
            _ => {}
        }
    }
    if readings.is_empty() {
        readings.push(text());
    }
    let mut reported: Option<Vec<Violation>> = None;
    for value in &readings {
        let violations = schemas.validate_as(schema, value, direction);
        if violations.is_empty() {
            return;
        }
        reported.get_or_insert(violations);
    }
    out.extend(
        reported
            .unwrap_or_default()
            .into_iter()
            .map(|violation| Violation {
                pointer: pointer.to_owned(),
                ..violation
            }),
    );
}

/// The number `raw` spells, when it spells a finite one. `NaN`, `inf` and
/// a magnitude no JSON number holds (`1e999`) are not numbers here.
fn number(raw: &str) -> Option<serde_json::Value> {
    if let Ok(integer) = raw.parse::<i64>() {
        return Some(serde_json::Value::from(integer));
    }
    if let Ok(integer) = raw.parse::<u64>() {
        return Some(serde_json::Value::from(integer));
    }
    let float = raw.parse::<f64>().ok().filter(|float| float.is_finite())?;
    serde_json::Number::from_f64(float).map(serde_json::Value::Number)
}

/// The boolean `raw` spells.
fn boolean(raw: &str) -> Option<serde_json::Value> {
    match raw {
        "true" => Some(serde_json::Value::Bool(true)),
        "false" => Some(serde_json::Value::Bool(false)),
        _ => None,
    }
}

/// Collects the JSON types a schema declares (`null` aside): its `type`,
/// else what its `$ref` target or the members of its `allOf` declare. The
/// depth bound ends a self-referential schema.
fn declared_types(
    schema: &serde_json::Value,
    schemas: &Schemas,
    depth: usize,
    out: &mut Vec<String>,
) {
    const MAX_DEPTH: usize = 8;
    match schema.get("type") {
        Some(serde_json::Value::String(name)) => {
            if name != "null" {
                out.push(name.clone());
            }
            return;
        }
        Some(serde_json::Value::Array(names)) => {
            out.extend(
                names
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .filter(|name| *name != "null")
                    .map(str::to_owned),
            );
            return;
        }
        _ => {}
    }
    if depth >= MAX_DEPTH {
        return;
    }
    if let Some(target) = schema
        .get("$ref")
        .and_then(serde_json::Value::as_str)
        .and_then(|reference| crate::dialect::follow(reference, &|name| schemas.get(name)))
    {
        declared_types(target, schemas, depth + 1, out);
    }
    if out.is_empty()
        && let Some(serde_json::Value::Array(members)) = schema.get("allOf")
    {
        for member in members {
            declared_types(member, schemas, depth + 1, out);
            if !out.is_empty() {
                break;
            }
        }
    }
}

/// Percent-decoding for a URI component (path segment, header): `+` is a
/// literal plus, because form encoding does not apply outside a query
/// string.
#[must_use]
pub fn percent_decode(text: &str) -> String {
    decode(text, false)
}

/// Percent-decoding for a form-encoded query component, where `+` means
/// a space.
#[must_use]
pub fn percent_decode_form(text: &str) -> String {
    decode(text, true)
}

fn decode(text: &str, plus_is_space: bool) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                out.push(byte);
                index += 3;
                continue;
            }
        }
        if bytes[index] == b'+' && plus_is_space {
            out.push(b' ');
        } else {
            out.push(bytes[index]);
        }
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use suspect_ir::{IrOperation, IrParameter, Method, ParamIn};

    fn operation(parameters: Vec<IrParameter>, body_schema: Option<&str>) -> IrOperation {
        IrOperation {
            id: Some("op".to_owned()),
            method: Method::Post,
            path: "/pets".to_owned(),
            parameters,
            body_schema: body_schema.map(str::to_owned),
            ..Default::default()
        }
    }

    fn query(name: &str, schema: serde_json::Value) -> IrParameter {
        IrParameter {
            name: name.to_owned(),
            location: ParamIn::Query,
            required: false,
            schema: Some(schema),
            ..Default::default()
        }
    }

    fn schemas(components: serde_json::Value) -> Schemas {
        let map: std::collections::BTreeMap<String, serde_json::Value> =
            serde_json::from_value(components).unwrap();
        Schemas::from_any_map(map.iter())
    }

    fn violations(
        operation: &IrOperation,
        schemas: &Schemas,
        query: &str,
        body: &str,
    ) -> Vec<Violation> {
        validate_request(
            operation,
            schemas,
            Exchange {
                path: "/pets",
                query: Some(query),
                headers: &[],
                body: body.as_bytes(),
            },
        )
    }

    #[test]
    fn a_parameter_typed_by_reference_is_coerced_to_that_type() {
        let schemas = schemas(serde_json::json!({"Limit": {"type": "integer", "maximum": 50}}));
        let operation = operation(
            vec![query(
                "limit",
                serde_json::json!({"$ref": "#/components/schemas/Limit"}),
            )],
            None,
        );
        assert!(violations(&operation, &schemas, "limit=10", "").is_empty());
        let over = violations(&operation, &schemas, "limit=99", "");
        assert_eq!(over.len(), 1, "{over:?}");
        assert_eq!(over[0].pointer, "/limit");
    }

    /// A parameter or body declared by a reference nothing could follow
    /// cannot be checked, and that is a finding, not a pass.
    #[test]
    fn a_request_part_that_cannot_be_read_is_a_finding() {
        let mut operation = operation(Vec::new(), None);
        operation.unresolved = vec!["#/components/parameters/NoSuchParameter".to_owned()];
        let found = violations(&operation, &schemas(serde_json::json!({})), "", "");
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0]
                .message
                .contains("#/components/parameters/NoSuchParameter"),
            "{}",
            found[0].message
        );
    }

    /// A parameter's type may sit behind a composition or be implied by
    /// its values; the text on the wire is read as whatever the schema can
    /// accept.
    #[test]
    fn a_scalar_is_read_as_the_type_its_schema_accepts() {
        let schemas = schemas(serde_json::json!({
            "Limit": {"type": "integer", "maximum": 50},
            "Filters": {"type": "object", "properties": {"limit": {"type": "integer"}}}
        }));
        let operation = operation(
            vec![
                query(
                    "composed",
                    serde_json::json!({"allOf": [{"$ref": "#/components/schemas/Limit"}]}),
                ),
                query("implied", serde_json::json!({"enum": [1, 2]})),
                query("flag", serde_json::json!({"enum": [true]})),
                query(
                    "nested",
                    serde_json::json!({"$ref": "#/components/schemas/Filters/properties/limit"}),
                ),
                query("ratio", serde_json::json!({"type": ["number", "null"]})),
                query("text", serde_json::json!({"type": "string"})),
            ],
            None,
        );
        assert!(
            violations(
                &operation,
                &schemas,
                "composed=10&implied=2&flag=true&nested=3&ratio=0.5&text=10",
                ""
            )
            .is_empty()
        );
        let wrong = violations(
            &operation,
            &schemas,
            "composed=99&implied=3&flag=false&nested=abc&ratio=NaN&text=10",
            "",
        );
        let pointers: Vec<&str> = wrong.iter().map(|v| v.pointer.as_str()).collect();
        for name in ["/composed", "/implied", "/flag", "/nested", "/ratio"] {
            assert!(pointers.contains(&name), "{name} is a violation: {wrong:?}");
        }
        assert!(!pointers.contains(&"/text"), "{wrong:?}");
    }

    #[test]
    fn a_serialized_array_parameter_is_not_misread_as_a_string() {
        let operation = operation(
            vec![query(
                "ids",
                serde_json::json!({"type": "array", "items": {"type": "integer"}}),
            )],
            None,
        );
        assert!(violations(&operation, &Schemas::default(), "ids=1,2,3", "").is_empty());
    }

    #[test]
    fn a_request_body_may_omit_a_required_read_only_property() {
        let schemas = schemas(serde_json::json!({
            "Pet": {
                "type": "object",
                "required": ["id", "name"],
                "properties": {
                    "id": {"type": "string", "readOnly": true},
                    "name": {"type": "string"}
                }
            }
        }));
        let operation = operation(Vec::new(), Some("Pet"));
        assert!(violations(&operation, &schemas, "", r#"{"name": "rex"}"#).is_empty());
        let missing_name = violations(&operation, &schemas, "", r#"{"id": "p1"}"#);
        assert_eq!(missing_name.len(), 1, "{missing_name:?}");
    }

    #[test]
    fn array_and_object_query_parameters_are_decoded_and_validated() {
        let mut pipe_ids = query(
            "ids",
            serde_json::json!({"type": "array", "items": {"type": "integer"}, "minItems": 2}),
        );
        pipe_ids.style = Some("pipeDelimited".to_owned());
        pipe_ids.explode = Some(false);

        let mut deep_filter = query(
            "filter",
            serde_json::json!({
                "type": "object",
                "required": ["status"],
                "properties": {
                    "status": {"type": "string", "enum": ["open", "closed"]},
                    "limit": {"type": "integer", "minimum": 1}
                }
            }),
        );
        deep_filter.style = Some("deepObject".to_owned());

        let operation = operation(vec![pipe_ids, deep_filter], None);
        assert!(
            violations(
                &operation,
                &Schemas::default(),
                "ids=1|2|3&filter[status]=open&filter[limit]=5",
                ""
            )
            .is_empty()
        );
        let bad = violations(
            &operation,
            &Schemas::default(),
            "ids=1|nope&filter[status]=invalid&filter[limit]=0",
            "",
        );
        assert!(bad.iter().any(|v| v.pointer == "/ids/1"), "{bad:?}");
        assert!(bad.iter().any(|v| v.pointer == "/filter/status"), "{bad:?}");
        assert!(bad.iter().any(|v| v.pointer == "/filter/limit"), "{bad:?}");
    }

    #[test]
    fn required_request_body_and_form_urlencoded_are_enforced() {
        let schemas = schemas(serde_json::json!({
            "Form": {
                "type": "object",
                "required": ["grant_type"],
                "properties": {
                    "grant_type": {"type": "string", "enum": ["client_credentials"]},
                    "ttl": {"type": "integer", "minimum": 1}
                }
            }
        }));
        let mut op = operation(Vec::new(), None);
        op.request_body_required = true;
        op.request_content = vec![suspect_ir::IrMedia {
            media_type: "application/x-www-form-urlencoded".to_owned(),
            schema: Some("Form".to_owned()),
            unresolved: None,
        }];

        // Empty required body fails.
        let missing = validate_request(
            &op,
            &schemas,
            Exchange {
                path: "/pets",
                query: None,
                headers: &[],
                body: &[],
            },
        );
        assert!(
            missing
                .iter()
                .any(|v| v.message.contains("required request body")),
            "{missing:?}"
        );

        // Valid form body passes.
        let headers = vec![(
            "Content-Type".to_owned(),
            "application/x-www-form-urlencoded".to_owned(),
        )];
        let good = validate_request(
            &op,
            &schemas,
            Exchange {
                path: "/pets",
                query: None,
                headers: &headers,
                body: b"grant_type=client_credentials&ttl=60",
            },
        );
        assert!(good.is_empty(), "{good:?}");

        // Invalid form field value fails.
        let bad = validate_request(
            &op,
            &schemas,
            Exchange {
                path: "/pets",
                query: None,
                headers: &headers,
                body: b"grant_type=password&ttl=0",
            },
        );
        assert_eq!(bad.len(), 2, "{bad:?}");
    }
}
