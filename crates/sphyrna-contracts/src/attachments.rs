use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum MessageAttachmentKind {
    Text,
    Image,
    Pdf,
    Docx,
    File,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MessageAttachment {
    pub id: String,
    pub name: String,
    pub mime_type: String,
    pub kind: MessageAttachmentKind,
    pub size_bytes: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum MessageAttachmentInput {
    SelectedPath { path: String },
    Bytes { name: String, data_base64: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum AttachedMessageTarget {
    Draft {
        expected_draft_revision: Option<String>,
    },
    Session {
        session_id: String,
    },
    Queue {
        session_id: String,
        model_selection: super::ModelSelection,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MessageAttachmentContent {
    pub attachment: MessageAttachment,
    pub data_base64: String,
    pub text_preview: Option<String>,
}
