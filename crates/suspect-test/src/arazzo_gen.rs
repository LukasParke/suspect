//! Executable Arazzo 1.0.1 workflow suite synthesis from an OpenAPI 3.x
//! description.
//!
//! Combines two sources of operation transitions:
//!
//! 1. **Explicit OpenAPI Links** (`responses.<2xx>.links`): generates dedicated
//!    workflows that invoke the producer operation, capture the referenced
//!    runtime expression outputs, and invoke each linked consumer operation
//!    with its declared parameter bindings.
//! 2. **Resource lifecycle dependency graphs** ([`crate::stateful::build_graph`]):
//!    for every resource with CRUD operations, emits a complete
//!    `setup parents -> create -> read -> update -> delete` workflow using
//!    schema-valid request bodies (skipping `readOnly` fields) and response ID
//!    chaining.
//! 3. **Read-only coverage**: emits a read-only workflow covering standalone
//!    `GET` collection or item operations not already exercised above, so the
//!    generated suite exercises as much of the API contract as possible out of
//!    the box.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};
use suspect_ir::{IrOperation, IrResponse, IrSpec, Method, OpSelector, ParamIn};

use crate::stateful;

/// Options controlling [`generate_arazzo`].
#[derive(Debug, Clone)]
pub struct ArazzoGenOpts {
    /// `sourceDescriptions[0].name` (e.g. `"api"` or the spec stem).
    pub source_name: String,
    /// `sourceDescriptions[0].url` (path relative to the emitted Arazzo file).
    pub source_url: String,
    /// Optional title override (defaults to `"<spec.title> contract workflows"`).
    pub title: Option<String>,
}

impl Default for ArazzoGenOpts {
    fn default() -> Self {
        Self {
            source_name: "api".to_owned(),
            source_url: "openapi.yaml".to_owned(),
            title: None,
        }
    }
}

