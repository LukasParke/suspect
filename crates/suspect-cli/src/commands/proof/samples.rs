use std::collections::HashSet;

use serde_json::{Value, json};
use suspect_gateway::mock::{SchemaRefs, synth_example};
use suspect_ir::{IrMedia, IrOperation, IrParameter, ParamIn, is_json_media_type, media_essence};
use suspect_journal::Redactor;
use suspect_runtime::Schemas;

use super::{Example, Proof, Revision, Revisions};

const MAX_TRIALS: usize = 64;
const MAX_LENGTH: usize = 2048;

pub(super) fn reduce(mut body: Value, mut keep: impl FnMut(&Value) -> bool) -> Value {
    let mut remaining = MAX_TRIALS;
    while remaining > 0 {
        let smaller = suspect_test::fuzz::json_reductions(&body)
            .take(remaining)
            .find(|candidate| {
                remaining -= 1;
                keep(candidate)
            });
        let Some(next) = smaller else { break };
        body = next;
    }
    body
}

fn resolve<'schema>(mut schema: &'schema Value, schemas: &'schema Schemas) -> &'schema Value {
    for _ in 0..16 {
        let Some(target) = schema["$ref"]
            .as_str()
            .and_then(|reference| reference.strip_prefix("#/components/schemas/"))
            .and_then(|name| schemas.get(name))
        else {
            break;
        };
        schema = target;
    }
    schema
}

fn scalar(schema: &Value) -> Value {
    let mut constraints = json!({});
    for keyword in [
        "type",
        "enum",
        "const",
        "format",
        "pattern",
        "minLength",
        "maxLength",
        "minimum",
        "maximum",
        "exclusiveMinimum",
        "exclusiveMaximum",
        "multipleOf",
    ] {
        if let Some(value) = schema.get(keyword) {
            constraints[keyword] = value.clone();
        }
    }
    if constraints["minLength"]
        .as_u64()
        .is_some_and(|length| length > MAX_LENGTH as u64)
    {
        return Value::Null;
    }
    synth_example(&constraints, &SchemaRefs::new(), 0)
}

fn seed(
    schema: &Value,
    schemas: &Schemas,
    sample: Option<&Value>,
    depth: usize,
    budget: &mut usize,
) -> Option<Value> {
    *budget = budget.checked_sub(1)?;
    if depth > 12 {
        return None;
    }
    let schema = resolve(schema, schemas);
    if let Some(fields) = schema["properties"].as_object() {
        let mut body = json!({});
        for (name, child) in fields {
            if sample.is_some_and(|value| value.get(name).is_none()) {
                continue;
            }
            let required = schema["required"]
                .as_array()
                .is_some_and(|keys| keys.iter().any(|key| key == name));
            if depth >= 4 && !required {
                continue;
            }
            if let Some(value) = seed(
                child,
                schemas,
                sample.and_then(|value| value.get(name)),
                depth + 1,
                budget,
            ) {
                body[name] = value;
            }
        }
        return Some(body);
    }
    if let Some(items) = schema.get("items") {
        let count = sample.and_then(Value::as_array).map_or_else(
            || schema["minItems"].as_u64().unwrap_or(1).min(16) as usize,
            |array| array.len().min(16),
        );
        let mut array = Vec::new();
        for index in 0..count {
            array.push(seed(
                items,
                schemas,
                sample.and_then(|value| value.get(index)),
                depth + 1,
                budget,
            )?);
        }
        return Some(Value::Array(array));
    }
    if let Some(value) = sample
        && let Some(variant) = schema["enum"]
            .as_array()
            .and_then(|variants| variants.iter().find(|variant| *variant == value))
    {
        return Some(variant.clone());
    }
    Some(scalar(schema))
}

pub(super) fn anonymous(sample: &Value, schema: &Value, schemas: &Schemas) -> Option<Value> {
    let mut budget = 512;
    seed(schema, schemas, Some(sample), 0, &mut budget)
}

fn sensitive(name: &str) -> bool {
    name.eq_ignore_ascii_case("cookie")
        || name.eq_ignore_ascii_case("set-cookie")
        || Redactor::new().is_secret_name(name)
}

fn parameter(name: &str, schema: Option<&Value>, schemas: &Schemas) -> String {
    if sensitive(name) {
        return "redacted".to_owned();
    }
    let value = schema
        .map(|schema| scalar(resolve(schema, schemas)))
        .unwrap_or(Value::Null);
    match value {
        Value::String(text) if !text.is_empty() => text,
        Value::String(_) | Value::Null => "1".to_owned(),
        other => other.to_string(),
    }
}

