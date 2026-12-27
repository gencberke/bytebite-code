//! Trusted local window only. Passwords and one-time recovery codes must not
//! appear in Debug output. Device keys and session tokens stay in Rust.
use crate::{
    RemoteDirectorySnapshot, RemoteOperation, RemotePairRequest, RemoteResponse, RemoteScope,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum RemoteClientAction {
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
        code: String,
    },
    /// Reuse the sign-in of the key that accepts connections.
    Join,
    Request {
        host_id: String,
        scopes: Vec<RemoteScope>,
    },
    Rename {
        endpoint_id: String,
        label: String,
    },
    Forget {
        endpoint_id: String,
    },
    /// Tries one computer again now. The client otherwise connects to every
    /// computer that granted access and is online.
    Connect {
        host_id: String,
        grant_id: String,
    },
    Exchange {
        host_id: String,
        grant_id: String,
        operation: RemoteOperation,
    },
    SignOut,
}

#[derive(Clone, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoteClientStatus {
    pub origin: Option<String>,
    pub username: Option<String>,
    pub label: Option<String>,
    /// This computer's own name, offered before the first sign-in.
    pub suggested_label: Option<String>,
    pub client_id: Option<String>,
    pub message: Option<String>,
    pub snapshot: Option<RemoteDirectorySnapshot>,
    pub available: bool,
    /// One entry per computer that granted access.
    pub connections: Vec<RemoteClientConnection>,
}

#[derive(Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoteClientConnection {
    pub host_id: String,
    pub grant_id: String,
    pub connected: bool,
    /// Where the change stream of the current connection started.
    pub cursor: String,
    /// The computer itself refused the grant. Only an explicit connect retries.
    pub ended: bool,
    pub message: Option<String>,
    /// Capabilities negotiated with the current connection on protocol v2.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub features: Option<Vec<String>>,
}

#[derive(Clone, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum RemoteClientResult {
    Status {
        status: RemoteClientStatus,
    },
    Enabled {
        recovery_code: Option<String>,
    },
    RegistrationIncomplete {
        recovery_code: String,
        message: String,
    },
    GoogleStatus {
        enabled: bool,
    },
    GoogleAuthorization {
        url: String,
        #[ts(type = "number")]
        expires_at_ms: u64,
    },
    Pending {
        request: RemotePairRequest,
    },
    Response {
        response: RemoteResponse,
    },
    Ok,
}

pub(crate) fn declarations(config: &ts_rs::Config) -> Vec<String> {
    vec![
        RemoteClientAction::decl(config),
        RemoteClientStatus::decl(config),
        RemoteClientConnection::decl(config),
        RemoteClientResult::decl(config),
    ]
}
