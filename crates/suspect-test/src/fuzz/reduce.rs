use serde_json::Value;

/// One-step, deterministic simplifications of a JSON value. Try these lazily,
/// restarting on the first candidate that still reproduces the same failure.
/// Callers bound the number of attempts, not just the number of accepted edits.
pub fn json_reductions(value: &Value) -> impl Iterator<Item = Value> + '_ {
    reductions(value, 32)
}

fn reductions(value: &Value, depth: usize) -> Box<dyn Iterator<Item = Value> + '_> {
    if depth == 0 {
        return Box::new(std::iter::empty());
    }
    match value {
        Value::Object(object) => {
            let drops = object.keys().map(|key| {
                let mut next = object.clone();
                next.remove(key);
                Value::Object(next)
            });
            let nested = object.iter().flat_map(move |(key, child)| {
                reductions(child, depth - 1).map(move |reduced| {
                    let mut next = object.clone();
                    next.insert(key.clone(), reduced);
                    Value::Object(next)
                })
            });
            Box::new(drops.chain(nested))
        }
        Value::Array(items) => {
            let drops = (0..items.len()).map(|index| {
                let mut next = items.clone();
                next.remove(index);
                Value::Array(next)
            });
            let nested = items.iter().enumerate().flat_map(move |(index, child)| {
                reductions(child, depth - 1).map(move |reduced| {
                    let mut next = items.clone();
                    next[index] = reduced;
                    Value::Array(next)
                })
            });
            let half = (items.len() > 2).then(|| Value::Array(items[..items.len() / 2].to_vec()));
            Box::new(half.into_iter().chain(drops).chain(nested))
        }
        Value::String(text) if !text.is_empty() => {
            let length = text.chars().count();
            let mut lengths = vec![0, length / 2, length - 1];
            lengths.dedup();
            Box::new(
                lengths
                    .into_iter()
                    .map(move |keep| Value::String(text.chars().take(keep).collect())),
            )
        }
        Value::Number(number) if number.as_i64() != Some(0) => {
            let mut candidates = vec![0];
            if let Some(integer) = number.as_i64() {
                candidates.extend([integer / 2, integer - integer.signum()]);
                candidates.dedup();
            }
            Box::new(candidates.into_iter().map(Value::from))
        }
        _ => Box::new(std::iter::empty()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reduces_a_nested_input_to_the_failing_boundary() {
        let mut input = json!({"meta": true, "data": [{"name": "🧊".repeat(12), "price": 42}, {}]});
        for _ in 0..64 {
            let candidate = json_reductions(&input).find(|next| {
                next["data"][0]["name"]
                    .as_str()
                    .is_some_and(|name| name.chars().count() >= 5)
            });
            let Some(next) = candidate else { break };
            input = next;
        }
        assert_eq!(input, json!({"data": [{"name": "🧊".repeat(5)}]}));
    }

    #[test]
    fn strict_progress_even_at_integer_extremes() {
        for value in [i64::MIN, -1, 0, 1, i64::MAX] {
            for next in json_reductions(&Value::from(value)) {
                assert!(next.as_i64().unwrap().unsigned_abs() < value.unsigned_abs());
            }
        }
    }
}
