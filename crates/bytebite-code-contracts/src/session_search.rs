//! A search is a read. Opening a chosen Session remains a separate action.
use super::HistoryTextRef;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionSearchQuery {
    pub query: String,
    /// The Session shown in this window, omitted only from Recent.
    pub active_session_id: Option<String>,
    /// Previous choice for this query in the palette, if any.
    pub picked_session_id: Option<String>,
}

/// Half-open UTF-16 range in the returned title or snippet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SearchRange {
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionTitleMatch {
    pub session_id: String,
    pub title: String,
    pub title_matches: Vec<SearchRange>,
    pub recent_at_ms: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum MessageAuthor {
    User,
    Assistant,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionMessageMatch {
    pub session_id: String,
    pub turn_id: String,
    /// The history Item id, scoped by Session and Turn.
    pub message_id: String,
    pub text_ref: HistoryTextRef,
    pub author: MessageAuthor,
    pub created_at_ms: f64,
    pub snippet: String,
    pub snippet_matches: Vec<SearchRange>,
    /// Literal text for Find at this message, preserving displayed spelling.
    pub find_query: String,
}

/// Resolve Project, title and live state from the same connected Session list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionSearchResults {
    pub epoch: String,
    pub sequence: u32,
    pub query: String,
    pub sessions: Vec<SessionTitleMatch>,
    pub messages: Vec<SessionMessageMatch>,
}

/// Occurrences are zero-based within a history Item, even across text chunks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionFindPosition {
    pub item_id: String,
    pub occurrence: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionFindQuery {
    pub session_id: String,
    pub query: String,
    /// Reading position, previous selection or the palette's message.
    pub start: Option<SessionFindPosition>,
    /// Set for a palette jump. An obsolete match must not select another Item.
    pub expected_text: Option<HistoryTextRef>,
    /// Relative movement, with wraparound. Zero selects or refreshes.
    pub offset: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionFindTarget {
    pub turn_id: String,
    pub position: SessionFindPosition,
    pub text_ref: HistoryTextRef,
    /// Zero-based across all matching Items.
    pub index: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionFindResults {
    pub epoch: String,
    pub sequence: u32,
    pub session_id: String,
    pub query: String,
    pub total_matches: u32,
    pub target: Option<SessionFindTarget>,
}
