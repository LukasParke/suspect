use crate::{IrOperation, IrSpec};

fn normalized(path: &str) -> &str {
    path.strip_suffix('/').unwrap_or(path)
}

/// Extracts the name and raw captured text of a single path segment,
/// accounting for any fixed prefix or suffix (e.g. `{id}.json`).
#[must_use]
pub fn path_capture<'template, 'path>(
    template: &'template str,
    actual: &'path str,
) -> Option<(&'template str, &'path str)> {
    let (prefix, variable) = template.split_once('{')?;
    let (name, suffix) = variable.split_once('}')?;
    let value = actual.strip_prefix(prefix)?.strip_suffix(suffix)?;
    (!name.is_empty() && !value.is_empty()).then_some((name, value))
}

fn specificity(template: &str, actual: &str) -> Option<(usize, usize)> {
    let mut segments = normalized(actual).split('/');
    let mut score = (0, 0);
    for part in normalized(template).split('/') {
        let segment = segments.next()?;
        if part.contains('{') {
            let (_, value) = path_capture(part, segment)?;
            score.1 += segment.len() - value.len();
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
