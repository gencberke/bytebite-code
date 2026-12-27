//! Peer messages are separate from desktop commands. The transport, never a
//! client's message, determines the device key and connection identity.
use super::{
    RemoteAgentCall, RemoteAgentReply, RemoteDirectoryDevice, RemoteIoActivity, RemoteIoCall,
    RemoteIoReply, RemotePairRequest,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum RemoteScope {
    Read,
    Operate,
    Respond,
    FileRead,
    FileWrite,
    Terminal,
    Import,
}

impl RemoteScope {
    /// Every grant includes read. Starting from a provider transcript also
    /// needs explicit permission to start sessions on this machine.
    pub fn valid_set(scopes: &[Self]) -> bool {
        scopes.contains(&Self::Read)
            && (!scopes.contains(&Self::Import) || scopes.contains(&Self::Operate))
            && scopes
                .iter()
                .enumerate()
                .all(|(i, s)| !scopes[..i].contains(s))
    }
}

#[derive(Clone, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum RemoteOperation {
    Hello,
    Wait { cursor: String },
    OpenNotification { reference: String },
    Agent { call: RemoteAgentCall },
    Io { call: RemoteIoCall },
}

impl RemoteOperation {
    pub fn scope(&self) -> RemoteScope {
        match self {
            Self::Hello | Self::Wait { .. } | Self::OpenNotification { .. } => RemoteScope::Read,
            Self::Agent { call } => call.scope(),
            Self::Io { call } => call.scope(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoteFrame {
    pub version: u8,
    pub account_id: String,
    pub host_id: String,
    pub grant_id: String,
    pub operation: RemoteOperation,
}

#[derive(Clone, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum RemoteResponse {
    Ready {
        version: u8,
        cursor: String,
        host_id: String,
        scopes: Vec<RemoteScope>,
        /// Negotiated on protocol v2. Omitted on v1 so old peers see the same response.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        features: Option<Vec<String>>,
    },
    Changed {
        cursor: String,
        /// None requires a complete reload. IDs alone never grant access.
        session_ids: Option<Vec<String>>,
    },
    Notification {
        session_id: String,
    },
    Agent {
        reply: RemoteAgentReply,
    },
    Io {
        reply: RemoteIoReply,
    },
    Denied,
    Incompatible,
    Error {
        message: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoteGrant {
    pub client_id: String,
    pub label: String,
    pub request_id: String,
    pub scopes: Vec<RemoteScope>,
    /// Host-local consent for Session management on this exact request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub session_controls: Option<bool>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum RemoteHostMode {
    Off,
    Connecting,
    Online,
    Unavailable,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RemoteHostStatus {
    pub mode: RemoteHostMode,
    pub message: Option<String>,
    pub origin: Option<String>,
    pub label: Option<String>,
    pub username: Option<String>,
    pub host_id: Option<String>,
    pub grants: Vec<RemoteGrant>,
    pub connected: Vec<String>,
    pub devices: Vec<RemoteDirectoryDevice>,
    pub pending: Vec<RemotePairRequest>,
    pub activity: Vec<RemoteIoActivity>,
    pub pending_revocations: u32,
}

// Only the trusted local application window can send these commands. No Debug
// impl: enrollment messages contain a password or a one-time recovery code.
#[derive(Clone, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum RemoteHostAction {
    Status,
    /// Accept connections. The computer's one sign-in vouches for this key.
    Allow,
    Resume,
    Disable,
    SignOut,
    Decide {
        request_id: String,
        client_id: String,
        digits: String,
        approve: bool,
        scopes: Vec<RemoteScope>,
        /// Explicit local consent for Session management when Operate is chosen.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        session_controls: Option<bool>,
    },
    /// Grant or retract local Session management consent on one exact grant.
    SetSessionControls {
        client_id: String,
        request_id: String,
        allow: bool,
    },
    Revoke {
        client_id: String,
    },
    StopActivity {
        id: String,
    },
}

#[derive(Clone, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum RemoteHostResult {
    Status { status: Box<RemoteHostStatus> },
    Ok,
}

pub(crate) fn declarations(config: &ts_rs::Config) -> Vec<String> {
    vec![
        RemoteScope::decl(config),
        RemoteOperation::decl(config),
        RemoteFrame::decl(config),
        RemoteResponse::decl(config),
        RemoteGrant::decl(config),
        RemoteHostMode::decl(config),
        RemoteHostStatus::decl(config),
        RemoteHostAction::decl(config),
        RemoteHostResult::decl(config),
    ]
}
