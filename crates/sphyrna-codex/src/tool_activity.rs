use serde_json::Value;

use super::{ItemKind, ItemProjection, WorkItem, WorkStatus, cap_output};

pub(super) fn mcp(
    native: &Value,
    prior: Option<&ItemProjection>,
    completed: bool,
) -> ItemProjection {
    let prior = prior.filter(|item| item.0 == ItemKind::McpToolCall);
    let previous = prior.and_then(|item| item.2.as_ref());
    let name = [native["server"].as_str(), native["tool"].as_str()]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(".");
    let title = if name.is_empty() {
        previous.map_or_else(|| "MCP tool".into(), |work| work.title.clone())
    } else {
        name
    };
    let input = native
        .get("arguments")
        .map(|arguments| {
            let mut input = readable_json(arguments);
            let dropped = cap_output(&mut input);
            if dropped > 0 {
                input.insert_str(0, &format!("[{dropped} earlier argument bytes omitted]\n"));
            }
            input
        })
        .or_else(|| prior.map(|item| item.1.clone()))
        .unwrap_or_default();
    let status = match native["status"].as_str() {
        Some("completed") => WorkStatus::Succeeded,
        Some("failed") => WorkStatus::Failed,
        Some("inProgress") if !completed => WorkStatus::Running,
        _ if completed => WorkStatus::Unconfirmed,
        _ => previous.map_or(WorkStatus::Running, |work| work.status),
    };
    let output = mcp_output(native);
    (
        ItemKind::McpToolCall,
        input,
        Some(work(title, status, output, previous)),
    )
}

pub(super) fn web(
    native: &Value,
    prior: Option<&ItemProjection>,
    completed: bool,
) -> ItemProjection {
    let prior = prior.filter(|item| item.0 == ItemKind::WebSearch);
    let previous = prior.and_then(|item| item.2.as_ref());
    let action = &native["action"];
    let mut patterns = Vec::new();
    match action["type"].as_str() {
        Some("search") => {
            if let Some(queries) = action["queries"].as_array() {
                patterns.extend(queries.iter().filter_map(Value::as_str));
            }
            patterns.extend(action["query"].as_str());
        }
        Some("openPage") => patterns.extend(action["url"].as_str()),
        Some("findInPage") => {
            patterns.extend(action["pattern"].as_str());
            patterns.extend(action["url"].as_str());
        }
        _ => {}
    }
    patterns.extend(native["query"].as_str());
    let mut seen = std::collections::HashSet::new();
    patterns.retain(|pattern| !pattern.trim().is_empty() && seen.insert(*pattern));
    let title = patterns.first().map_or_else(
        || previous.map_or_else(|| "Web search".into(), |work| work.title.clone()),
        |pattern| (*pattern).to_owned(),
    );
    let input = if patterns.is_empty() {
        prior.map_or_else(String::new, |item| item.1.clone())
    } else {
        patterns.join("\n")
    };
    let status = if completed {
        WorkStatus::Succeeded
    } else {
        previous.map_or(WorkStatus::Running, |work| work.status)
    };
    let output = native
        .get("results")
        .filter(|results| results.is_array())
        .map(readable_json);
    (
        ItemKind::WebSearch,
        input,
        Some(work(title, status, output, previous)),
    )
}

fn work(
    title: String,
    status: WorkStatus,
    output: Option<String>,
    previous: Option<&WorkItem>,
) -> WorkItem {
    let (output, output_dropped_bytes) = match output {
        Some(mut output) => {
            let dropped = cap_output(&mut output);
            (output, dropped)
        }
        None => previous
            .map(|work| (work.output.clone(), work.output_dropped_bytes))
            .unwrap_or_default(),
    };
    WorkItem {
        title,
        status,
        output,
        output_dropped_bytes,
        action: None,
        changes: vec![],
    }
}

