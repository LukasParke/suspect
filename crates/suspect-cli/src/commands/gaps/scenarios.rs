use serde_json::{Value, json};
use suspect_ir::contract::{Operation, ParameterLocation, SecuritySchemeKind, SecurityUse};
use suspect_ir::{
    IrMedia, IrOperation, IrParameter, IrSpec, Method, OpSelector, ParamIn, is_json_media_type,
    media_essence,
};
use suspect_journal::{REDACTED, Redactor, key_path};
use suspect_runtime::request::{cookie_value, query_value, segment_for};
use suspect_runtime::{Direction, Schemas};
use suspect_test::arazzo_gen::{id_pointer_for_response, standalone_step};

use super::Observation;

pub(super) enum Scenario<'spec> {
    Operation(bool),
    Response(String, bool),
    Request(Probe<'spec>, bool),
    Auth(String, bool),
}

impl Scenario<'_> {
    pub(super) fn covered(&self) -> bool {
        match self {
            Self::Operation(hit)
            | Self::Response(_, hit)
            | Self::Request(_, hit)
            | Self::Auth(_, hit) => *hit,
        }
    }

    pub(super) fn description(&self) -> String {
        match self {
            Self::Operation(_) => "Exercise operation".to_owned(),
            Self::Response(status, _) => format!("Observe a conforming {status} response"),
            Self::Request(probe, _) => probe.description.clone(),
            Self::Auth(description, _) => description.clone(),
        }
    }

    pub(super) fn steps(
        &self,
        spec: &IrSpec,
        base: &Value,
        operation: &IrOperation,
        schemas: &Schemas,
    ) -> Option<Vec<Value>> {
        let mut step = self.target(base, operation, schemas)?;
        if !matches!(
            operation.method,
            Method::Put | Method::Patch | Method::Delete
        ) {
            return Some(vec![step]);
        }
        let (collection, segment) = operation.path.rsplit_once('/')?;
        let name = segment.strip_prefix('{')?.strip_suffix('}')?;
        if collection.contains('{')
            || matches!(self, Self::Request(Probe {
            input: Input::Parameter(parameter), expected: Some(_), ..
        }, _) if parameter.location == ParamIn::Path)
        {
            return None;
        }
        let create = spec.operation(OpSelector::MethodPath(Method::Post, collection))?;
        let pointer = id_pointer_for_response(spec, create)?;
        let mut setup = Self::Operation(false).target(
            &standalone_step(spec, create, "api")?,
            create,
            schemas,
        )?;
        setup["stepId"] = json!("setup");
        setup["outputs"] = json!({"id": format!("$response.body#{pointer}")});
        setup["successCriteria"].as_array_mut()?.push(json!({
            "condition": format!("$response.body#{pointer} != null")
        }));
        let parameter = step["parameters"]
            .as_array_mut()?
            .iter_mut()
            .find(|entry| entry["in"] == "path" && entry["name"] == name)?;
        parameter["value"] = json!("$steps.setup.outputs.id");
        Some(vec![setup, step])
    }

    fn target(&self, base: &Value, operation: &IrOperation, schemas: &Schemas) -> Option<Value> {
        let mut step = base.clone();
        let success = operation
            .responses
            .iter()
            .find_map(|response| response.status.filter(|status| (200..300).contains(status)));
        let has_success = success.is_some()
            || operation
                .responses
                .iter()
                .any(|response| response.range == Some(2));
        if !has_success || !operation.unresolved.is_empty() {
            return None;
        }
        let rejection = operation
            .responses
            .iter()
            .filter_map(|response| response.status)
            .find(|status| matches!(status, 400 | 422));
        let mut omit_body = false;
        match self {
            Self::Auth(..) => return None,
            Self::Response(status, _) if status == "2XX" && success.is_none() => {}
            Self::Response(status, _)
                if operation.request_body_required && Some(status.parse().ok()?) == rejection =>
            {
                step.as_object_mut()?.remove("requestBody")?;
                step["successCriteria"] =
                    json!([{"condition": format!("$statusCode == {status}")}]);
                step["description"] = json!("Reject a missing required request body.");
                omit_body = true;
            }
            Self::Response(status, _) if Some(status.parse().ok()?) == success => {}
            Self::Response(..) => return None,
            Self::Operation(_) => {}
            Self::Request(probe, _) => probe.apply(&mut step)?,
        }
        if let Some(parameters) = step["parameters"].as_array() {
            for parameter in parameters {
                let name = parameter["name"].as_str()?;
                if Redactor::new().is_secret_name(name) {
                    return None;
                }
                let binding = operation.parameters.iter().find(|binding| {
                    binding.name == name && parameter["in"] == location(binding.location)
                })?;
                if let Some(schema) = &binding.schema
                    && !schemas
                        .validate_as(schema, &parameter["value"], Direction::Request)
                        .is_empty()
                {
                    return None;
                }
            }
        }
        if let Some(body) = step.get("requestBody") {
            let media = suspect_ir::json_media(&operation.request_content)?;
            let schema = schemas.get(media.schema.as_ref()?)?;
            let payload = body.get("payload")?;
            if !schemas
                .validate_as(schema, payload, Direction::Request)
                .is_empty()
            {
                return None;
            }
            let mut sanitized = payload.clone();
            Redactor::new().json_value(&mut sanitized);
            if sanitized != *payload {
                return None;
            }
            step["requestBody"]["contentType"] = json!(media.media_type);
        } else if operation.request_body_required && !omit_body {
            return None;
        }
        Some(step)
    }
}