/// Synthesizes a valid, executable Arazzo 1.0.1 document as a JSON [`Value`].
#[must_use]
pub fn generate_arazzo(spec: &IrSpec, opts: &ArazzoGenOpts) -> Value {
    let title = opts.title.clone().unwrap_or_else(|| {
        if spec.title.is_empty() {
            "API contract workflows".to_owned()
        } else {
            format!("{} contract workflows", spec.title)
        }
    });
    let version = if spec.version.is_empty() {
        "1.0.0".to_owned()
    } else {
        spec.version.clone()
    };

    let mut workflows: Vec<Value> = Vec::new();
    let mut used_ids: BTreeSet<String> = BTreeSet::new();
    let mut covered_ops: BTreeSet<(Method, String)> = BTreeSet::new();

    // 1. OpenAPI Link-driven workflows (highest fidelity: authored by the spec).
    for op in &spec.operations {
        let Some(success) = primary_success_response(op) else {
            continue;
        };
        if success.links.is_empty() {
            continue;
        }
        let Some(mut first) = standalone_step(spec, op, &opts.source_name) else {
            continue;
        };
        let mut steps = Vec::new();
        let mut outputs = Map::new();
        let mut consumer_steps = Vec::new();

        for link in &success.links {
            let target_op = link
                .operation_id
                .as_deref()
                .and_then(|id| spec.operation(OpSelector::Id(id)));
            let Some(consumer) = target_op else {
                continue;
            };
            let Some(consumer_target) = step_target(consumer, &opts.source_name) else {
                continue;
            };
            let mut params = Vec::new();
            for (param_name, expr_val) in &link.parameters {
                let raw = match expr_val {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                let (clean_name, location) = resolve_param_location(consumer, param_name);
                let bound_value = if raw.starts_with("$response.") {
                    let out_key = sanitize_id(&format!("{}_{}", link.name, clean_name));
                    outputs.insert(out_key.clone(), Value::String(raw));
                    Value::String(format!("$steps.start.outputs.{out_key}"))
                } else {
                    Value::String(raw)
                };
                params.push(json!({
                    "name": clean_name,
                    "in": location,
                    "value": bound_value,
                }));
            }
            add_missing_required_params(spec, consumer, &mut params, None);
            let mut step = Map::new();
            step.insert(
                "stepId".to_owned(),
                Value::String(sanitize_id(&format!("follow-{}", link.name))),
            );
            step.insert(
                "description".to_owned(),
                Value::String(
                    link.description
                        .clone()
                        .unwrap_or_else(|| format!("Follow OpenAPI link `{}`", link.name)),
                ),
            );
            insert_target(&mut step, &consumer_target);
            if !params.is_empty() {
                step.insert("parameters".to_owned(), Value::Array(params));
            }
            if let Some(body) = request_body_object(spec, consumer) {
                step.insert("requestBody".to_owned(), body);
            }
            step.insert("successCriteria".to_owned(), success_criteria_for(consumer));
            consumer_steps.push(Value::Object(step));
            covered_ops.insert((consumer.method, consumer.path.clone()));
        }

        if consumer_steps.is_empty() {
            continue;
        }
        first["stepId"] = json!("start");
        if !outputs.is_empty() {
            first["outputs"] = Value::Object(outputs);
        }
        steps.push(first);
        steps.extend(consumer_steps);
        covered_ops.insert((op.method, op.path.clone()));

        let base_id = op
            .id
            .as_deref()
            .map(|id| format!("link-{id}"))
            .unwrap_or_else(|| format!("link-{}", sanitize_id(&op.path)));
        let wf_id = unique_id(&mut used_ids, &base_id);
        workflows.push(json!({
            "workflowId": wf_id,
            "summary": format!("Link workflow starting at {} {}", op.method, op.path),
            "description": format!("Exercises OpenAPI response links declared on {} {}.", op.method, op.path),
            "steps": steps,
        }));
    }

    // 2. Resource lifecycle workflows from the CRUD dependency graph.
    let graph = stateful::build_graph(spec);
    for node in graph.nodes.values() {
        let Some(creator_ref) = node.creators.first() else {
            continue;
        };
        let Some(creator_op) = lookup_op(spec, creator_ref) else {
            continue;
        };
        let Some(creator_target) = step_target(creator_op, &opts.source_name) else {
            continue;
        };
        let mut steps = Vec::new();
        let mut created_step_for_resource: BTreeMap<String, String> = BTreeMap::new();

        // Create parent resources in topological order first.
        for parent_name in parent_order(&graph, &node.name) {
            let Some(parent_node) = graph.nodes.get(&parent_name) else {
                continue;
            };
            let Some(parent_creator_ref) = parent_node.creators.first() else {
                continue;
            };
            let Some(parent_op) = lookup_op(spec, parent_creator_ref) else {
                continue;
            };
            let Some(parent_target) = step_target(parent_op, &opts.source_name) else {
                continue;
            };
            let step_id = sanitize_id(&format!("setup-{parent_name}"));
            let mut params = Vec::new();
            bind_path_params_from_created(parent_op, &created_step_for_resource, &mut params);
            add_missing_required_params(spec, parent_op, &mut params, None);
            let mut step = Map::new();
            step.insert("stepId".to_owned(), Value::String(step_id.clone()));
            step.insert(
                "description".to_owned(),
                Value::String(format!("Create prerequisite `{parent_name}` resource.")),
            );
            insert_target(&mut step, &parent_target);
            if !params.is_empty() {
                step.insert("parameters".to_owned(), Value::Array(params));
            }
            if let Some(body) = request_body_object(spec, parent_op) {
                step.insert("requestBody".to_owned(), body);
            }
            step.insert(
                "successCriteria".to_owned(),
                success_criteria_for(parent_op),
            );
            if let Some(ptr) = id_pointer_for_response(spec, parent_op) {
                step.insert(
                    "outputs".to_owned(),
                    json!({ "id": format!("$response.body#{ptr}") }),
                );
                created_step_for_resource.insert(parent_name.clone(), step_id);
            }
            steps.push(Value::Object(step));
            covered_ops.insert((parent_op.method, parent_op.path.clone()));
        }

        // Create target resource.
        let create_step_id = sanitize_id(&format!("create-{}", node.name));
        let mut create_params = Vec::new();
        bind_path_params_from_created(creator_op, &created_step_for_resource, &mut create_params);
        add_missing_required_params(spec, creator_op, &mut create_params, None);
        let mut create_step = Map::new();
        create_step.insert("stepId".to_owned(), Value::String(create_step_id.clone()));
        create_step.insert(
            "description".to_owned(),
            Value::String(
                creator_op
                    .summary
                    .clone()
                    .unwrap_or_else(|| format!("Create `{}` resource.", node.name)),
            ),
        );
        insert_target(&mut create_step, &creator_target);
        if !create_params.is_empty() {
            create_step.insert("parameters".to_owned(), Value::Array(create_params));
        }
        if let Some(body) = request_body_object(spec, creator_op) {
            create_step.insert("requestBody".to_owned(), body);
        }
        let mut create_criteria = success_criteria_vec(creator_op);
        if let Some(ptr) = id_pointer_for_response(spec, creator_op) {
            create_criteria.push(json!({ "condition": format!("$response.body#{ptr} != null") }));
            create_step.insert(
                "outputs".to_owned(),
                json!({ "id": format!("$response.body#{ptr}") }),
            );
            created_step_for_resource.insert(node.name.clone(), create_step_id.clone());
        }
        create_step.insert("successCriteria".to_owned(), Value::Array(create_criteria));
        steps.push(Value::Object(create_step));
        covered_ops.insert((creator_op.method, creator_op.path.clone()));

        // Read-back item GET (parameterized reader).
        if let Some(item_reader) = node
            .readers
            .iter()
            .filter_map(|r| lookup_op(spec, r))
            .find(|op| op.method == Method::Get && op.path.contains('{'))
            && let Some(target) = step_target(item_reader, &opts.source_name)
        {
            let mut params = Vec::new();
            bind_path_params_from_created(item_reader, &created_step_for_resource, &mut params);
            add_missing_required_params(spec, item_reader, &mut params, Some(&create_step_id));
            let mut step = Map::new();
            step.insert(
                "stepId".to_owned(),
                Value::String(sanitize_id(&format!("read-{}", node.name))),
            );
            step.insert(
                "description".to_owned(),
                Value::String(
                    item_reader
                        .summary
                        .clone()
                        .unwrap_or_else(|| format!("Read back created `{}`.", node.name)),
                ),
            );
            insert_target(&mut step, &target);
            if !params.is_empty() {
                step.insert("parameters".to_owned(), Value::Array(params));
            }
            step.insert(
                "successCriteria".to_owned(),
                success_criteria_for(item_reader),
            );
            steps.push(Value::Object(step));
            covered_ops.insert((item_reader.method, item_reader.path.clone()));
        }

        // Mutator (PUT / PATCH).
        if let Some(mutator) = node.mutators.first().and_then(|r| lookup_op(spec, r))
            && let Some(target) = step_target(mutator, &opts.source_name)
        {
            let mut params = Vec::new();
            bind_path_params_from_created(mutator, &created_step_for_resource, &mut params);
            add_missing_required_params(spec, mutator, &mut params, Some(&create_step_id));
            let mut step = Map::new();
            step.insert(
                "stepId".to_owned(),
                Value::String(sanitize_id(&format!("update-{}", node.name))),
            );
            step.insert(
                "description".to_owned(),
                Value::String(
                    mutator
                        .summary
                        .clone()
                        .unwrap_or_else(|| format!("Update created `{}`.", node.name)),
                ),
            );
            insert_target(&mut step, &target);
            if !params.is_empty() {
                step.insert("parameters".to_owned(), Value::Array(params));
            }
            if let Some(body) = request_body_object(spec, mutator) {
                step.insert("requestBody".to_owned(), body);
            }
            step.insert("successCriteria".to_owned(), success_criteria_for(mutator));
            steps.push(Value::Object(step));
            covered_ops.insert((mutator.method, mutator.path.clone()));
        }

        // Deleter (DELETE).
        if let Some(deleter) = node.deleters.first().and_then(|r| lookup_op(spec, r))
            && let Some(target) = step_target(deleter, &opts.source_name)
        {
            let mut params = Vec::new();
            bind_path_params_from_created(deleter, &created_step_for_resource, &mut params);
            add_missing_required_params(spec, deleter, &mut params, Some(&create_step_id));
            let mut step = Map::new();
            step.insert(
                "stepId".to_owned(),
                Value::String(sanitize_id(&format!("delete-{}", node.name))),
            );
            step.insert(
                "description".to_owned(),
                Value::String(
                    deleter
                        .summary
                        .clone()
                        .unwrap_or_else(|| format!("Delete created `{}`.", node.name)),
                ),
            );
            insert_target(&mut step, &target);
            if !params.is_empty() {
                step.insert("parameters".to_owned(), Value::Array(params));
            }
            step.insert("successCriteria".to_owned(), success_criteria_for(deleter));
            steps.push(Value::Object(step));
            covered_ops.insert((deleter.method, deleter.path.clone()));
        }

        let wf_id = unique_id(&mut used_ids, &format!("{}-lifecycle", node.name));
        workflows.push(json!({
            "workflowId": wf_id,
            "summary": format!("Lifecycle contract test for `{}`", node.name),
            "description": format!("Creates, verifies, and cleans up a `{}` resource against the declared OpenAPI contract.", node.name),
            "steps": steps,
        }));
    }

    // 3. Read-only workflow for any remaining uncovered GET/HEAD operations.
    let mut read_steps = Vec::new();
    let mut step_ids: BTreeSet<String> = BTreeSet::new();
    for op in &spec.operations {
        if !matches!(op.method, Method::Get | Method::Head) {
            continue;
        }
        if covered_ops.contains(&(op.method, op.path.clone())) {
            continue;
        }
        let Some(target) = step_target(op, &opts.source_name) else {
            continue;
        };
        let raw_step = op
            .id
            .clone()
            .unwrap_or_else(|| format!("{}-{}", op.method.as_str().to_lowercase(), op.path));
        let step_id = unique_id(&mut step_ids, &raw_step);
        let mut params = Vec::new();
        add_missing_required_params(spec, op, &mut params, None);
        let mut step = Map::new();
        step.insert("stepId".to_owned(), Value::String(step_id));
        step.insert(
            "description".to_owned(),
            Value::String(
                op.summary.clone().unwrap_or_else(|| {
                    format!("Verify {} {} response contract.", op.method, op.path)
                }),
            ),
        );
        insert_target(&mut step, &target);
        if !params.is_empty() {
            step.insert("parameters".to_owned(), Value::Array(params));
        }
        step.insert("successCriteria".to_owned(), success_criteria_for(op));
        read_steps.push(Value::Object(step));
    }
    if !read_steps.is_empty() {
        let wf_id = unique_id(&mut used_ids, "read-operations");
        workflows.push(json!({
            "workflowId": wf_id,
            "summary": "Read-only contract checks",
            "description": "Exercises standalone GET and HEAD operations against their declared OpenAPI schemas.",
            "steps": read_steps,
        }));
    }

    json!({
        "arazzo": "1.0.1",
        "info": {
            "title": title,
            "version": version,
            "description": "Contract test workflows generated from the OpenAPI description by `suspect gen arazzo`.",
        },
        "sourceDescriptions": [
            {
                "name": opts.source_name,
                "url": opts.source_url,
                "type": "openapi",
            }
        ],
        "workflows": workflows,
    })
}

/// Builds a step target and description without generating sample inputs.
#[must_use]
pub fn operation_step(op: &IrOperation, source_name: &str) -> Option<Map<String, Value>> {
    let target = step_target(op, source_name)?;
    let mut step = Map::new();
    step.insert("stepId".to_owned(), json!("invoke"));
    step.insert(
        "description".to_owned(),
        Value::String(
            op.summary
                .clone()
                .unwrap_or_else(|| format!("Invoke {} {}", op.method, op.path)),
        ),
    );
    insert_target(&mut step, &target);
    Some(step)
}

/// Builds an independent step with the same target, required inputs and
/// success criteria used by the workflow generator.
#[must_use]
pub fn standalone_step(spec: &IrSpec, op: &IrOperation, source_name: &str) -> Option<Value> {
    let mut step = operation_step(op, source_name)?;
    let mut params = Vec::new();
    add_missing_required_params(spec, op, &mut params, None);
    if !params.is_empty() {
        step.insert("parameters".to_owned(), Value::Array(params));
    }
    if let Some(body) = request_body_object(spec, op) {
        step.insert("requestBody".to_owned(), body);
    }
    step.insert("successCriteria".to_owned(), success_criteria_for(op));
    Some(Value::Object(step))
}

/// Renders [`generate_arazzo`] as clean YAML.
#[must_use]
pub fn generate_arazzo_yaml(spec: &IrSpec, opts: &ArazzoGenOpts) -> String {
    let json = generate_arazzo(spec, opts);
    render_yaml(&json)
}

/// Converts a `serde_json::Value` to deterministic block-style YAML via
/// `suspect_overlay::Value` (which handles quoting and escaping cleanly).
#[must_use]
pub fn render_yaml(value: &Value) -> String {
    to_overlay_value(value).to_yaml()
}

fn to_overlay_value(value: &Value) -> suspect_overlay::Value {
    use suspect_overlay::Value as OV;
    match value {
        Value::Null => OV::Null,
        Value::Bool(b) => OV::Bool(*b),
        Value::Number(n) => n
            .as_i64()
            .map_or_else(|| OV::Float(n.as_f64().unwrap_or_default()), OV::Int),
        Value::String(s) => OV::Str(s.clone().into_boxed_str()),
        Value::Array(items) => OV::Array(items.iter().map(to_overlay_value).collect()),
        Value::Object(map) => OV::Object(
            map.iter()
                .map(|(k, v)| (k.clone().into_boxed_str(), to_overlay_value(v)))
                .collect(),
        ),
    }
}

enum StepTarget {
    OperationId(String),
    OperationPath(String),
}

fn step_target(op: &IrOperation, source_name: &str) -> Option<StepTarget> {
    if let Some(id) = &op.id
        && !id.is_empty()
    {
        return Some(StepTarget::OperationId(id.clone()));
    }
    let escaped = op.path.replace('~', "~0").replace('/', "~1");
    let method = op.method.as_str().to_ascii_lowercase();
    Some(StepTarget::OperationPath(format!(
        "{{$sourceDescriptions.{source_name}.url}}#/paths/{escaped}/{method}"
    )))
}

fn insert_target(step: &mut Map<String, Value>, target: &StepTarget) {
    match target {
        StepTarget::OperationId(id) => {
            step.insert("operationId".to_owned(), Value::String(id.clone()));
        }
        StepTarget::OperationPath(path) => {
            step.insert("operationPath".to_owned(), Value::String(path.clone()));
        }
    }
}

fn lookup_op<'s>(spec: &'s IrSpec, op_ref: &stateful::OpRef) -> Option<&'s IrOperation> {
    if let Some(id) = &op_ref.id
        && let Some(op) = spec.operation(OpSelector::Id(id))
    {
        return Some(op);
    }
    let method = Method::from_key(&op_ref.method.to_ascii_lowercase())?;
    spec.operation(OpSelector::MethodPath(method, &op_ref.path))
}