fn mcp_output(native: &Value) -> Option<String> {
    let result = &native["result"];
    let output = if result["structuredContent"].is_null() {
        result["content"].as_array().map(|blocks| {
            blocks
                .iter()
                .map(|block| {
                    if block["type"] == "text"
                        && let Some(text) = block["text"].as_str()
                    {
                        return text.to_owned();
                    }
                    readable_json(block)
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
    } else {
        Some(readable_json(&result["structuredContent"]))
    };
    match (native["error"]["message"].as_str(), output) {
        (Some(error), Some(output)) if !output.is_empty() => Some(format!("{error}\n\n{output}")),
        (Some(error), _) => Some(error.into()),
        (None, output) => output,
    }
}

fn readable_json(value: &Value) -> String {
    if let Some(text) = value.as_str() {
        return text.into();
    }
    let mut visible = value.clone();
    omit_mcp_assets(&mut visible);
    visible.to_string()
}

fn omit_mcp_assets(value: &mut Value) {
    if let Some(entries) = value.as_array_mut() {
        for entry in entries {
            omit_mcp_assets(entry);
        }
    } else if let Some(object) = value.as_object_mut() {
        match object.get("type").and_then(Value::as_str) {
            Some("image" | "audio") => {
                if let Some(data) = object.get_mut("data") {
                    *data = Value::String("[Binary content omitted]".into());
                }
            }
            Some("resource") => {
                if let Some(blob) = object
                    .get_mut("resource")
                    .and_then(|resource| resource.get_mut("blob"))
                {
                    *blob = Value::String("[Binary content omitted]".into());
                }
            }
            _ => {}
        }
        for entry in object.values_mut() {
            omit_mcp_assets(entry);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn mcp_keeps_a_reported_error_and_omits_binary_data_and_protocol_metadata() {
        let started = mcp(
            &json!({"server":"docs","tool":"lookup","status":"inProgress","arguments":{"query":"sessions"}}),
            None,
            false,
        );
        let completed = mcp(
            &json!({
                "status":"failed", "error":{"message":"Permission expired"},
                "result":{
                    "content":[
                        {"type":"text", "text":"Partial response"},
                        {"type":"image", "data":"fixture-image-base64", "mimeType":"image/png"},
                        {"type":"resource","resource":{"uri":"file:///fixture","blob":"fixture-resource-base64"}}
                    ],
                    "_meta":{"internal":"private metadata"}
                }
            }),
            Some(&started),
            true,
        );
        assert_eq!(started.2.unwrap().status, WorkStatus::Running);
        assert_eq!(completed.1, r#"{"query":"sessions"}"#);
        let work = completed.2.unwrap();
        assert_eq!(work.title, "docs.lookup");
        assert_eq!(work.status, WorkStatus::Failed);
        assert!(
            work.output
                .starts_with("Permission expired\n\nPartial response")
        );
        assert!(work.output.contains("[Binary content omitted]"));
        assert!(!work.output.contains("fixture-image-base64"));
        assert!(!work.output.contains("fixture-resource-base64"));
        assert!(!work.output.contains("private metadata"));
    }

    #[test]
    fn web_requires_item_completion_to_report_success() {
        let native = json!({
            "query":"root query",
            "action":{"type":"findInPage","pattern":"needle","url":"https://example.invalid"},
            "results":[{"title":"Manual"}]
        });
        let started = web(&native, None, false);
        assert_eq!(started.1, "needle\nhttps://example.invalid\nroot query");
        assert_eq!(started.2.as_ref().unwrap().status, WorkStatus::Running);
        let completed = web(&native, Some(&started), true);
        let fallback = web(&json!({"query":""}), Some(&completed), false);
        let work = fallback.2.unwrap();
        assert_eq!(work.status, WorkStatus::Succeeded);
        assert_eq!(work.title, "needle");
        assert_eq!(work.output, r#"[{"title":"Manual"}]"#);
    }

    #[test]
    fn structured_output_keeps_the_existing_utf8_bounded_tail() {
        let limit = super::super::OUTPUT_LIMIT;
        let content = format!("é{}TAIL", "x".repeat(limit - 5));
        let (_, _, work) = mcp(
            &json!({"status":"completed","result":{"structuredContent": content}}),
            None,
            true,
        );
        let work = work.unwrap();
        assert_eq!(work.output.len(), limit - 1);
        assert_eq!(work.output_dropped_bytes, 2);
        assert!(work.output.ends_with("TAIL"));
    }

    #[test]
    fn mcp_arguments_keep_a_bounded_tail_and_show_that_bytes_were_omitted() {
        let limit = super::super::OUTPUT_LIMIT;
        let arguments = format!("é{}tail", "x".repeat(limit));
        let (_, text, _) = mcp(&json!({"arguments": arguments}), None, false);
        let (marker, tail) = text.split_once('\n').unwrap();
        assert_eq!(marker, "[6 earlier argument bytes omitted]");
        assert_eq!(tail.len(), limit);
        assert!(tail.ends_with("tail"));
    }
}
