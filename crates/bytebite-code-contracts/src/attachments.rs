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

impl MessageAttachment {
    /// Only these image formats are sent to the provider as image blocks.
    pub fn sends_as_image(&self) -> bool {
        self.kind == MessageAttachmentKind::Image
            && matches!(
                self.mime_type.as_str(),
                "image/gif" | "image/jpeg" | "image/png" | "image/webp"
            )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum MessageAttachmentInput {
    /// A file of a message already saved in the draft's Session.
    SavedMessage {
        item_id: String,
        attachment_id: String,
    },
    SelectedPath {
        path: String,
    },
    Bytes {
        name: String,
        data_base64: String,
    },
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
    Steer {
        session_id: String,
        expected_turn_id: String,
        expected_provider_instance: String,
    },
    Queue {
        /// Queue from the Stopping composer waits for Resume, even after this Turn settles.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        stopping_turn_id: Option<String>,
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionAttachmentPage {
    pub entries: Vec<(String, MessageAttachment)>,
    pub total: u32,
}
