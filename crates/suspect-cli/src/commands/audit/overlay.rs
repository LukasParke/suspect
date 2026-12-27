//! Writes suggested corrections as an OpenAPI Overlay for a person to review.

use std::collections::BTreeMap;

use serde_json::json;
use suspect_overlay::Value;

use super::observe::Inferred;
use super::report::{AuditFinding, AuditReport, Fix};
use super::schema::{LocId, Schemas, Type};

/// More distinct names than this in one object are data, not fields.
const MAX_INFERRED_PROPERTIES: usize = 60;

/// The suggested corrections, or `None` when there are none.
#[must_use]
pub fn suggest(schemas: &Schemas, report: &AuditReport) -> Option<Value> {
    let nullable_keyword = schemas.openapi().starts_with("3.0");
    let mut actions = Vec::new();
    // One action per schema for new fields, so a review reads by schema.
    let mut added: BTreeMap<LocId, Vec<(&AuditFinding, &str, &Inferred)>> = BTreeMap::new();
    for finding in &report.findings {
        let reason = format!("{} {}.", finding.field, finding.message);
        match &finding.fix {
            None => {}
            Some(Fix::AddProperty(owner, name, inferred)) => {
                added
                    .entry(*owner)
                    .or_default()
                    .push((finding, name, inferred));
            }
            Some(Fix::DropRequired(owner, name)) => {
                let Some(required) = schemas
                    .value(*owner)
                    .and_then(|schema| schema.get("required")?.as_array())
                else {
                    continue;
                };
                let Some(index) = required.iter().position(|entry| entry == name) else {
                    continue;
                };
                // Removing by value keeps the action right when `required`
                // is edited by hand or by an earlier action.
                let selector = format!("[?@ == {}]", quoted(&required[index]));
                actions.push(json!({
                    "target": format!("{}.required{selector}", json_path(schemas.pointer(*owner))),
                    "description": reason,
                    "remove": true,
                }));
            }
            Some(Fix::SetTypes(at, types)) => {
                let Some(update) = type_keywords(types, nullable_keyword) else {
                    continue;
                };
                let target = json_path(schemas.pointer(*at));
                // An overlay cannot replace a string with a list, and a
                // format belongs to the type it was written for.
                for keyword in ["type", "format"] {
                    if schemas
                        .value(*at)
                        .is_some_and(|schema| schema.get(keyword).is_some())
                    {
                        actions.push(json!({
                            "target": format!("{target}.{keyword}"),
                            "description": reason,
                            "remove": true,
                        }));
                    }
                }
                actions.push(json!({
                    "target": target,
                    "description": reason,
                    "update": update,
                }));
            }
            Some(Fix::AddValues(at, values)) => {
                let values: Vec<serde_json::Value> = values
                    .iter()
                    .filter_map(|value| serde_json::from_str(value).ok())
                    .collect();
                actions.push(json!({
                    "target": json_path(schemas.pointer(*at)),
                    "description": reason,
                    "update": { "enum": values },
                }));
            }
        }
    }
    for (owner, fields) in added {
        let mut properties = serde_json::Map::new();
        let mut reasons = Vec::new();
        for (finding, name, inferred) in fields {
            properties.insert(name.to_owned(), schema(inferred, nullable_keyword));
            reasons.push(format!("{name}: in {} of {}", finding.count, finding.total));
        }
        actions.push(json!({
            "target": json_path(schemas.pointer(owner)),
            "description": format!(
                "Fields the server sends and the spec does not describe ({}).",
                reasons.join(", ")
            ),
            "update": { "properties": properties },
        }));
    }
    if actions.is_empty() {
        return None;
    }
    let actions: Vec<Value> = actions
        .iter()
        .map(|action| ordered(action, &["target", "description", "remove", "update"]))
        .collect();
    Some(Value::Object(vec![
        ("overlay".into(), Value::Str("1.0.0".into())),
        (
            "info".into(),
            Value::Object(vec![
                (
                    "title".into(),
                    Value::Str("Suggested corrections from recorded traffic".into()),
                ),
                ("version".into(), Value::Str("1.0.0".into())),
            ]),
        ),
        ("actions".into(), Value::Array(actions)),
    ]))
}

/// `value` with the named keys first, in that order.
fn ordered(value: &serde_json::Value, keys: &[&str]) -> Value {
    match value {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(value) => Value::Bool(*value),
        serde_json::Value::Number(number) => number.as_i64().map_or_else(
            || {
                number.as_u64().map_or_else(
                    || Value::Float(number.as_f64().unwrap_or_default()),
                    |value| Value::BigInt(value.to_string().into()),
                )
            },
            Value::Int,
        ),
        serde_json::Value::String(text) => Value::Str(text.as_str().into()),
        serde_json::Value::Array(items) => {
            Value::Array(items.iter().map(|item| ordered(item, &["type"])).collect())
        }
        serde_json::Value::Object(entries) => {
            let first = keys.iter().filter_map(|key| entries.get_key_value(*key));
            let rest = entries
                .iter()
                .filter(|(key, _)| !keys.contains(&key.as_str()));
            Value::Object(
                first
                    .chain(rest)
                    .map(|(key, value)| (key.as_str().into(), ordered(value, &["type"])))
                    .collect(),
            )
        }
    }
}

/// `type`, in the form the document's OpenAPI version has for it. `None`
/// when that version cannot say it.
fn type_keywords(types: &[Type], nullable_keyword: bool) -> Option<serde_json::Value> {
    let named: Vec<&str> = types
        .iter()
        .filter(|ty| !nullable_keyword || **ty != Type::Null)
        .map(|ty| ty.name())
        .collect();
    let mut keywords = match named.as_slice() {
        [] => return None,
        [only] => json!({ "type": only }),
        _ if nullable_keyword => return None,
        several => json!({ "type": several }),
    };
    if nullable_keyword && types.contains(&Type::Null) {
        keywords["nullable"] = json!(true);
    }
    Some(keywords)
}

/// A schema for values of the observed structure.
fn schema(inferred: &Inferred, nullable_keyword: bool) -> serde_json::Value {
    let mut types: Vec<Type> = inferred.types.keys().copied().collect();
    if types.contains(&Type::Number) {
        types.retain(|ty| *ty != Type::Integer);
    }
    let mut schema = type_keywords(&types, nullable_keyword).unwrap_or_else(|| json!({}));
    if !inferred.properties.is_empty() {
        if inferred.properties.len() > MAX_INFERRED_PROPERTIES {
            schema["additionalProperties"] = json!(true);
        } else {
            schema["properties"] = inferred
                .properties
                .iter()
                .map(|(name, value)| (name.clone(), self::schema(value, nullable_keyword)))
                .collect::<serde_json::Map<_, _>>()
                .into();
        }
    }
    if let Some(items) = &inferred.items {
        schema["items"] = self::schema(items, nullable_keyword);
    }
    schema
}

fn quoted(name: &serde_json::Value) -> String {
    let name = name.as_str().unwrap_or_default();
    format!("'{}'", name.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// The JSONPath for a JSON pointer.
fn json_path(pointer: &str) -> String {
    let mut path = "$".to_owned();
    for token in pointer.split('/').skip(1) {
        let token = token.replace("~1", "/").replace("~0", "~");
        let plain = token.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && token.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if plain {
            path.push('.');
            path.push_str(&token);
        } else if token.bytes().all(|b| b.is_ascii_digit()) && !token.is_empty() {
            path.push_str(&format!("[{token}]"));
        } else {
            path.push_str(&format!("[{}]", quoted(&json!(token))));
        }
    }
    path
}
