use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use sphyrna_provider::attached_input::{PreparedAttachment, attached_file_text};

pub(crate) fn codex_content(text: &str, attachments: &[PreparedAttachment]) -> Vec<Value> {
    let mut blocks = Vec::new();
    if !text.trim().is_empty() || attachments.is_empty() {
        blocks.push(json!({"type":"text","text":text,"text_elements":[]}));
    }
    for attachment in attachments {
        blocks.push(match attachment {
            PreparedAttachment::Text { name, text } => {
                json!({"type":"text","text":attached_file_text(name, text),"text_elements":[]})
            }
            PreparedAttachment::Image { mime_type, bytes } => {
                json!({"type":"image","url":format!("data:{mime_type};base64,{}", STANDARD.encode(bytes))})
            }
        });
    }
    blocks
}
