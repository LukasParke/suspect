//! JSON with one entry per line, for a reader that needs a few entries.
//!
//! A runtime that parses its whole plan before the first call makes that call
//! slow, and the plan of a large contract has thousands of entries. This form
//! is still an ordinary JSON document:
//!
//! ```json
//! {
//! "limits":{"depth":512},
//! "nodes":[
//! {"checks":[]},
//! {"checks":[]}
//! ]
//! }
//! ```
//!
//! Each member has a line of its own. The members named by the writer also have
//! a line for each entry, so a reader can find an entry by its line and parse
//! only that. JSON escapes line breaks in strings, so an entry never spans lines.

use serde_json::Value;

/// Writes the object `document`, with a line for each entry of the `split`
/// members. Those must be arrays or objects.
///
/// # Panics
///
/// When `document` is not an object, or a `split` member is a scalar.
#[must_use]
pub(crate) fn write(document: &Value, split: &[&str]) -> String {
    let members: Vec<String> = document
        .as_object()
        .expect("a document with members")
        .iter()
        .map(|(name, value)| {
            let value = if split.contains(&name.as_str()) {
                lines(value)
            } else {
                value.to_string()
            };
            format!("{}:{value}", Value::from(name.as_str()))
        })
        .collect();
    format!("{{\n{}\n}}\n", members.join(",\n"))
}

fn lines(value: &Value) -> String {
    let (open, close, entries): (_, _, Vec<String>) = match value {
        Value::Array(items) => ('[', ']', items.iter().map(Value::to_string).collect()),
        Value::Object(fields) => (
            '{',
            '}',
            fields
                .iter()
                .map(|(name, item)| format!("{}:{item}", Value::from(name.as_str())))
                .collect(),
        ),
        _ => unreachable!("only arrays and objects have entries"),
    };
    let end = if entries.is_empty() { "" } else { "\n" };
    format!("{open}\n{}{end}{close}", entries.join(",\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_document_stays_the_same_json() {
        let document =
            json!({"limits":{"a":1},"none":[],"rows":[{"text":"a\nb"},[],"]"],"named":{"x\"y":{}}});
        let text = write(&document, &["none", "rows", "named"]);
        assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), document);
        assert_eq!(
            text,
            "{\n\"limits\":{\"a\":1},\n\"named\":{\n\"x\\\"y\":{}\n},\n\"none\":[\n],\n\"rows\":[\n{\"text\":\"a\\nb\"},\n[],\n\"]\"\n]\n}\n"
        );
    }
}
