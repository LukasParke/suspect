//! Presentation hints from source-declared operation roles.
//!
//! A display name is not a schema identity. Every native allocator still owns
//! casing, reserved words, collisions and representation/directional suffixes;
//! references, schema equality and codec bindings continue to use SourceId.

use std::collections::BTreeMap;

use suspect_ir::contract::{Contract, Operation, ParameterLocation, SchemaId, SourceId};
use suspect_source::Uri;

pub(crate) struct Hints {
    documents: BTreeMap<Uri, BTreeMap<String, String>>,
}

impl Hints {
    pub(crate) fn new(contract: &Contract) -> Self {
        let mut result = Self {
            documents: BTreeMap::new(),
        };
        // Using all indexed operations keeps a name independent of the caller's
        // selected subset. Component definitions retain their intrinsic names.
        for operation in contract
            .operations()
            .chain(contract.webhooks())
            .chain(contract.callbacks())
        {
            let Some(name) = operation.operation_id().filter(|name| !name.is_empty()) else {
                continue;
            };
            for parameter in operation.parameters() {
                let (Some(wire_name), Some(location)) = (parameter.name(), parameter.location())
                else {
                    continue;
                };
                let location = match location {
                    ParameterLocation::Path => "Path",
                    ParameterLocation::Query => "Query",
                    ParameterLocation::Querystring => "Querystring",
                    ParameterLocation::Header => "Header",
                    ParameterLocation::Cookie => "Cookie",
                };
                let base = format!("{name}_{location}_{wire_name}");
                if let Some(schema) = parameter.schema() {
                    result.insert(operation.source(), schema.id(), base.clone());
                }
                for media in parameter.content() {
                    if let Some(schema) = media.schema() {
                        result.insert(
                            operation.source(),
                            schema.id(),
                            format!("{base}{}", media_suffix(media.name())),
                        );
                    }
                }
            }
            if let Some(body) = operation.request_body() {
                for media in body.content() {
                    if let Some(schema) = media.schema() {
                        result.insert(
                            operation.source(),
                            schema.id(),
                            format!("{name}_Request{}", media_suffix(media.name())),
                        );
                    }
                }
            }
            for response in operation.responses() {
                let base = format!("{name}_Response_{}", response.status_key());
                for media in response.content() {
                    if let Some(schema) = media.schema() {
                        result.insert(
                            operation.source(),
                            schema.id(),
                            format!("{base}{}", media_suffix(media.name())),
                        );
                    }
                }
                for header in response.headers() {
                    if let Some(schema) = header.schema() {
                        result.insert(
                            operation.source(),
                            schema.id(),
                            format!("{base}_Header_{}", header.name()),
                        );
                    }
                }
            }
        }
        result
    }

    fn insert(&mut self, operation: &SourceId, schema: &SchemaId, name: String) {
        // A referenced/shared definition must not acquire the name of whichever
        // operation happens to use it first. This hint is for inline declarations.
        if schema.document() != operation.document()
            || !schema
                .pointer()
                .strip_prefix(operation.pointer())
                .is_some_and(|tail| tail.starts_with('/'))
        {
            return;
        }
        self.documents
            .entry(schema.document().clone())
            .or_default()
            .insert(schema.pointer().to_owned(), name);
    }

    pub(crate) fn get(&self, schema: &SchemaId) -> Option<String> {
        self.operation(schema)
            .or_else(|| component(schema.pointer()))
    }

    fn operation(&self, schema: &SchemaId) -> Option<String> {
        let hints = self.documents.get(schema.document())?;
        let mut pointer = schema.pointer();
        let mut tail: Vec<String> = Vec::new();
        loop {
            if let Some(base) = hints.get(pointer) {
                tail.reverse();
                return Some(nested(base.clone(), tail));
            }
            let (parent, token) = pointer.rsplit_once('/')?;
            tail.push(token.replace("~1", "/").replace("~0", "~"));
            pointer = parent;
        }
    }
}

/// Wire name of the parameter of `operation` that declares the schema at `pointer`.
pub(crate) fn parameter(operation: &Operation<'_>, pointer: &str) -> Option<String> {
    operation
        .parameters()
        .into_iter()
        .find(|parameter| {
            pointer
                .strip_prefix(parameter.source().pointer())
                .is_some_and(|tail| tail.starts_with('/'))
        })?
        .name()
        .map(str::to_owned)
}

