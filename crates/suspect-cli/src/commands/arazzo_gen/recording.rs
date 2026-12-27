use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use serde_json::{Map, Value, json};
use suspect_arazzo::{ArazzoDoc, rex::Rex};
use suspect_ir::{IrOperation, IrSpec, Method, ParamIn, media_essence, resolve_request};
use suspect_journal::{CassetteEntry, REDACTED, Redactor, key_path, read_cassette, request_key};
use suspect_runtime::request::percent_decode_form;
use suspect_test::{InputMap, Plan, arazzo_gen::ArazzoGenOpts};

const RECORDING: &str = "x-suspect-cassette-v1";

struct Parameter {
    name: String,
    location: ParamIn,
    value: String,
}

struct Request<'spec> {
    operation: &'spec IrOperation,
    path: String,
    parameters: Vec<Parameter>,
    body: Option<(String, Value)>,
}

fn request<'spec>(
    operations: &'spec [IrOperation],
    entry: &CassetteEntry,
) -> Result<Request<'spec>> {
    let redactor = Redactor::default();
    let key = request_key(&redactor.url(&entry.url));
    let path = key_path(&key);
    let operation = resolve_request(operations, &entry.method, path)
        .map_err(anyhow::Error::msg)?
        .context("no matching operation; check the description and recording")?;
    let mut parameters = Vec::new();
    for (segment, actual) in operation.path.split('/').zip(path.split('/')) {
        for (name, actual) in suspect_ir::path_captures(segment, actual).unwrap_or_default() {
            ensure!(
                !redactor.is_secret_name(name) && actual != REDACTED,
                "credential-bearing path cannot be replayed"
            );
            parameters.push(Parameter {
                name: name.to_owned(),
                location: ParamIn::Path,
                value: actual.to_owned(),
            });
        }
    }
    if let Some((_, query)) = key.split_once('?') {
        for pair in query.split('&') {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            let name = percent_decode_form(name);
            if value == REDACTED || redactor.is_secret_name(&name) {
                continue;
            }
            ensure!(
                operation
                    .parameters
                    .iter()
                    .any(|param| param.location == ParamIn::Query && param.name == name),
                "undeclared query parameter; check the recording with `suspect traffic drift`"
            );
            parameters.push(Parameter {
                name,
                location: ParamIn::Query,
                value: percent_decode_form(value),
            });
        }
    }
    let headers = redactor.headers(&entry.request_headers);
    for parameter in &operation.parameters {
        if parameter.location == ParamIn::Header
            && let Some((_, value)) = headers
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(&parameter.name))
            && value != REDACTED
        {
            parameters.push(Parameter {
                name: parameter.name.clone(),
                location: ParamIn::Header,
                value: value.clone(),
            });
        }
    }
    ensure!(
        parameters
            .iter()
            .all(|param| !param.value.contains("{$") && !param.value.contains("${")),
        "recorded parameter contains a runtime expression"
    );
    let body = if entry.request_body.content.is_empty() {
        None
    } else {
        let media_type = headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
            .map(|(_, value)| media_essence(value))
            .unwrap_or_else(|| "application/json".to_owned());
        ensure!(
            suspect_ir::is_json_media_type(&media_type),
            "only JSON request bodies can be imported"
        );
        let media = operation
            .request_content
            .iter()
            .find(|media| media_essence(&media.media_type) == media_type)
            .context("recorded JSON media type is not declared by the operation")?;
        let mut payload: Value = serde_json::from_slice(&entry.request_body.bytes())
            .map_err(|_| anyhow::anyhow!("cannot parse recorded JSON request body"))?;
        ensure!(
            payload.is_object() || payload.is_array(),
            "expected a JSON object or array request body"
        );
        redactor.json_value(&mut payload);
        Some((media.media_type.clone(), payload))
    };
    Ok(Request {
        operation,
        path: path.to_owned(),
        parameters,
        body,
    })
}

fn identifier(name: &str) -> String {
    name.replace(|character: char| !character.is_ascii_alphanumeric(), "_")
}