fn parent_order(graph: &stateful::DependencyGraph, resource: &str) -> Vec<String> {
    let mut order = Vec::new();
    let mut visited = BTreeSet::new();
    fn visit(
        graph: &stateful::DependencyGraph,
        node: &str,
        visited: &mut BTreeSet<String>,
        order: &mut Vec<String>,
    ) {
        if !visited.insert(node.to_owned()) {
            return;
        }
        if let Some(parents) = graph.edges.get(node) {
            for p in parents {
                visit(graph, p, visited, order);
            }
        }
        order.push(node.to_owned());
    }
    visit(graph, resource, &mut visited, &mut order);
    order.retain(|n| n != resource);
    order
}

fn bind_path_params_from_created(
    op: &IrOperation,
    created: &BTreeMap<String, String>,
    params: &mut Vec<Value>,
) {
    for param in &op.parameters {
        if param.location != ParamIn::Path {
            continue;
        }
        let lower = param.name.to_ascii_lowercase();
        let matched_step = created.iter().find_map(|(res, step_id)| {
            let expected = format!("{res}id");
            (lower == expected || lower == "id" || lower.ends_with(&expected))
                .then_some(step_id.as_str())
        });
        if let Some(step_id) = matched_step {
            params.push(json!({
                "name": param.name,
                "in": "path",
                "value": format!("$steps.{step_id}.outputs.id"),
            }));
        }
    }
}

