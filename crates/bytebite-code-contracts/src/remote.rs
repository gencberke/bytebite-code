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
    Enable {
        origin: String,
        label: String,
        username: String,
        password: String,
        register: bool,
    },
    GoogleStatus {
        origin: String,
    },
    GoogleBegin {
        origin: String,
    },
    GoogleEnable {
        origin: String,
        label: String,
        poll_secret: String,
        code: String,
    },
    Resume,
    Disable,
    SignOut,
    Invite,
    Decide {
        request_id: String,
        client_id: String,
        digits: String,
        approve: bool,
        scopes: Vec<RemoteScope>,
    },
    Revoke {
        client_id: String,
    },
    Suspend {
        endpoint_id: String,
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
    RegistrationIncomplete {
        recovery_code: String,
        message: String,
    },
    GoogleStatus {
        enabled: bool,
    },
    GoogleAuthorization {
        url: String,
        poll_secret: String,
        #[ts(type = "number")]
        expires_at_ms: u64,
    },
    Status {
        status: RemoteHostStatus,
    },
    Enabled {
        recovery_code: Option<String>,
    },
    Invitation {
        code: String,
        host_id: String,
        #[ts(type = "number")]
        expires_at_ms: u64,
    },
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