fn encode(text: &str) -> String {
    use std::fmt::Write;

    let mut encoded = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

pub(super) fn request(operation: &IrOperation, schemas: &Schemas) -> Example {
    request_with(operation, schemas, None)
}

fn request_with(
    operation: &IrOperation,
    schemas: &Schemas,
    probe: Option<(&IrParameter, &Value)>,
) -> Example {
    let mut path = operation.path.clone();
    let mut query = Vec::new();
    let mut headers = Vec::new();
    let mut cookies = Vec::new();
    for param in &operation.parameters {
        let name = &param.name;
        let value = match probe {
            Some((target, value)) if std::ptr::eq(param, target) => value
                .as_str()
                .map_or_else(|| value.to_string(), str::to_owned),
            _ if param.required || param.location == ParamIn::Path => {
                parameter(name, param.schema.as_ref(), schemas)
            }
            _ => continue,
        };
        match param.location {
            ParamIn::Path => path = path.replace(&format!("{{{name}}}"), &encode(&value)),
            ParamIn::Query => query.push(format!("{}={}", encode(name), encode(&value))),
            ParamIn::Header => headers.push((name.clone(), value)),
            ParamIn::Cookie => cookies.push(format!("{name}=redacted")),
        }
    }
    if !cookies.is_empty() {
        headers.push(("cookie".to_owned(), cookies.join("; ")));
    }
    Example {
        method: operation.method,
        path,
        query: (!query.is_empty()).then(|| query.join("&")),
        headers,
        status: None,
        body: None,
    }
}

fn changes(source: &Value, target: &Value, current: &Value) -> Vec<Value> {
    let mut values = Vec::new();
    if let Some(variants) = source["enum"].as_array() {
        for value in variants
            .iter()
            .filter(|value| {
                !target["enum"]
                    .as_array()
                    .is_some_and(|choices| choices.contains(value))
            })
            .take(MAX_TRIALS)
        {
            values.push(value.clone());
        }
    }
    for bound in ["minimum", "exclusiveMinimum", "maximum", "exclusiveMaximum"] {
        if let Some(value) = target.get(bound).filter(|value| value.is_number()) {
            values.push(value.clone());
            if let Some(number) = value.as_i64() {
                values.push(Value::from(number.saturating_add(if bound == "minimum" {
                    -1
                } else {
                    1
                })));
            }
        }
    }
    if let Some(max) = target["maxLength"]
        .as_u64()
        .filter(|length| *length < MAX_LENGTH as u64)
    {
        values.push(Value::String("a".repeat(max as usize + 1)));
    }
    if let Some(array) = current.as_array() {
        values.push(json!([]));
        if let Some(max) = target["maxItems"].as_u64().filter(|length| *length < 16)
            && let Some(item) = array.first()
        {
            values.push(Value::Array(vec![item.clone(); max as usize + 1]));
        }
    }
    values.extend([
        Value::Null,
        json!(""),
        json!("x"),
        json!(0),
        json!(1),
        json!(false),
    ]);
    values
}

struct Search<'review> {
    revisions: &'review Revisions,
    source: &'review Revision,
    target: &'review Revision,
    trials: usize,
}

impl Search<'_> {
    fn parameters(&mut self, source: &IrOperation, target: &IrOperation) -> Option<Proof> {
        for param in &source.parameters {
            if sensitive(&param.name) || param.location == ParamIn::Cookie {
                continue;
            }
            let other = target.parameters.iter().find(|candidate| {
                candidate.location == param.location && candidate.name == param.name
            });
            let (Some(before), Some(after)) = (
                param.schema.as_ref(),
                other.and_then(|item| item.schema.as_ref()),
            ) else {
                continue;
            };
            let before = resolve(before, &self.source.schemas);
            let after = resolve(after, &self.target.schemas);
            if before == after {
                continue;
            }
            for value in changes(before, after, &Value::Null) {
                if self.trials == 0 {
                    return None;
                }
                if !value.is_string() && !value.is_number() && !value.is_boolean() {
                    continue;
                }
                self.trials -= 1;
                let mut example = request_with(source, &self.source.schemas, Some((param, &value)));
                if source.request_body_required {
                    let media = suspect_ir::json_media(&source.request_content)?;
                    let schema = self.source.schemas.get(media.schema.as_deref()?)?;
                    example
                        .headers
                        .push(("content-type".to_owned(), media_essence(&media.media_type)));
                    let mut budget = 512;
                    example.body = seed(schema, &self.source.schemas, None, 0, &mut budget);
                }
                if let Some(proof) = self.revisions.search(example) {
                    return Some(proof);
                }
            }
        }
        None
    }

    fn alternative(
        &mut self,
        example: &Example,
        pointer: &str,
        source: &Value,
        target: &Value,
    ) -> Option<Proof> {
        if self.trials == 0 {
            return None;
        }
        let current = example.body.as_ref()?.pointer(pointer)?;
        let source = resolve(source, &self.source.schemas);
        let target = resolve(target, &self.target.schemas);
        if let Some(fields) = current.as_object() {
            for key in fields.keys() {
                if self.trials == 0 {
                    break;
                }
                if target["required"]
                    .as_array()
                    .is_some_and(|keys| keys.iter().any(|name| name == key))
                    && !source["required"]
                        .as_array()
                        .is_some_and(|keys| keys.iter().any(|name| name == key))
                {
                    let mut candidate = example.clone();
                    candidate
                        .body
                        .as_mut()?
                        .pointer_mut(pointer)?
                        .as_object_mut()?
                        .remove(key);
                    self.trials -= 1;
                    if let Some(proof) = self.revisions.search(candidate) {
                        return Some(proof);
                    }
                }
                let token = key.replace('~', "~0").replace('/', "~1");
                if let Some(proof) = self.alternative(
                    example,
                    &format!("{pointer}/{token}"),
                    &source["properties"][key],
                    &target["properties"][key],
                ) {
                    return Some(proof);
                }
            }
        } else if current.is_array()
            && let Some(proof) = self.alternative(
                example,
                &format!("{pointer}/0"),
                &source["items"],
                &target["items"],
            )
        {
            return Some(proof);
        }
        if source != target {
            for value in changes(source, target, current) {
                if self.trials == 0 {
                    break;
                }
                let mut candidate = example.clone();
                *candidate.body.as_mut()?.pointer_mut(pointer)? = value;
                self.trials -= 1;
                if let Some(proof) = self.revisions.search(candidate) {
                    return Some(proof);
                }
            }
        }
        None
    }

    fn bodies(
        &mut self,
        base: &Example,
        offered: &[IrMedia],
        expected: &[IrMedia],
    ) -> Option<Proof> {
        for media in offered
            .iter()
            .filter(|media| is_json_media_type(&media.media_type))
        {
            if self.trials == 0 {
                break;
            }
            let schema = media
                .schema
                .as_ref()
                .and_then(|name| self.source.schemas.get(name))
                .unwrap_or(&Value::Null);
            let content_type = media_essence(&media.media_type);
            let other = expected
                .iter()
                .find(|item| media_essence(&item.media_type) == content_type)
                .and_then(|item| item.schema.as_deref())
                .and_then(|name| self.target.schemas.get(name))
                .unwrap_or(&Value::Null);
            let mut example = base.clone();
            example
                .headers
                .push(("content-type".to_owned(), content_type));
            let mut budget = 512;
            example.body = seed(schema, &self.source.schemas, None, 0, &mut budget);
            self.trials -= 1;
            if let Some(proof) = self
                .revisions
                .search(example.clone())
                .or_else(|| self.alternative(&example, "", schema, other))
            {
                return Some(proof);
            }
        }
        None
    }
}

