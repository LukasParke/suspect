use std::sync::Arc;

use serde_json::{Value, json};
use suspect_codegen::compatibility::Impact;
use suspect_ref::Workspace;
use suspect_source::Uri;
use tower_lsp::lsp_types::MessageType;

use crate::{Backend, DocKind, commands, impact, meaning, refactor, state};

impl Backend {
    pub(crate) async fn change_impact(&self, args: &[Value]) -> Option<Value> {
        let uri = Uri::parse(args.first()?.as_str()?).ok()?;
        let workspace = self.workspace_for(&uri).await?;
        let (doc, root, generation) = {
            let state = self.state.read().await;
            (
                state.docs.get(&uri)?.clone(),
                state.root.clone()?,
                state.generation(),
            )
        };
        let inner = doc.low.inner();
        let offset = match (args.get(1), args.get(2)) {
            (Some(position), _) if position.is_object() => {
                let position: tower_lsp::lsp_types::Position =
                    serde_json::from_value(position.clone()).ok()?;
                state::offset_of_utf16(
                    inner.bytes(),
                    inner.line_index(),
                    position.line,
                    position.character,
                )?
            }
            (Some(line), Some(column)) if column.is_number() => state::offset_of_utf16(
                inner.bytes(),
                inner.line_index(),
                u32::try_from(line.as_u64()?).ok()?,
                u32::try_from(column.as_u64()?).ok()?,
            )?,
            (Some(byte), _) => usize::try_from(byte.as_u64()?).ok()?,
            _ => 0,
        };
        let cassette = args
            .last()?
            .get("cassette")
            .and_then(Value::as_str)
            .map(std::path::PathBuf::from);
        let meaning = meaning::Model::new(&doc.low).at(offset)?;
        let index = self.index(&workspace).await;
        let (evidence, mut report, hint) = tokio::task::spawn_blocking(move || {
            let evidence = impact::Evidence::scan(&root, cassette.as_deref(), &index, &uri);
            let report = impact::impact_of(&index, uri.as_str(), &meaning, Some(&evidence));
            (evidence, report, refactor::hint_for(&index))
        })
        .await
        .ok()?;
        {
            let mut state = self.state.write().await;
            if state.generation() == generation {
                state.impact_cache = Some((generation, Arc::new(evidence)));
            } else {
                report
                    .warnings
                    .push("Documents changed during the scan; run Change Impact again.".into());
            }
        }
        let mut response = serde_json::to_value(&report).ok()?;
        response["summary"] = Value::String(report.summary());
        response["hint"] = json!(hint);
        Some(response)
    }

    pub(crate) async fn review_breaking(&self, args: &[Value]) -> Value {
        let selected = args
            .first()
            .and_then(Value::as_str)
            .and_then(|text| Uri::parse(text).ok());
        let (entries, base, progress, epoch) = {
            let state = self.state.read().await;
            let mut entries = Vec::new();
            if let Some(uri) = &selected {
                if state
                    .docs
                    .get(uri)
                    .is_some_and(|doc| matches!(doc.kind, DocKind::OpenApi | DocKind::Swagger))
                {
                    entries.push(uri.clone());
                }
            } else if args.is_empty() {
                entries.extend(
                    state
                        .docs
                        .iter()
                        .filter(|(_, document)| {
                            matches!(document.kind, DocKind::OpenApi | DocKind::Swagger)
                        })
                        .map(|(uri, _)| uri.clone()),
                );
                if let Some(workspace) = &state.workspace {
                    entries.extend(workspace.uris().into_iter().filter(|uri| {
                        !state.docs.contains_key(uri)
                            && workspace.get(uri).is_some_and(|handle| {
                                matches!(
                                    DocKind::of(uri, handle.doc()),
                                    DocKind::OpenApi | DocKind::Swagger
                                )
                            })
                    }));
                }
                entries.sort();
            }
            let config = selected.as_ref().map_or_else(
                || state.resolved.workspace(),
                |uri| state.resolved.for_uri(uri),
            );
            let base = config
                .settings
                .diff
                .baseline
                .clone()
                .unwrap_or_else(|| "HEAD~1".into());
            let progress = state
                .client_caps
                .as_ref()
                .and_then(|caps| caps.window.as_ref())
                .and_then(|window| window.work_done_progress)
                .unwrap_or_default();
            (entries, base, progress, state.cache_epoch())
        };
        let unavailable = |reason: &str| {
            json!({
                "status": "unknown", "breaking_changes": null, "baseline": base, "errors": [reason]
            })
        };
        let Some(first) = entries.first() else {
            return unavailable("Open the OpenAPI entry document before comparing revisions.");
        };
        for entry in &entries {
            if self.workspace_for(entry).await.is_none() {
                return unavailable("Could not load the current OpenAPI workspace.");
            }
        }
        let Some(current) = self.live_workspace(first).await else {
            return unavailable("Could not load the live contract and referenced documents.");
        };
        if progress {
            self.progress_begin("suspect.breaking", "Detecting breaking changes")
                .await;
        }
        let revision = base.clone();
        let mut report =
            tokio::task::spawn_blocking(move || compare(&revision, &current, &entries))
                .await
                .unwrap_or_else(|_| unavailable("The comparison did not complete."));
        if self.state.read().await.cache_epoch() != epoch {
            report = unavailable("Documents or settings changed during comparison; run it again.");
        }
        for error in report["errors"].as_array().into_iter().flatten() {
            self.client
                .log_message(MessageType::WARNING, error.as_str().unwrap_or_default())
                .await;
        }
        for finding in report["findings"].as_array().into_iter().flatten().take(20) {
            self.client
                .log_message(
                    MessageType::WARNING,
                    format!(
                        "{}:{}: {}",
                        finding["uri"].as_str().unwrap_or_default(),
                        finding["range"]["start"]["line"]
                            .as_u64()
                            .unwrap_or_default()
                            + 1,
                        finding["message"].as_str().unwrap_or_default()
                    ),
                )
                .await;
        }
        if progress {
            self.progress_end(
                "suspect.breaking",
                Some(format!(
                    "Comparison: {}",
                    report["status"].as_str().unwrap_or("unknown")
                )),
            )
            .await;
        }
        report
    }
}

fn compare(base: &str, current: &Arc<Workspace>, entries: &[Uri]) -> Value {
    let mut errors = Vec::new();
    let mut findings = Vec::new();
    let mut unknown = false;
    for uri in entries {
        let Some(path) = uri.as_path() else {
            errors.push(format!("{uri}: baseline comparisons require a local file"));
            continue;
        };
        let changes = commands::baseline::materialize(base, &path)
            .map_err(|error| error.to_string())
            .and_then(|snapshot| commands::compare_revisions(&snapshot, current, uri));
        match changes {
            Ok(changes) => {
                for change in changes {
                    unknown |= change.impact == Impact::Unknown;
                    findings.push(json!({
                        "uri": change.uri,
                        "range": change.range,
                        "impact": change.impact,
                        "severity": change.severity,
                        "message": change.message,
                    }));
                }
            }
            Err(error) => errors.push(format!("{uri}: {error}")),
        }
    }
    unknown |= !errors.is_empty();
    let status = if unknown {
        "unknown"
    } else if findings.is_empty() {
        "clean"
    } else {
        "findings"
    };
    json!({
        "status": status, "baseline": base, "breaking_changes": (!unknown).then_some(findings.len()),
        "findings": findings, "errors": errors,
    })
}
