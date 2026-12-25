use bytebite_code_contracts::{ToolAction, ToolActionKind};
use bytebite_code_provider::tool_output::{json_text, readable};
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
            let mut input = json_text(arguments);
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
        .map(web_results);
    let text = |key: &str| action[key].as_str().filter(|text| !text.trim().is_empty());
    let action = match action["type"].as_str() {
        Some("openPage") => text("url").map(|url| ToolAction::new(ToolActionKind::Read, url, None)),
        Some("findInPage") => text("pattern").map(|pattern| {
            let target = match text("url") {
                Some(url) => format!("{pattern} in {url}"),
                None => pattern.to_owned(),
            };
            ToolAction::new(ToolActionKind::Search, &target, None)
        }),
        _ => None,
    };
    let mut work = work(title, status, output, previous);
    work.action = action.or_else(|| previous.and_then(|work| work.action.clone()));
    (ItemKind::WebSearch, input, Some(work))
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

/// Search results as a list to read: each title, its address and its excerpt.
fn web_results(results: &Value) -> String {
    let entries = results.as_array().map(Vec::as_slice).unwrap_or_default();
    let lines: Option<Vec<String>> = entries
        .iter()
        .map(|entry| {
            let lines: Vec<&str> = ["title", "url", "snippet"]
                .into_iter()
                .filter_map(|key| entry[key].as_str())
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .collect();
            (!lines.is_empty()).then(|| lines.join("\n"))
        })
        .collect();
    lines.map_or_else(|| json_text(results), |lines| lines.join("\n\n"))
}

fn mcp_output(native: &Value) -> Option<String> {
    let result = &native["result"];
    // A server that structures its result repeats it as text for people to read.
    let text = result["content"]
        .as_array()
        .filter(|blocks| !blocks.is_empty())
        .map(|_| readable(&result["content"]));
    let output = if result["structuredContent"].is_null() {
        text.or_else(|| result["content"].is_array().then(String::new))
    } else {
        text.or_else(|| Some(json_text(&result["structuredContent"])))
    };
    match (native["error"]["message"].as_str(), output) {
        (Some(error), Some(output)) if !output.is_empty() => Some(format!("{error}\n\n{output}")),
        (Some(error), _) => Some(error.into()),
        (None, output) => output,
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
            "results":[{"title":"Manual","url":"https://example.invalid/a","snippet":"How to start"},{"title":"Notes"}]
        });
        let started = web(&native, None, false);
        assert_eq!(started.1, "needle\nhttps://example.invalid\nroot query");
        assert_eq!(started.2.as_ref().unwrap().status, WorkStatus::Running);
        let completed = web(&native, Some(&started), true);
        let fallback = web(&json!({"query":""}), Some(&completed), false);
        let work = fallback.2.unwrap();
        assert_eq!(work.status, WorkStatus::Succeeded);
        assert_eq!(work.title, "needle");
        assert_eq!(
            work.output,
            "Manual\nhttps://example.invalid/a\nHow to start\n\nNotes"
        );
        let action = work.action.unwrap();
        assert_eq!(action.kind, ToolActionKind::Search);
        assert_eq!(action.target, "needle in https://example.invalid");
    }

    #[test]
    fn a_structured_result_reads_as_the_text_its_server_wrote() {
        let result = json!({"status":"completed","result":{
            "structuredContent":{"count":2},
            "content":[{"type":"text","text":"2 issues found"}]
        }});
        assert_eq!(mcp(&result, None, true).2.unwrap().output, "2 issues found");
        let bare =
            json!({"status":"completed","result":{"structuredContent":{"count":2},"content":[]}});
        assert_eq!(mcp(&bare, None, true).2.unwrap().output, r#"{"count":2}"#);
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
