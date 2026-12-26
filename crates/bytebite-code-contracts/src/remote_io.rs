use crate::RemoteScope;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoteFileEntry {
    pub name: String,
    pub directory: bool,
    #[ts(type = "number")]
    pub size: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoteIoActivity {
    pub device: String,
    pub session_id: String,
    pub id: String,
    pub label: String,
    pub kind: String,
    pub attached: bool,
    #[ts(type = "number")]
    pub offset: u64,
    #[ts(type = "number")]
    pub size: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum RemoteIoCall {
    TerminalOpen {
        session_id: String,
        label: String,
        cols: u16,
        rows: u16,
    },
    TerminalAttach {
        session_id: String,
        terminal_id: String,
    },
    TerminalRead {
        session_id: String,
        terminal_id: String,
        #[ts(type = "number")]
        offset: u64,
        /// Wait briefly for new bytes on an attached shell. Omit for history snapshots.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        wait: Option<bool>,
    },
    TerminalInput {
        session_id: String,
        terminal_id: String,
        data: String,
    },
    TerminalResize {
        session_id: String,
        terminal_id: String,
        cols: u16,
        rows: u16,
    },
    TerminalDetach {
        session_id: String,
        terminal_id: String,
    },
    TerminalClose {
        session_id: String,
        terminal_id: String,
    },
    TerminalList {
        session_id: String,
    },
    FileList {
        session_id: String,
        path: String,
        after: Option<String>,
    },
    FileInspect {
        session_id: String,
        path: String,
    },
    UploadStart {
        session_id: String,
        path: String,
        #[ts(type = "number")]
        size: u64,
        sha256: String,
        expected_version: Option<String>,
    },
    UploadChunk {
        session_id: String,
        transfer_id: String,
        #[ts(type = "number")]
        offset: u64,
        data: String,
    },
    UploadCommit {
        session_id: String,
        transfer_id: String,
    },
    DownloadStart {
        session_id: String,
        path: String,
    },
    DownloadChunk {
        session_id: String,
        transfer_id: String,
        #[ts(type = "number")]
        offset: u64,
    },
    TransferStatus {
        session_id: String,
        transfer_id: String,
        upload: bool,
    },
    TransferCancel {
        session_id: String,
        transfer_id: String,
        upload: bool,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum RemoteIoReply {
    Ok {},
    Terminal {
        terminal_id: String,
    },
    Terminals {
        items: Vec<RemoteIoActivity>,
    },
    Output {
        #[ts(type = "number")]
        offset: u64,
        #[ts(type = "number")]
        next_offset: u64,
        data: String,
        gap: bool,
        exited: bool,
    },
    File {
        version: Option<String>,
        #[ts(type = "number")]
        size: u64,
    },
    Transfer {
        path: String,
        transfer_id: String,
        #[ts(type = "number")]
        offset: u64,
        #[ts(type = "number")]
        size: u64,
        sha256: String,
    },
    Chunk {
        #[ts(type = "number")]
        offset: u64,
        #[ts(type = "number")]
        next_offset: u64,
        data: String,
    },
    Directory {
        items: Vec<RemoteFileEntry>,
        next: Option<String>,
    },
}
impl RemoteIoCall {
    pub fn session_id(&self) -> &str {
        match self {
            Self::TerminalOpen { session_id, .. }
            | Self::TerminalAttach { session_id, .. }
            | Self::TerminalRead { session_id, .. }
            | Self::TerminalInput { session_id, .. }
            | Self::TerminalResize { session_id, .. }
            | Self::TerminalDetach { session_id, .. }
            | Self::TerminalClose { session_id, .. }
            | Self::TerminalList { session_id, .. }
            | Self::FileList { session_id, .. }
            | Self::FileInspect { session_id, .. }
            | Self::UploadStart { session_id, .. }
            | Self::UploadChunk { session_id, .. }
            | Self::UploadCommit { session_id, .. }
            | Self::DownloadStart { session_id, .. }
            | Self::DownloadChunk { session_id, .. }
            | Self::TransferStatus { session_id, .. }
            | Self::TransferCancel { session_id, .. } => session_id,
        }
    }
    pub fn scope(&self) -> RemoteScope {
        match self {
            Self::FileList { .. }
            | Self::DownloadStart { .. }
            | Self::DownloadChunk { .. }
            | Self::TransferStatus { upload: false, .. }
            | Self::TransferCancel { upload: false, .. } => RemoteScope::FileRead,
            Self::FileInspect { .. }
            | Self::UploadStart { .. }
            | Self::UploadChunk { .. }
            | Self::UploadCommit { .. }
            | Self::TransferStatus { upload: true, .. }
            | Self::TransferCancel { upload: true, .. } => RemoteScope::FileWrite,
            Self::TerminalOpen { .. }
            | Self::TerminalAttach { .. }
            | Self::TerminalDetach { .. }
            | Self::TerminalRead { .. }
            | Self::TerminalInput { .. }
            | Self::TerminalList { .. }
            | Self::TerminalClose { .. }
            | Self::TerminalResize { .. } => RemoteScope::Terminal,
        }
    }
}
pub(crate) fn declarations(config: &ts_rs::Config) -> Vec<String> {
    vec![
        RemoteFileEntry::decl(config),
        RemoteIoActivity::decl(config),
        RemoteIoCall::decl(config),
        RemoteIoReply::decl(config),
    ]
}
