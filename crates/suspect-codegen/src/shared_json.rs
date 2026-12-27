//! JSON that states each repeated part once.
//!
//! A protocol plan repeats itself: every operation carries the same dozen
//! parameters, servers and error bodies. Written out in full, a contract with a
//! few hundred operations becomes tens of megabytes. The shared form is
//!
//! ```json
//! {"key":"$","shared":[{"name":"X-Token"}],"value":[{"$":0},{"$":0}]}
//! ```
//!
//! where an object with the single member `key` stands for that entry of
//! `shared`. Entries only refer to earlier entries, so a reader restores the
//! document in one pass, and restored parts can be the same object in memory.
//! `key` never occurs as a member name in the document itself.

use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

/// Below this size a reference is no shorter than the part it stands for.
const SMALLEST_SHARED: usize = 24;

/// Above this size, evidence files are written in the shared form. Smaller
/// ones stay indented, so that people can read them.
const LARGEST_READABLE: usize = 256 * 1024;

#[derive(PartialEq, Eq, Hash)]
enum Node {
    Scalar(String),
    Array(Vec<usize>),
    Object(Vec<(String, usize)>),
}

#[derive(Default)]
struct Graph<'a> {
    ids: HashMap<Node, usize>,
    /// First value of each node, its size as JSON, and how many nodes use it.
    nodes: Vec<(&'a Value, usize, usize)>,
    members: HashSet<&'a str>,
}

impl<'a> Graph<'a> {
    fn add(&mut self, value: &'a Value) -> usize {
        let (node, size) = match value {
            Value::Array(items) => {
                let ids: Vec<_> = items.iter().map(|item| self.add(item)).collect();
                let size = 2 + ids.iter().map(|id| self.nodes[*id].1 + 1).sum::<usize>();
                (Node::Array(ids), size)
            }
            Value::Object(fields) => {
                let ids: Vec<_> = fields
                    .iter()
                    .map(|(name, item)| {
                        self.members.insert(name);
                        (name.clone(), self.add(item))
                    })
                    .collect();
                let size = 2 + ids
                    .iter()
                    .map(|(name, id)| name.len() + 4 + self.nodes[*id].1)
                    .sum::<usize>();
                (Node::Object(ids), size)
            }
            scalar => {
                let text = scalar.to_string();
                let size = text.len();
                (Node::Scalar(text), size)
            }
        };
        if let Some(id) = self.ids.get(&node) {
            return *id;
        }
        let id = self.nodes.len();
        match &node {
            Node::Array(ids) => ids.iter().for_each(|id| self.nodes[*id].2 += 1),
            Node::Object(ids) => ids.iter().for_each(|(_, id)| self.nodes[*id].2 += 1),
            Node::Scalar(_) => {}
        }
        self.nodes.push((value, size, 0));
        self.ids.insert(node, id);
        id
    }
}

struct Writer<'g, 'a> {
    nodes: &'g [(&'a Value, usize, usize)],
    children: &'g [&'g Node],
    key: &'g str,
    places: HashMap<usize, usize>,
    shared: Vec<Value>,
}

impl Writer<'_, '_> {
    fn part(&mut self, id: usize) -> Value {
        let (_, size, uses) = self.nodes[id];
        if uses < 2 || size < SMALLEST_SHARED {
            return self.contents(id);
        }
        let place = match self.places.get(&id) {
            Some(place) => *place,
            None => {
                let contents = self.contents(id);
                self.shared.push(contents);
                self.places.insert(id, self.shared.len() - 1);
                self.shared.len() - 1
            }
        };
        json!({ self.key: place })
    }

    fn contents(&mut self, id: usize) -> Value {
        match self.children[id] {
            Node::Scalar(_) => self.nodes[id].0.clone(),
            Node::Array(ids) => ids.iter().map(|id| self.part(*id)).collect(),
            Node::Object(ids) => ids
                .iter()
                .map(|(name, id)| (name.clone(), self.part(*id)))
                .collect::<Map<_, _>>()
                .into(),
        }
    }
}

/// Splits `value` into the member name that marks a reference, the shared parts
/// and the rest, for emitters that write the parts as native constants.
pub(crate) fn parts(value: &Value) -> (String, Vec<Value>, Value) {
    let mut graph = Graph::default();
    let root = graph.add(value);
    let mut key = "$".to_owned();
    while graph.members.contains(key.as_str()) {
        key.push('$');
    }
    let mut children: Vec<_> = graph.ids.iter().collect();
    children.sort_unstable_by_key(|(_, id)| **id);
    let children: Vec<_> = children.into_iter().map(|(node, _)| node).collect();
    let mut writer = Writer {
        nodes: &graph.nodes,
        children: &children,
        key: &key,
        places: HashMap::new(),
        shared: Vec::new(),
    };
    let value = writer.contents(root);
    let shared = writer.shared;
    (key, shared, value)
}

