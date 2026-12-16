use base64::{Engine as _, engine::general_purpose::STANDARD};
use bytebite_code_provider::attached_input::{PreparedAttachment, attached_file_note};
use serde_json::{Value, json};

/// Format the content as separate native blocks. Only attached input changes the
/// Claude CLI's historical string envelope.
pub(crate) fn claude_content(text: &str, attachments: &[PreparedAttachment]) -> Value {
    if attachments.is_empty() {
        return json!(text);
    }
    let mut blocks = Vec::new();
    if !text.trim().is_empty() {
        blocks.push(json!({"type":"text","text":text}));
    }
    for attachment in attachments {
        match attachment {
            PreparedAttachment::File { name, path, .. } => {
                blocks.push(json!({
                    "type": "text",
                    "text": attached_file_note("file", name, path)
                }));
            }
            PreparedAttachment::Image {
                name,
                path,
                mime_type,
                bytes,
            } => {
                blocks.push(json!({
                    "type": "text",
                    "text": attached_file_note("image", name, path)
                }));
                blocks.push(json!({
                    "type": "image",
                    "source": {
                        "type": "base64",
                        "media_type": mime_type,
                        "data": STANDARD.encode(bytes)
                    }
                }));
            }
        }
    }
    Value::Array(blocks)
}
