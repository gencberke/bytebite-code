use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ListWorkspaceDirectoryRequest {
    pub session_id: String,
    pub path: String,
    pub cursor: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceDirectoryPage {
    pub session_id: String,
    pub workspace_binding: Option<String>,
    pub path: String,
    pub revision: Option<String>,
    pub entries: Vec<WorkspaceDirectoryEntry>,
    pub next_cursor: Option<String>,
    pub total_known: Option<u32>,
    pub outcome: WorkspaceDirectoryOutcome,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum WorkspaceDirectoryOutcome {
    Ready,
    SessionUnavailable,
    WorkspaceUnavailable,
    Missing,
    NotDirectory,
    OutsideWorkspace,
    FolderLimit,
    StaleCursor,
    TimedOut,
    IoError,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceDirectoryEntry {
    pub name: String,
    pub path: String,
    pub kind: WorkspaceDirectoryEntryKind,
    pub ignored: WorkspaceIgnoreState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum WorkspaceDirectoryEntryKind {
    Directory,
    File,
    Symlink,
    Deleted,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum WorkspaceIgnoreState {
    Ignored,
    NotIgnored,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReadWorkspaceFileRequest {
    /// Request line-oriented text instead of a delimited grid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub table_source: Option<bool>,
    /// SHA-256 of the original image whose verified preview the caller still holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub known_image_sha256: Option<String>,
    pub session_id: String,
    pub path: String,
    pub line: Option<u32>,
    pub end_line: Option<u32>,
    pub cursor: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceFileRead {
    pub session_id: String,
    pub workspace_binding: Option<String>,
    pub path: String,
    pub revision: Option<String>,
    #[ts(type = "number | null")]
    pub size_bytes: Option<u64>,
    pub content: WorkspaceFileContent,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum WorkspaceFileContent {
    TextComplete {
        text: String,
        start_byte: u32,
        end_byte: u32,
        start_line: u32,
        end_line: u32,
        total_lines: Option<u32>,
        eof: bool,
        clamped_line: Option<u32>,
        next_cursor: Option<String>,
    },
    TextWindow {
        text: String,
        start_line: u32,
        end_line: u32,
        eof: bool,
        partial_line: bool,
        clamped_line: Option<u32>,
        beyond_scan_limit: bool,
        limit_reason: WorkspaceTextLimit,
    },
    ImageUnchanged {
        source_sha256: String,
    },
    Image {
        source_sha256: String,
        mime_type: String,
        data_base64: String,
        width: u32,
        height: u32,
        animated: bool,
    },
    Preview {
        format: WorkspacePreviewFormat,
    },
    Table {
        rows: Vec<Vec<String>>,
        truncated: bool,
    },
    Binary,
    UnsupportedEncoding,
    UnsupportedImage {
        reason: WorkspaceImageFailure,
    },
    Symlink,
    Missing,
    OutsideWorkspace,
    IsDirectory,
    RestrictedPath,
    WorkspaceUnavailable,
    InvalidPosition,
    StaleCursor,
    TimedOut,
    IoError,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum WorkspacePreviewFormat {
    Audio,
    Video,
    Pdf,
    Docx,
    Xlsx,
    Pptx,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum WorkspaceTextLimit {
    SizeLimit,
    LineLimit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum WorkspaceImageFailure {
    Svg,
    EncodedLimit,
    PixelLimit,
    DecodeFailed,
}

/// An address that shows a linked HTML page once, or why there is none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PagePreview {
    Ready { url: String },
    TooLarge,
    Missing,
    Unavailable,
}

/// Literal relative names only. No file bytes, absolute paths or attachment handles.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceMentionIndex {
    pub files: Vec<String>,
    pub folders: Vec<String>,
    pub partial: bool,
}
