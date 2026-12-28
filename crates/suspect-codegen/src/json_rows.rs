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

/// Writes `document` like [`write`], and states each repeated part once: the
/// members `key` and `shared` have the meaning of [`crate::shared_json`]. A
/// reader finds the members of the document next to them, not under `value`.
#[must_use]
pub(crate) fn write_shared(document: &Value, split: &[&str]) -> String {
    let (key, shared, value) = crate::shared_json::parts(document);
    // A member that occurs twice is a reference itself, which has no entries.
    let resolve = |mut value: Value| {
        while let Some(entry) = value.get(&key).and_then(Value::as_u64) {
            value = shared[usize::try_from(entry).expect("an entry number")].clone();
        }
        value
    };
    let Value::Object(mut members) = value else {
        unreachable!("a document has members")
    };
    for member in members.values_mut() {
        *member = resolve(member.take());
    }
    members.insert("key".into(), key.clone().into());
    members.insert("shared".into(), shared.clone().into());
    let mut split = split.to_vec();
    split.push("shared");
    write(&members.into(), &split)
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
    fn a_repeated_part_is_stated_once() {
        let part = json!({"name":"X-Token","in":"header"});
        let document = json!({"again":[part],"rows":[part, 1],"same":[part]});
        let text: Value =
            serde_json::from_str(&write_shared(&document, &["rows", "same"])).unwrap();
        assert_eq!(text["shared"][0], part);
        assert_eq!(text["rows"], json!([{"$":0}, 1]));
        assert_eq!(text["again"], text["same"]);
        assert!(text["same"].is_array());
    }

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
