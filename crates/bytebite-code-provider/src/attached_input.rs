use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreparedAttachment {
    File {
        name: String,
        path: PathBuf,
        mime_type: String,
    },
    Image {
        name: String,
        path: PathBuf,
        mime_type: String,
        bytes: Vec<u8>,
    },
}

/// The saved-path reference every adapter sends for an attached file or image.
pub fn attached_file_note(kind: &str, name: &str, path: &Path) -> String {
    format!(
        "[Attached {kind} \"{name}\" is saved at: {}]",
        path.display()
    )
}