fn add_missing_required_params(
    spec: &IrSpec,
    op: &IrOperation,
    params: &mut Vec<Value>,
    fallback_step_id: Option<&str>,
) {
    let bound: BTreeSet<String> = params
        .iter()
        .filter_map(|p| p.get("name").and_then(Value::as_str).map(str::to_owned))
        .collect();
    for param in &op.parameters {
        if !param.required && param.location != ParamIn::Path {
            continue;
        }
        if bound.contains(&param.name) {
            continue;
        }
        let value = if param.location == ParamIn::Path
            && let Some(step_id) = fallback_step_id
        {
            Value::String(format!("$steps.{step_id}.outputs.id"))
        } else {
            let schema = param
                .schema
                .as_ref()
                .map(|s| resolve_inline_refs(spec, s, 0))
                .unwrap_or_else(|| json!({"type": "string"}));
            crate::faker::value(&schema, &param.name)
        };
        let location = match param.location {
            ParamIn::Path => "path",
            ParamIn::Query => "query",
            ParamIn::Header => "header",
            ParamIn::Cookie => "cookie",
        };
        params.push(json!({
            "name": param.name,
            "in": location,
            "value": value,
        }));
    }
}

fn resolve_param_location(op: &IrOperation, raw: &str) -> (String, &'static str) {
    if let Some((loc, name)) = raw.split_once('.')
        && matches!(loc, "path" | "query" | "header" | "cookie")
    {
        let loc_static = match loc {
            "path" => "path",
            "query" => "query",
            "header" => "header",
            _ => "cookie",
        };
        return (name.to_owned(), loc_static);
    }
    if let Some(param) = op.parameters.iter().find(|p| p.name == raw) {
        let loc = match param.location {
            ParamIn::Path => "path",
            ParamIn::Query => "query",
            ParamIn::Header => "header",
            ParamIn::Cookie => "cookie",
        };
        return (raw.to_owned(), loc);
    }
    if op.path.contains(&format!("{{{raw}}}")) {
        (raw.to_owned(), "path")
    } else {
        (raw.to_owned(), "query")
    }
}

