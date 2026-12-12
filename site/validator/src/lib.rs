use serde_json::{Value, json};
use suspect_runtime::{Direction, Schemas, Violation};

fn validate(schema: &[u8], body: &[u8], strict_format: bool) -> Result<Vec<Violation>, String> {
    let schema: Value =
        serde_json::from_slice(schema).map_err(|error| format!("Schema JSON: {error}"))?;
    if !(schema.is_object() || schema.is_boolean()) {
        return Err("The schema must be an object or a boolean.".into());
    }
    if let Some(dialect) = schema.get("$schema")
        && !matches!(
            dialect.as_str(),
            Some(
                "https://json-schema.org/draft/2020-12/schema"
                    | "https://spec.openapis.org/oas/3.1/dialect/base"
            )
        )
    {
        return Err("Use the JSON Schema 2020-12 or OpenAPI 3.1 base dialect.".into());
    }
    let body: Value =
        serde_json::from_slice(body).map_err(|error| format!("Response JSON: {error}"))?;
    let findings = Schemas::default()
        .with_format_assertion(strict_format)
        .validate_as(&schema, &body, Direction::Response);
    if let Some(error) = findings.iter().find(|finding| finding.is_indeterminate()) {
        return Err(error.located());
    }
    Ok(findings)
}

thread_local! {
    static BUFFER: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn input(length: usize) -> *mut u8 {
    BUFFER.with_borrow_mut(|buffer| {
        buffer.resize(length, 0);
        buffer.as_mut_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn check(schema_length: usize, strict_format: bool) -> usize {
    BUFFER.with_borrow_mut(|buffer| {
        let (schema, body) = buffer.split_at(schema_length);
        let result = match validate(schema, body, strict_format) {
            Ok(violations) => json!({"violations": violations}),
            Err(message) => json!({"error": message}),
        };
        *buffer = result.to_string().into_bytes();
        buffer.len()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn output() -> *const u8 {
    BUFFER.with_borrow(|buffer| buffer.as_ptr())
}