fn unchanged(source: &Revision, target: &Revision, content: &[IrMedia]) -> bool {
    if source.spec.openapi != target.spec.openapi {
        return false;
    }
    let mut stack: Vec<_> = content
        .iter()
        .filter_map(|media| media.schema.as_ref())
        .collect();
    let mut seen = HashSet::new();
    while let Some(name) = stack.pop() {
        if seen.insert(name) {
            if source.schemas.get(name) != target.schemas.get(name) {
                return false;
            }
            stack.extend(source.spec.schema_edges.get(name).into_iter().flatten());
        }
    }
    true
}

pub(super) fn requests(
    revisions: &Revisions,
    source: &IrOperation,
    target: &IrOperation,
) -> Option<Proof> {
    if source.parameters == target.parameters
        && source.request_body_required == target.request_body_required
        && source.request_content == target.request_content
        && unchanged(&revisions.old, &revisions.new, &source.request_content)
    {
        return None;
    }
    let example = request(source, &revisions.old.schemas);
    if !source.request_body_required
        && let Some(proof) = revisions.search(example.clone())
    {
        return Some(proof);
    }
    let mut search = Search {
        revisions,
        source: &revisions.old,
        target: &revisions.new,
        trials: MAX_TRIALS,
    };
    search
        .bodies(&example, &source.request_content, &target.request_content)
        .or_else(|| search.parameters(source, target))
}

pub(super) fn responses(
    revisions: &Revisions,
    source: &IrOperation,
    target: &IrOperation,
) -> Option<Proof> {
    let mut search = Search {
        revisions,
        source: &revisions.new,
        target: &revisions.old,
        trials: MAX_TRIALS,
    };
    for response in &source.responses {
        let Some(status) = response.status.or_else(|| {
            (200..600)
                .chain(100..200)
                .filter(|status| {
                    source
                        .response_for(*status)
                        .is_some_and(|selected| std::ptr::eq(selected, response))
                })
                .min_by_key(|status| target.response_for(*status).is_some())
        }) else {
            continue;
        };
        let other = target.response_for(status);
        if other == Some(response) && unchanged(search.source, search.target, &response.content) {
            continue;
        }
        let headers = response
            .headers
            .iter()
            .filter(|header| header.required)
            .map(|header| {
                (
                    header.name.clone(),
                    parameter(&header.name, header.schema.as_ref(), &search.source.schemas),
                )
            })
            .collect();
        let example = Example {
            method: source.method,
            path: source.path.clone(),
            query: None,
            headers,
            status: Some(status),
            body: None,
        };
        if response.content.is_empty() || matches!(status, 100..=199 | 204 | 304) {
            if let Some(proof) = revisions.search(example) {
                return Some(proof);
            }
        } else if let Some(proof) = search.bodies(
            &example,
            &response.content,
            other.map_or(&[], |item| item.content.as_slice()),
        ) {
            return Some(proof);
        }
    }
    None
}