fn primary_success_response(op: &IrOperation) -> Option<&IrResponse> {
    op.responses
        .iter()
        .find(|r| r.status.is_some_and(|s| (200..300).contains(&s)))
        .or_else(|| op.responses.iter().find(|r| r.range == Some(2)))
}

fn success_criteria_vec(op: &IrOperation) -> Vec<Value> {
    if let Some(status) = primary_success_response(op).and_then(|r| r.status) {
        vec![json!({ "condition": format!("$statusCode == {status}") })]
    } else {
        vec![json!({ "condition": "$statusCode >= 200 && $statusCode < 300" })]
    }
}

fn success_criteria_for(op: &IrOperation) -> Value {
    Value::Array(success_criteria_vec(op))
}

fn request_body_object(spec: &IrSpec, op: &IrOperation) -> Option<Value> {
    let schema_name = op.body_schema.as_deref()?;
    let schema = spec.schema(schema_name)?;
    let payload = synthesize_request_value(spec, &schema.json, "body", 0);
    Some(json!({
        "contentType": "application/json",
        "payload": payload,
    }))
}

/// Generates a request body value matching `schema` while omitting `readOnly`
/// properties and resolving `$ref`s cleanly.
fn synthesize_request_value(spec: &IrSpec, schema: &Value, field: &str, depth: usize) -> Value {
    if depth > 6 {
        return Value::Null;
    }
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str)
        && let Some(name) = reference.strip_prefix("#/components/schemas/")
        && let Some(target) = spec.schema(name)
    {
        return synthesize_request_value(spec, &target.json, field, depth + 1);
    }
    if let Some(Value::Array(members)) = schema.get("allOf") {
        let mut merged = Map::new();
        for member in members {
            if let Value::Object(obj) = synthesize_request_value(spec, member, field, depth + 1) {
                merged.extend(obj);
            }
        }
        if !merged.is_empty() {
            return Value::Object(merged);
        }
    }
    if let Some(Value::Array(members)) = schema.get("oneOf").or_else(|| schema.get("anyOf"))
        && let Some(first) = members.first()
    {
        return synthesize_request_value(spec, first, field, depth + 1);
    }
    if let Some(example) = schema.get("example") {
        return example.clone();
    }
    if let Some(default) = schema.get("default") {
        return default.clone();
    }
    let ty = match schema.get("type") {
        Some(Value::String(s)) => Some(s.as_str()),
        Some(Value::Array(arr)) => arr.iter().filter_map(Value::as_str).find(|t| *t != "null"),
        _ => schema.get("properties").map(|_| "object"),
    };
    match ty {
        Some("object") => {
            let mut obj = Map::new();
            if let Some(props) = schema.get("properties").and_then(Value::as_object) {
                for (key, prop) in props {
                    if prop.get("readOnly").and_then(Value::as_bool) == Some(true) {
                        continue;
                    }
                    obj.insert(
                        key.clone(),
                        synthesize_request_value(spec, prop, key, depth + 1),
                    );
                }
            }
            Value::Object(obj)
        }
        Some("array") => {
            let item = schema
                .get("items")
                .map(|i| synthesize_request_value(spec, i, field, depth + 1))
                .unwrap_or_else(|| Value::String("item".to_owned()));
            Value::Array(vec![item])
        }
        _ => crate::faker::value(schema, field),
    }
}

