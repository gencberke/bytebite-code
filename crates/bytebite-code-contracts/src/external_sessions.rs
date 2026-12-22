use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExternalSessions {
    pub entries: Vec<ExternalSession>,
    pub skipped: usize,
    pub duplicates: usize,
    pub partial: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExternalSession {
    pub conversation_id: String,
    pub title: String,
    #[ts(type = "number")]
    pub modified_ms: i64,
    pub messages: usize,
    pub omitted: usize,
    pub revision: String,
    pub resumable: bool,
}

/// Kept separate from a confirmed reference so automatic work cannot claim an import.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExternalOrigin {
    pub conversation_id: String,
    pub revision: String,
    pub resumable: bool,
}
