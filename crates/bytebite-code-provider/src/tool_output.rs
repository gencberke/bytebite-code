//! Tool results as text a reader can follow. MCP and provider APIs wrap plain text in
//! content blocks, and image blocks carry their whole file as base64.
use serde_json::Value;

/// The text of a tool result: a string as it is, content blocks as their text and
/// anything else as JSON without binary data.
pub fn readable(result: &Value) -> String {
    match result {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Array(blocks) if !blocks.is_empty() && blocks.iter().all(is_block) => {
            blocks.iter().map(block_text).collect::<Vec<_>>().join("\n")
        }
        other => json_text(other),
    }
}

/// An MCP result. Its text alone is enough only when it repeats the structured result,
/// as servers are asked to do; otherwise both are kept.
pub fn mcp_result(result: &Value) -> Option<String> {
    let blocks = result["content"].as_array();
    let text = blocks
        .filter(|blocks| !blocks.is_empty())
        .map(|_| readable(&result["content"]));
    let structured = &result["structuredContent"];
    if structured.is_null() {
        return text.or_else(|| blocks.map(|_| String::new()));
    }
    let structured_text = json_text(structured);
    Some(match text {
        Some(text)
            if serde_json::from_str::<Value>(&text).is_ok_and(|same| same == *structured) =>
        {
            if has_binary(structured) {
                structured_text
            } else {
                text
            }
        }
        Some(text) if text != structured_text => format!("{text}\n\n{structured_text}"),
        _ => structured_text,
    })
}

/// Whether a value is an MCP result and nothing more, so reading it loses no field.
pub fn is_mcp_result(value: &Value) -> bool {
    value["content"]
        .as_array()
        .is_some_and(|blocks| blocks.iter().all(is_block))
        && value.as_object().is_some_and(|fields| {
            fields.keys().all(|key| {
                matches!(
                    key.as_str(),
                    "content" | "structuredContent" | "isError" | "_meta"
                )
            })
        })
}

/// A value as JSON, or as itself when it is text, with binary data left out.
pub fn json_text(value: &Value) -> String {
    if let Some(text) = value.as_str() {
        return text.into();
    }
    if !has_binary(value) {
        return value.to_string();
    }
    let mut visible = value.clone();
    omit_binary(&mut visible);
    visible.to_string()
}

fn is_block(value: &Value) -> bool {
    match value["type"].as_str() {
        Some("text") => value["text"].is_string(),
        Some("image" | "audio" | "resource" | "resource_link" | "tool_reference") => true,
        _ => false,
    }
}

fn block_text(block: &Value) -> String {
    let named = |name: &str| block[name].as_str().map(str::to_owned);
    match block["type"].as_str() {
        Some("text") => named("text"),
        Some("image") => Some("[Image]".into()),
        Some("audio") => Some("[Audio]".into()),
        Some("tool_reference") => named("tool_name"),
        Some("resource") => block["resource"]["text"].as_str().map(str::to_owned),
        _ => None,
    }
    .unwrap_or_else(|| json_text(block))
}

fn has_binary(value: &Value) -> bool {
    if let Some(entries) = value.as_array() {
        entries.iter().any(has_binary)
    } else if let Some(object) = value.as_object() {
        let local = match object.get("type").and_then(Value::as_str) {
            Some("image" | "audio" | "base64") => object.contains_key("data"),
            Some("resource") => object
                .get("resource")
                .and_then(Value::as_object)
                .is_some_and(|resource| resource.contains_key("blob")),
            _ => false,
        };
        local || object.values().any(has_binary)
    } else {
        false
    }
}

fn omit_binary(value: &mut Value) {
    if let Some(entries) = value.as_array_mut() {
        for entry in entries {
            omit_binary(entry);
        }
    } else if let Some(object) = value.as_object_mut() {
        let omitted = || Value::String("[Binary content omitted]".into());
        match object.get("type").and_then(Value::as_str) {
            Some("image" | "audio" | "base64") => {
                if let Some(data) = object.get_mut("data") {
                    *data = omitted();
                }
            }
            Some("resource") => {
                if let Some(blob) = object
                    .get_mut("resource")
                    .and_then(|resource| resource.get_mut("blob"))
                {
                    *blob = omitted();
                }
            }
            _ => {}
        }
        for entry in object.values_mut() {
            omit_binary(entry);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn content_blocks_read_as_their_text_and_images_leave_no_data() {
        let result = json!([
            {"type":"text","text":"first\nsecond"},
            {"type":"image","source":{"type":"base64","media_type":"image/png","data":"aW1hZ2U="}},
            {"type":"tool_reference","tool_name":"WebSearch"}
        ]);
        assert_eq!(readable(&result), "first\nsecond\n[Image]\nWebSearch");
        assert_eq!(readable(&json!("plain")), "plain");
        assert_eq!(readable(&Value::Null), "");
    }

    #[test]
    fn an_mcp_result_keeps_structured_data_its_text_does_not_repeat() {
        let result = |text: &str| json!({"structuredContent":{"count":2},"content":[{"type":"text","text":text}]});
        assert_eq!(
            mcp_result(&result(r#"{ "count": 2 }"#)).unwrap(),
            r#"{ "count": 2 }"#
        );
        assert_eq!(
            mcp_result(&result("2 issues")).unwrap(),
            "2 issues\n\n{\"count\":2}"
        );
        assert!(is_mcp_result(&result("x")));
        assert!(!is_mcp_result(
            &json!({"path":"a","content":["l1"],"total":5})
        ));
        assert!(!is_mcp_result(
            &json!({"content":[{"type":"text","text":"a"}],"total":5})
        ));
    }

    #[test]
    fn duplicate_mcp_text_does_not_restore_omitted_binary_data() {
        let structured = json!({"page":{"type":"image","data":"aW1hZ2U="},"count":2});
        let result = json!({"structuredContent":structured,"content":[{"type":"text","text":structured.to_string()}]});
        let output = mcp_result(&result).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&output).unwrap(),
            json!({"page":{"type":"image","data":"[Binary content omitted]"},"count":2})
        );
    }

    #[test]
    fn other_values_stay_json_without_binary_data() {
        assert_eq!(readable(&json!([1, {"a": "b"}])), r#"[1,{"a":"b"}]"#);
        let nested = json!({"page":{"type":"image","data":"aW1hZ2U="}});
        assert!(!readable(&nested).contains("aW1hZ2U="));
        assert_eq!(readable(&json!([])), "[]");
    }
}
