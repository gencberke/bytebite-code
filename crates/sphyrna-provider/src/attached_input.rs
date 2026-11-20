use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

#[derive(Clone)]
pub enum PreparedAttachment {
    Text { name: String, text: String },
    Image { mime_type: String, bytes: Vec<u8> },
}

impl PreparedAttachment {
    fn document(name: &str, text: &str) -> String {
        format!("Attached file: {name}\n{text}")
    }
}

/// Format the content as separate native blocks. Only attached input changes the
/// Claude CLI's historical string envelope.
pub fn claude_content(text: &str, attachments: &[PreparedAttachment]) -> Value {
    if attachments.is_empty() {
        return json!(text);
    }
    let mut blocks = Vec::new();
    if !text.trim().is_empty() {
        blocks.push(json!({"type":"text","text":text}));
    }
    for attachment in attachments {
        blocks.push(match attachment {
            PreparedAttachment::Text { name, text } => {
                json!({"type":"text","text":PreparedAttachment::document(name, text)})
            }
            PreparedAttachment::Image { mime_type, bytes } => {
                json!({"type":"image","source":{"type":"base64","media_type":mime_type,"data":STANDARD.encode(bytes)}})
            }
        });
    }
    Value::Array(blocks)
}

pub fn codex_content(text: &str, attachments: &[PreparedAttachment]) -> Vec<Value> {
    let mut blocks = Vec::new();
    if !text.trim().is_empty() || attachments.is_empty() {
        blocks.push(json!({"type":"text","text":text,"text_elements":[]}));
    }
    for attachment in attachments {
        blocks.push(match attachment {
            PreparedAttachment::Text { name, text } => {
                json!({"type":"text","text":PreparedAttachment::document(name, text),"text_elements":[]})
            }
            PreparedAttachment::Image { mime_type, bytes } => {
                json!({"type":"image","url":format!("data:{mime_type};base64,{}", STANDARD.encode(bytes))})
            }
        });
    }
    blocks
}
