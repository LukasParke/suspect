use crate::{IrOperation, IrSpec};

fn normalized(path: &str) -> &str {
    path.strip_suffix('/').unwrap_or(path)
}

/// Extracts the name and raw captured text of each parameter in a single
/// path segment, accounting for the fixed text around them (`{id}.json`,
/// `{id}.{ext}`). `None` when the segment has no parameter or does not fit.
///
/// Fixed text between two parameters is matched at its last occurrence, so
/// `{name}.{ext}` splits `a.b.c` into `a.b` and `c`. Two parameters with
/// nothing between them cannot be told apart and never match.
#[must_use]
pub fn path_captures<'template, 'path>(
    template: &'template str,
    actual: &'path str,
) -> Option<Vec<(&'template str, &'path str)>> {
    let (prefix, mut rest) = template.split_once('{')?;
    let mut parameters = Vec::new();
    loop {
        let (name, after) = rest.split_once('}')?;
        if name.is_empty() {
            return None;
        }
        let Some((separator, next)) = after.split_once('{') else {
            parameters.push((name, after));
            break;
        };
        if separator.is_empty() {
            return None;
        }
        parameters.push((name, separator));
        rest = next;
    }

    let mut value = actual.strip_prefix(prefix)?;
    let mut captures = Vec::with_capacity(parameters.len());
    for (index, (_, literal)) in parameters.iter().enumerate().rev() {
        let end = if index + 1 == parameters.len() {
            value.strip_suffix(literal)?.len()
        } else {
            // The parameter after this one must keep at least one character.
            let last = value.char_indices().next_back()?.0;
            let at = value.get(..last)?.rfind(literal)?;
            captures.push((parameters[index + 1].0, &value[at + literal.len()..]));
            at
        };
        value = &value[..end];
    }
    captures.push((parameters[0].0, value));
    captures.reverse();
    captures
        .iter()
        .all(|(_, value)| !value.is_empty())
        .then_some(captures)
}

fn specificity(template: &str, actual: &str) -> Option<(usize, usize)> {
    let mut segments = normalized(actual).split('/');
    let mut score = (0, 0);
    for part in normalized(template).split('/') {
        let segment = segments.next()?;
        if part.contains('{') {
            let captured: usize = path_captures(part, segment)?
                .iter()
                .map(|(_, value)| value.len())
                .sum();
            score.1 += segment.len() - captured;
        } else if part == segment {
            score.0 += 1;
        } else {
            return None;
        }
    }
    segments.next().is_none().then_some(score)
}

impl IrSpec {
    /// Matches a path independently of its method for reporting undocumented
    /// methods against a known template.
    #[must_use]
    pub fn template_for_path(&self, path: &str) -> Option<&str> {
        resolve(&self.operations, None, path)
            .ok()
            .flatten()
            .map(|operation| operation.path.as_str())
    }

    /// The unique operation serving a concrete request, if any. Use
    /// [`resolve_request`] to distinguish missing from ambiguous routes.
    #[must_use]
    pub fn operation_for_request(&self, method: &str, path: &str) -> Option<&IrOperation> {
        resolve_request(&self.operations, method, path)
            .ok()
            .flatten()
    }
}

/// Resolves the most specific path before checking the method, so a
/// literal path cannot fall through to a template with a different verb.
///
/// # Errors
/// Two equally specific templates match the concrete path.
pub fn resolve_request<'spec>(
    operations: &'spec [IrOperation],
    method: &str,
    path: &str,
) -> Result<Option<&'spec IrOperation>, &'static str> {
    resolve(operations, Some(method), path)
}

fn resolve<'spec>(
    operations: &'spec [IrOperation],
    method: Option<&str>,
    path: &str,
) -> Result<Option<&'spec IrOperation>, &'static str> {
    let mut best = None;
    let mut template = "";
    let mut matched = None;
    let mut ambiguous = false;
    for operation in operations {
        let Some(score) = specificity(&operation.path, path) else {
            continue;
        };
        if Some(score) > best {
            best = Some(score);
            template = &operation.path;
            matched = None;
            ambiguous = false;
        } else if Some(score) < best {
            continue;
        } else if template != operation.path {
            ambiguous = true;
        }
        if method.is_none_or(|value| operation.method.as_str().eq_ignore_ascii_case(value)) {
            matched = Some(operation);
        }
    }
    if ambiguous {
        return Err("multiple equally specific path templates match this request");
    }
    Ok(matched)
}

#[cfg(test)]
mod tests {
    use super::path_captures;

    #[test]
    fn captures_every_parameter_of_a_segment() {
        for (template, actual, expected) in [
            ("{id}", "7", Some(vec![("id", "7")])),
            ("{id}.json", "7.json", Some(vec![("id", "7")])),
            ("v{id}", "v7", Some(vec![("id", "7")])),
            (
                "{id}.{ext}",
                "7.srt",
                Some(vec![("id", "7"), ("ext", "srt")]),
            ),
            (
                "{name}.{ext}",
                "a.b.c",
                Some(vec![("name", "a.b"), ("ext", "c")]),
            ),
            (
                "{z}-{x}-{y}.png",
                "1-2-3.png",
                Some(vec![("z", "1"), ("x", "2"), ("y", "3")]),
            ),
            (
                "{name}.{ext}",
                "a.é",
                Some(vec![("name", "a"), ("ext", "é")]),
            ),
            ("{id}.{ext}", "7", None),
            ("{id}.{ext}", "7.", None),
            ("{id}.{ext}", ".srt", None),
            ("{id}.json", ".json", None),
            ("{a}{b}", "ab", None),
            ("literal", "literal", None),
        ] {
            assert_eq!(
                path_captures(template, actual),
                expected,
                "{template} against {actual}"
            );
        }
    }
}