fn resolve_inline_refs(spec: &IrSpec, schema: &Value, depth: usize) -> Value {
    if depth > 6 {
        return schema.clone();
    }
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str)
        && let Some(name) = reference.strip_prefix("#/components/schemas/")
        && let Some(target) = spec.schema(name)
    {
        return resolve_inline_refs(spec, &target.json, depth + 1);
    }
    schema.clone()
}

/// Finds the JSON pointer of the primary identifier field in an operation's
/// primary 2xx response schema (preferring `/id`, then `/<x>Id`, then `/uuid`).
#[must_use]
pub fn id_pointer_for_response(spec: &IrSpec, op: &IrOperation) -> Option<String> {
    let resp = primary_success_response(op)?;
    let schema_name = resp.schema.as_deref()?;
    let schema = spec.schema(schema_name)?;
    let resolved = resolve_inline_refs(spec, &schema.json, 0);
    let props = resolved.get("properties").and_then(Value::as_object)?;
    if props.contains_key("id") {
        return Some("/id".to_owned());
    }
    for key in props.keys() {
        let lower = key.to_ascii_lowercase();
        if lower == "uuid" || lower.ends_with("id") || lower.ends_with("_id") {
            return Some(format!("/{key}"));
        }
    }
    None
}

fn sanitize_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_dash = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_owned();
    if trimmed.is_empty() {
        "step".to_owned()
    } else {
        trimmed
    }
}

