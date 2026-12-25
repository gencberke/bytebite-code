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

/// A value as JSON, or as itself when it is text, with binary data left out.
pub fn json_text(value: &Value) -> String {
    if let Some(text) = value.as_str() {
        return text.into();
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
    fn other_values_stay_json_without_binary_data() {
        assert_eq!(readable(&json!([1, {"a": "b"}])), r#"[1,{"a":"b"}]"#);
        let nested = json!({"page":{"type":"image","data":"aW1hZ2U="}});
        assert!(!readable(&nested).contains("aW1hZ2U="));
        assert_eq!(readable(&json!([])), "[]");
    }
}
