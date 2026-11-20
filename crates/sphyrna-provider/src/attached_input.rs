#[derive(Clone)]
pub enum PreparedAttachment {
    Text { name: String, text: String },
    Image { mime_type: String, bytes: Vec<u8> },
}

/// The text block every adapter sends for an attached document.
pub fn attached_file_text(name: &str, text: &str) -> String {
    format!("Attached file: {name}\n{text}")
}