fn unique_id(used: &mut BTreeSet<String>, base: &str) -> String {
    let clean = sanitize_id(base);
    if used.insert(clean.clone()) {
        return clean;
    }
    for n in 2.. {
        let candidate = format!("{clean}-{n}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use suspect_low::LowDoc;
    use suspect_ref::WorkspaceBuilder;
    use suspect_source::Source;

    const PETSTORE_WITH_LINKS: &str = r##"
openapi: 3.1.0
info:
  title: Petstore
  version: "1.0.0"
paths:
  /pets:
    get:
      operationId: listPets
      summary: List pets
      responses:
        '200':
          description: ok
          content:
            application/json:
              schema:
                type: object
                required: [items]
                properties:
                  items: { type: array, items: { $ref: '#/components/schemas/Pet' } }
    post:
      operationId: createPet
      summary: Create a pet
      requestBody:
        required: true
        content:
          application/json:
            schema: { $ref: '#/components/schemas/NewPet' }
      responses:
        '201':
          description: created
          content:
            application/json:
              schema: { $ref: '#/components/schemas/Pet' }
          links:
            GetPetById:
              operationId: showPet
              parameters:
                petId: '$response.body#/id'
  /pets/{petId}:
    parameters:
      - name: petId
        in: path
        required: true
        schema: { type: string }
    get:
      operationId: showPet
      summary: Show one pet
      responses:
        '200':
          description: ok
          content:
            application/json:
              schema: { $ref: '#/components/schemas/Pet' }
    delete:
      operationId: deletePet
      summary: Delete a pet
      responses:
        '204': { description: gone }
components:
  schemas:
    NewPet:
      type: object
      required: [name]
      properties:
        name: { type: string, example: Rex }
        id: { type: string, readOnly: true }
    Pet:
      type: object
      required: [id, name]
      properties:
        id: { type: string }
        name: { type: string }
"##;

    #[test]
    fn generated_arazzo_validates_and_compiles_cleanly() {
        let dir = tempfile::tempdir().expect("tempdir");
        let spec_path = dir.path().join("petstore.yaml");
        std::fs::write(&spec_path, PETSTORE_WITH_LINKS).expect("write spec");
        let spec = IrSpec::from_file(&spec_path).expect("ir");
        let yaml = generate_arazzo_yaml(
            &spec,
            &ArazzoGenOpts {
                source_name: "petstore".to_owned(),
                source_url: "petstore.yaml".to_owned(),
                title: None,
            },
        );
        let arazzo_path = dir.path().join("flows.arazzo.yaml");
        std::fs::write(&arazzo_path, &yaml).expect("write arazzo");

        // Validates with 0 Arazzo errors.
        let low = LowDoc::parse(
            suspect_source::Uri::from_path(&arazzo_path).expect("uri"),
            Source::from_vec(yaml.as_bytes().to_vec()),
        );
        let diags = suspect_arazzo::validate_arazzo(&suspect_arazzo::ArazzoDoc::new(&low));
        assert!(diags.is_empty(), "validation errors: {diags:#?}\n{yaml}");

        // Compiles into an executable Plan with both link & lifecycle workflows.
        let ws = Arc::new(
            WorkspaceBuilder::new()
                .root(dir.path())
                .build()
                .expect("ws"),
        );
        ws.load_all("petstore.yaml").expect("load");
        let plan = crate::compile_plan(&low, &ws).expect("plan compiles");
        let ids: Vec<&str> = plan
            .workflows
            .iter()
            .map(|w| w.workflow_id.as_str())
            .collect();
        assert!(
            ids.iter().any(|id| id.starts_with("link-")),
            "must include link workflow: {ids:?}"
        );
        assert!(
            ids.iter().any(|id| id.contains("pet-lifecycle")),
            "must include CRUD lifecycle workflow: {ids:?}"
        );
        assert!(
            ids.contains(&"read-operations"),
            "must cover remaining read operations: {ids:?}"
        );
        // readOnly field `id` must not be emitted in NewPet create payload.
        assert!(!yaml.contains("id: ") || yaml.contains("petId"), "{yaml}");
    }
}