/// `name` with its comparison operators written as words, so that `addedAt>`
/// and `addedAt<` stay apart once a language drops the symbols.
pub(crate) fn spoken(name: &str) -> String {
    name.replace('>', "_gt_")
        .replace('<', "_lt_")
        .replace('=', "_eq_")
        .replace('!', "_not_")
}

/// Name of a schema below a shared parameter, header, response or request body.
/// `/components/parameters/X-Plex-Token/schema` reads as `X-Plex-Token_Parameter`.
/// Schemas in `/components/schemas` have a name of their own.
pub(crate) fn component(pointer: &str) -> Option<String> {
    let unescaped = |path: &str| {
        path.split('/')
            .map(|token| token.replace("~1", "/").replace("~0", "~"))
            .collect::<Vec<_>>()
            .into_iter()
    };
    // A document that holds only schemas names them here.
    if let Some(path) = pointer
        .strip_prefix("/$defs/")
        .or_else(|| pointer.strip_prefix("/definitions/"))
    {
        let mut tokens = unescaped(path);
        return Some(nested(tokens.next()?, tokens.collect()));
    }
    let mut tokens = unescaped(pointer.strip_prefix("/components/")?);
    let role = match tokens.next()?.as_str() {
        "parameters" => "Parameter",
        "headers" => "Header",
        "responses" => "Response",
        "requestBodies" => "Request",
        _ => return None,
    };
    let name = tokens.next()?;
    // `/components/responses/404`: most languages can't start a name with a digit.
    let mut base = if name.starts_with(|first: char| first.is_ascii_digit()) {
        format!("{role}_{name}")
    } else {
        format!("{name}_{role}")
    };
    loop {
        match tokens.next()?.as_str() {
            "schema" => return Some(nested(base, tokens.collect())),
            "content" => base.push_str(&media_suffix(&tokens.next()?)),
            "headers" => base = format!("{base}_Header_{}", tokens.next()?),
            _ => return None,
        }
    }
}

/// Appends the path below a named schema to its name.
fn nested(base: String, tail: Vec<String>) -> String {
    let mut parts = vec![base];
    let mut tokens = tail.into_iter();
    while let Some(token) = tokens.next() {
        match token.as_str() {
            // Consume the *name* separately: a property literally
            // called "properties" or "items" must not disappear.
            "properties" | "$defs" | "definitions" => {
                if let Some(name) = tokens.next() {
                    parts.push(name);
                }
            }
            "items" | "prefixItems" => parts.push("Item".into()),
            "additionalProperties" => parts.push("AdditionalProperty".into()),
            "propertyNames" => parts.push("PropertyName".into()),
            "oneOf" | "anyOf" => parts.push("Variant".into()),
            "allOf" => parts.push("Intersection".into()),
            _ => parts.push(token),
        }
    }
    parts.join("_")
}

fn media_suffix(media: &str) -> String {
    match media {
        "application/json" => String::new(),
        "text/plain" => "_Text".into(),
        "application/octet-stream" => "_Binary".into(),
        "multipart/form-data" => "_Multipart".into(),
        "application/x-www-form-urlencoded" => "_Form".into(),
        "text/event-stream" => "_EventStream".into(),
        _ => format!("_{media}"),
    }
}

#[cfg(test)]
mod tests {
    use super::{component, spoken};

    #[test]
    fn shared_components_are_named_after_themselves() {
        for (pointer, name) in [
            ("/components/parameters/X-Id/schema", "X-Id_Parameter"),
            (
                "/components/parameters/filter/content/application~1json/schema/properties/a",
                "filter_Parameter_a",
            ),
            ("/components/headers/Total/schema", "Total_Header"),
            (
                "/components/responses/Error/content/application~1json/schema/items",
                "Error_Response_Item",
            ),
            (
                "/components/responses/Error/headers/Retry-After/schema",
                "Error_Response_Header_Retry-After",
            ),
            (
                "/components/requestBodies/Pet/content/text~1plain/schema",
                "Pet_Request_Text",
            ),
        ] {
            assert_eq!(component(pointer).as_deref(), Some(name));
        }
        assert_eq!(component("/components/schemas/Pet"), None);
        assert_eq!(component("/paths/~1/get/parameters/0/schema"), None);
    }

    #[test]
    fn operators_are_written_as_words() {
        assert_eq!(spoken("addedAt>>"), "addedAt_gt__gt_");
        assert_eq!(spoken("year!="), "year_not__eq_");
        assert_eq!(spoken("sort"), "sort");
    }
}