pub(super) fn generate(spec: &IrSpec, opts: &ArazzoGenOpts, path: &Path) -> Result<Value> {
    let (_, entries) = read_cassette(std::fs::File::open(path)?)?;
    ensure!(!entries.is_empty(), "cassette contains no exchanges");
    let mut properties = Map::new();
    let mut steps = Vec::<Value>::new();
    let mut created = BTreeMap::<String, usize>::new();
    for entry in entries {
        let recorded = request(&spec.operations, &entry)
            .with_context(|| format!("cannot import cassette exchange {}", entry.id))?;
        let operation = recorded.operation;
        let step_id = format!(
            "{}_{}",
            identifier(operation.id.as_deref().unwrap_or(operation.method.as_str())),
            entry.id
        );
        let mut step = suspect_test::arazzo_gen::operation_step(operation, &opts.source_name)
            .context("cannot identify recorded operation")?;
        step.insert("stepId".into(), json!(step_id));
        step.insert(RECORDING.into(), json!(entry.id));
        step.insert(
            "successCriteria".into(),
            json!([{"condition": format!("$statusCode == {}", entry.status)}]),
        );
        let mut parameters = Vec::new();
        for (index, parameter) in recorded.parameters.iter().enumerate() {
            let value = if parameter.location == ParamIn::Path
                && operation
                    .path
                    .ends_with(&format!("/{{{}}}", parameter.name))
                && let Some(&producer_index) = created.get(&recorded.path)
            {
                let producer = &mut steps[producer_index];
                if producer.get("outputs").is_none() {
                    producer["outputs"] = json!({"id": "$response.body#/id"});
                    producer["successCriteria"]
                        .as_array_mut()
                        .context("missing recorded criteria")?
                        .push(json!({"condition": "$response.body#/id != null"}));
                }
                format!(
                    "$steps.{}.outputs.id",
                    producer["stepId"].as_str().unwrap_or_default()
                )
            } else {
                let key = format!("{step_id}_{}_{}", identifier(&parameter.name), index + 1);
                properties.insert(key.clone(), json!({"type": "string"}));
                format!("$inputs.{key}")
            };
            parameters
                .push(json!({"name": parameter.name, "in": parameter.location, "value": value}));
        }
        if !parameters.is_empty() {
            step.insert("parameters".into(), Value::Array(parameters));
        }
        if let Some((media_type, payload)) = recorded.body {
            let key = format!("{step_id}_body");
            properties.insert(
                key.clone(),
                json!({"type": if payload.is_array() { "array" } else { "object" }}),
            );
            step.insert(
                "requestBody".into(),
                json!({"contentType": media_type, "payload": format!("$inputs.{key}")}),
            );
        }
        if operation.method == Method::Post
            && (200..300).contains(&entry.status)
            && let Ok(response) = serde_json::from_slice::<Value>(&entry.response_body.bytes())
            && let Some(id) = response
                .get("id")
                .filter(|id| id.is_string() || id.is_number())
        {
            let id = id
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| id.to_string());
            if !id.is_empty() && id != REDACTED && !id.contains('/') {
                created.insert(
                    format!("{}/{id}", recorded.path.trim_end_matches('/')),
                    steps.len(),
                );
            }
        }
        steps.push(Value::Object(step));
    }
    let mut workflow = json!({
        "workflowId": "recorded",
        "summary": "Verify the recorded sequence of API operations",
        "steps": steps,
    });
    if !properties.is_empty() {
        workflow["inputs"] = json!({
            "type": "object",
            "required": properties.keys().collect::<Vec<_>>(),
            "properties": properties,
        });
    }
    Ok(json!({
        "arazzo": "1.0.1",
        "info": {
            "title": opts.title.clone().unwrap_or_else(|| format!("{} recorded workflow", spec.title)),
            "version": if spec.version.is_empty() { "1.0.0" } else { &spec.version },
        },
        "sourceDescriptions": [{"name": opts.source_name, "url": opts.source_url, "type": "openapi"}],
        "workflows": [workflow],
    }))
}

pub(crate) fn bind_recording(
    doc: &suspect_low::LowDoc,
    plan: &mut Plan,
    inputs: &InputMap,
    entries: Option<&[CassetteEntry]>,
) -> Result<bool> {
    let document = ArazzoDoc::new(doc);
    let mut uses_recording = false;
    for workflow in &mut plan.workflows {
        let Some(source) = document
            .workflows()
            .iter()
            .find(|source| source.workflow_id == workflow.workflow_id)
        else {
            continue;
        };
        let bindings: BTreeMap<_, _> = source
            .steps()
            .iter()
            .filter_map(|step| step.node().get(RECORDING).map(|node| (step.step_id, node)))
            .collect();
        for step in &workflow.steps {
            let Some(marker) = bindings.get(step.step_id.as_str()) else {
                continue;
            };
            uses_recording = true;
            let index = marker
                .as_i64()
                .and_then(|id| usize::try_from(id).ok())
                .and_then(|id| id.checked_sub(1))
                .context("invalid cassette exchange id")?;
            let recorded = if let Some(entries) = entries {
                let entry = entries
                    .get(index)
                    .with_context(|| format!("missing cassette exchange {}", index + 1))?;
                let (_, operations) = step
                    .contract
                    .and_then(|contract| plan.spec_operations.get(contract))
                    .context("recorded step has no OpenAPI description")?;
                let recorded = request(operations, entry)
                    .with_context(|| format!("cannot bind cassette exchange {}", entry.id))?;
                ensure!(
                    recorded.operation.path == step.operation.path
                        && recorded.operation.method == step.operation.method,
                    "cassette exchange {} no longer matches step {}",
                    entry.id,
                    step.step_id
                );
                Some(recorded)
            } else {
                None
            };
            let mut bind = |expression: &Rex, value: Option<Value>| -> Result<()> {
                if let Rex::Inputs { key } = expression
                    && !inputs.contains_key(key)
                    && !workflow.inputs.contains_key(key)
                    && !workflow.input_defaults.contains_key(key)
                {
                    let value = value.with_context(|| format!("step {} needs --input {key}=VALUE, --inputs-file or the matching --cassette", step.step_id))?;
                    workflow.input_defaults.insert(key.clone(), value);
                }
                Ok(())
            };
            for (index, param) in step.parameters.iter().enumerate() {
                let value = recorded
                    .as_ref()
                    .and_then(|request| request.parameters.get(index))
                    .filter(|source| source.location == param.location && source.name == param.name)
                    .map(|source| Value::String(source.value.clone()));
                bind(&param.value, value)?;
            }
            if let Some(body) = &step.request_body {
                let value = recorded
                    .and_then(|request| request.body)
                    .filter(|(media, _)| Some(media) == step.request_content_type.as_ref())
                    .map(|(_, payload)| payload);
                bind(body, value)?;
            }
        }
    }
    Ok(uses_recording)
}
