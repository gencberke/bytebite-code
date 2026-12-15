//! A prompt and its attachments as ACP content blocks.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use bytebite_code_provider::attached_input::{PreparedAttachment, attached_file_note};
use serde_json::{Value, json};

/// The prompt as content blocks: the text, then each attachment as its
/// saved-path note, with the image itself after an image's note.
pub fn prompt_blocks(text: &str, attachments: &[PreparedAttachment]) -> Vec<Value> {
    let mut blocks = vec![];
    if !text.trim().is_empty() || attachments.is_empty() {
        blocks.push(json!({"type": "text", "text": text}));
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
                    "mimeType": mime_type,
                    "data": STANDARD.encode(bytes)
                }));
            }
        }
    }
    blocks
}
