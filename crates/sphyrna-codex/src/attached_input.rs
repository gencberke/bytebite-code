use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use sphyrna_provider::attached_input::{PreparedAttachment, attached_file_note};

pub(crate) fn codex_content(text: &str, attachments: &[PreparedAttachment]) -> Vec<Value> {
    let mut blocks = Vec::new();
    if !text.trim().is_empty() || attachments.is_empty() {
        blocks.push(json!({"type":"text","text":text,"text_elements":[]}));
    }
    for attachment in attachments {
        match attachment {
            PreparedAttachment::File { name, path, .. } => {
                blocks.push(json!({
                    "type": "text",
                    "text": attached_file_note("file", name, path),
                    "text_elements": []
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
                    "text": attached_file_note("image", name, path),
                    "text_elements": []
                }));
                blocks.push(json!({
                    "type": "image",
                    "url": format!("data:{mime_type};base64,{}", STANDARD.encode(bytes))
                }));
            }
        }
    }
    blocks
}