#[derive(Clone, Copy)]
enum Input<'spec> {
    Parameter(&'spec IrParameter),
    Json(&'spec IrMedia, Option<&'spec str>),
}

fn location(parameter: ParamIn) -> &'static str {
    match parameter {
        ParamIn::Header => "header",
        ParamIn::Path => "path",
        ParamIn::Query => "query",
        ParamIn::Cookie => "cookie",
    }
}

impl Input<'_> {
    fn label(self) -> String {
        match self {
            Self::Parameter(parameter) => format!(
                "{} parameter {}",
                location(parameter.location),
                parameter.name
            ),
            Self::Json(media, None) => format!("{} body", media.media_type),
            Self::Json(media, Some(name)) => format!("{} body field {name}", media.media_type),
        }
    }

    fn matches(self, observation: &Observation<'_>, path: &str, expected: Option<&Value>) -> bool {
        match self {
            Self::Parameter(parameter) => {
                let name = &parameter.name;
                let value = match parameter.location {
                    ParamIn::Header => observation.header(name).map(str::to_owned),
                    ParamIn::Query => query_value(observation.query(), name),
                    ParamIn::Cookie => observation
                        .header("cookie")
                        .and_then(|header| cookie_value(header, name)),
                    ParamIn::Path => segment_for(path, key_path(&observation.target), name),
                };
                value.is_some_and(|value| {
                    value != REDACTED
                        && expected.is_none_or(|expected| {
                            expected.as_str().map_or_else(
                                || {
                                    serde_json::from_str::<Value>(&value).as_ref().ok()
                                        == Some(expected)
                                },
                                |text| text == value,
                            )
                        })
                })
            }
            Self::Json(media, field) => {
                if !observation
                    .header("content-type")
                    .is_some_and(|header| media_essence(header) == media_essence(&media.media_type))
                {
                    return false;
                }
                let value = observation.body.as_ref().and_then(|body| match field {
                    Some(name) => body.get(name),
                    None => Some(body),
                });
                value.is_some_and(|value| {
                    value != REDACTED && expected.is_none_or(|expected| expected == value)
                })
            }
        }
    }
}

pub(super) struct Probe<'spec> {
    input: Input<'spec>,
    description: String,
    expected: Option<&'spec Value>,
}

impl Probe<'_> {
    fn apply(&self, step: &mut Value) -> Option<()> {
        match self.input {
            Input::Parameter(parameter) => {
                let value = self.expected.cloned().unwrap_or_else(|| {
                    suspect_ir::faker::value(
                        parameter.schema.as_ref().unwrap_or(&Value::Null),
                        &parameter.name,
                    )
                });
                let binding = json!({"name": parameter.name, "in": location(parameter.location), "value": value});
                if step.get("parameters").is_none() {
                    step["parameters"] = json!([]);
                }
                let parameters = step["parameters"].as_array_mut()?;
                if let Some(existing) = parameters.iter_mut().find(|existing| {
                    existing["name"] == parameter.name && existing["in"] == binding["in"]
                }) {
                    *existing = binding;
                } else {
                    parameters.push(binding);
                }
            }
            Input::Json(media, field) => {
                let body = step.get_mut("requestBody")?;
                if body["contentType"] != media.media_type {
                    return None;
                }
                let payload = body.get_mut("payload")?;
                let target = match field {
                    None => payload,
                    Some(name) => payload.get_mut(name)?,
                };
                if let Some(expected) = self.expected {
                    *target = expected.clone();
                }
            }
        }
        Some(())
    }
}

fn resolve<'spec>(spec: &'spec IrSpec, schema: &'spec Value) -> &'spec Value {
    schema
        .get("$ref")
        .and_then(Value::as_str)
        .and_then(|reference| reference.strip_prefix("#/components/schemas/"))
        .and_then(|name| spec.schema(name))
        .map_or(schema, |resolved| &resolved.json)
}