/// Rewrites `value` in the shared form.
#[must_use]
pub fn share(value: &Value) -> Value {
    let (key, shared, value) = parts(value);
    json!({"key": key, "shared": shared, "value": value})
}

/// Restores a document from the shared form. A document in any other form is
/// returned as it is.
#[must_use]
pub fn restore(document: Value) -> Value {
    let Value::Object(mut fields) = document else {
        return document;
    };
    if fields.len() != 3 || !fields.contains_key("shared") || !fields.contains_key("value") {
        return fields.into();
    }
    let Some(Value::String(key)) = fields.remove("key") else {
        return fields.into();
    };
    let Some(Value::Array(entries)) = fields.remove("shared") else {
        return fields.into();
    };
    let mut shared = Vec::with_capacity(entries.len());
    for entry in entries {
        let entry = resolve(entry, &key, &shared);
        shared.push(entry);
    }
    resolve(fields["value"].take(), &key, &shared)
}

fn resolve(value: Value, key: &str, shared: &[Value]) -> Value {
    match value {
        Value::Array(items) => items
            .into_iter()
            .map(|item| resolve(item, key, shared))
            .collect(),
        Value::Object(fields) => {
            if let Some(place) = fields.get(key).and_then(Value::as_u64) {
                return shared[usize::try_from(place).expect("place in memory")].clone();
            }
            fields
                .into_iter()
                .map(|(name, item)| (name, resolve(item, key, shared)))
                .collect::<Map<_, _>>()
                .into()
        }
        scalar => scalar,
    }
}

/// Writes data that a generated package loads: always in the shared form.
pub(crate) fn data(value: &impl Serialize) -> String {
    let value = serde_json::to_value(value).expect("generated data is JSON");
    share(&value).to_string()
}

/// Writes an evidence file: indented when small, in the shared form when large.
pub(crate) fn evidence(value: &impl Serialize) -> String {
    let value = serde_json::to_value(value).expect("generated evidence is JSON");
    let mut text = serde_json::to_string_pretty(&value).expect("generated evidence is JSON");
    if text.len() > LARGEST_READABLE {
        text = share(&value).to_string();
    }
    text
}

/// Reads an evidence file in either form.
///
/// # Errors
/// Returns the parse error when `text` is not JSON.
pub fn read(text: &str) -> serde_json::Result<Value> {
    serde_json::from_str(text).map(restore)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_parts_are_written_once_and_restored() {
        let part = json!({"name": "X-Plex-Token", "schema": {"description": "a longer description", "type": "string"}});
        let document = json!({"operations": [part, part, {"other": part["schema"]}], "limit": 1.5});
        let shared = share(&document);
        assert_eq!(shared["shared"].as_array().unwrap().len(), 2);
        assert_eq!(shared.to_string().matches("X-Plex-Token").count(), 1);
        assert_eq!(restore(shared), document);
    }

    #[test]
    fn entries_only_refer_to_earlier_entries() {
        let inner = json!({"text": "a string that is long enough"});
        let outer = json!({"inner": inner, "also": "another long enough string"});
        let shared = share(&json!([outer, outer, inner, "another long enough string"]));
        for (index, entry) in shared["shared"].as_array().unwrap().iter().enumerate() {
            for place in entry.to_string().split("{\"$\":").skip(1) {
                assert!(place.split('}').next().unwrap().parse::<usize>().unwrap() < index);
            }
        }
    }

    #[test]
    fn the_reference_key_never_collides_with_the_document() {
        let part = json!({"$": 0, "$$": "long enough to be worth sharing"});
        let document = json!([part, part, {"$": 0}]);
        let shared = share(&document);
        assert_eq!(shared["key"], "$$$");
        assert_eq!(restore(shared), document);
    }

    #[test]
    fn equal_looking_scalars_of_different_types_stay_apart() {
        let document = json!([
            "1111111111111111111111111",
            "1111111111111111111111111",
            1,
            1.0,
            "1"
        ]);
        assert_eq!(restore(share(&document)), document);
    }

    #[test]
    fn small_evidence_stays_readable() {
        assert_eq!(evidence(&json!({"a": 1})), "{\n  \"a\": 1\n}");
        let part = "x".repeat(1024);
        let large = json!(vec![part; 300]);
        let text = evidence(&large);
        assert!(text.len() < 4096);
        assert_eq!(read(&text).unwrap(), large);
    }
}