pub(super) fn collect<'spec>(
    spec: &'spec IrSpec,
    operation: &'spec IrOperation,
    declaration: Operation<'_>,
    observations: &[Observation<'_>],
) -> Vec<Scenario<'spec>> {
    let mut scenarios = Vec::new();
    let mut probe = |input: Input<'spec>, schema: &'spec Value| {
        let schema = resolve(spec, schema);
        let mut add = |suffix: &str, expected: Option<&'spec Value>| {
            let covered = observations.iter().any(|observation| {
                observation.success() && input.matches(observation, &operation.path, expected)
            });
            scenarios.push(Scenario::Request(
                Probe {
                    input,
                    description: format!("Accept {}{suffix}", input.label()),
                    expected,
                },
                covered,
            ));
        };
        add("", None);
        if let Some(values) = schema["enum"].as_array() {
            for (index, value) in values.iter().enumerate() {
                add(&format!(" at enum[{index}]"), Some(value));
            }
        } else {
            for keyword in ["minimum", "maximum"] {
                if let Some(bound) = schema.get(keyword).filter(|bound| bound.is_number()) {
                    add(&format!(" at {keyword}"), Some(bound));
                }
            }
        }
    };
    for parameter in &operation.parameters {
        probe(
            Input::Parameter(parameter),
            parameter.schema.as_ref().unwrap_or(&Value::Null),
        );
    }
    for media in &operation.request_content {
        if !is_json_media_type(&media.media_type) {
            continue;
        }
        let schema = media
            .schema
            .as_deref()
            .and_then(|name| spec.schema(name))
            .map_or(&Value::Null, |schema| resolve(spec, &schema.json));
        probe(Input::Json(media, None), schema);
        if let Some(properties) = schema["properties"].as_object() {
            for (name, property) in properties {
                if property["readOnly"] != true {
                    probe(Input::Json(media, Some(name)), property);
                }
            }
        }
    }
    let alternatives = declaration.effective_security();
    let credentials = alternatives
        .iter()
        .filter(|alternative| !alternative.is_anonymous())
        .map(|alternative| alternative.requirements())
        .collect::<Vec<_>>();
    if !credentials.is_empty() {
        let mut covered = vec![false; credentials.len()];
        for observation in observations
            .iter()
            .filter(|observation| observation.success())
        {
            let mut applicable = credentials.iter().enumerate().filter(|(_, requirements)| {
                !requirements.is_empty()
                    && requirements
                        .iter()
                        .all(|scheme| present(observation, scheme) == Some(true))
            });
            if let Some((index, _)) = applicable.next()
                && applicable.next().is_none()
            {
                covered[index] = true;
            }
        }
        for (requirements, accepted) in credentials.iter().zip(covered) {
            let names = requirements
                .iter()
                .map(SecurityUse::name)
                .collect::<Vec<_>>()
                .join(" + ");
            scenarios.push(Scenario::Auth(
                format!("Accept credentials for {names}"),
                accepted,
            ));
        }
        let anonymous = alternatives
            .iter()
            .any(|alternative| alternative.is_anonymous());
        if anonymous
            || operation.response_for(401).is_some()
            || operation.response_for(403).is_some()
        {
            let observed = observations.iter().any(|observation| {
                let status_matches = if anonymous {
                    observation.success()
                } else {
                    matches!(observation.entry.status, 401 | 403)
                };
                status_matches
                    && observation.valid_request
                    && credentials
                        .iter()
                        .flatten()
                        .all(|scheme| present(observation, scheme) == Some(false))
            });
            let action = if anonymous { "Accept" } else { "Reject" };
            scenarios.push(Scenario::Auth(
                format!("{action} anonymous request"),
                observed,
            ));
        }
    }
    scenarios
}

fn present(observation: &Observation<'_>, requirement: &SecurityUse<'_>) -> Option<bool> {
    let scheme = requirement.scheme()?;
    match scheme.kind()? {
        SecuritySchemeKind::ApiKey => {
            let name = scheme.parameter_name()?;
            Some(match scheme.parameter_location()? {
                ParameterLocation::Header => observation
                    .header(name)
                    .is_some_and(|value| !value.is_empty()),
                ParameterLocation::Query => {
                    query_value(observation.query(), name).is_some_and(|value| !value.is_empty())
                }
                ParameterLocation::Cookie => {
                    let header = observation.header("cookie").unwrap_or_default();
                    if header == REDACTED {
                        return None;
                    }
                    cookie_value(header, name).is_some_and(|value| !value.is_empty())
                }
                _ => return None,
            })
        }
        SecuritySchemeKind::MutualTls => None,
        _ => Some(
            observation
                .header("authorization")
                .is_some_and(|value| !value.is_empty()),
        ),
    }
}
