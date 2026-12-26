use crate::RemoteScope;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum RemoteRole {
    Host,
    Client,
}

/// What a device looks like in a list. It never changes what the device may do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum RemoteDeviceKind {
    Desktop,
    Laptop,
    Phone,
    Tablet,
    Browser,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum RemoteProofPurpose {
    Enroll,
    Renew,
}

#[derive(Clone, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum RemoteDirectoryCall {
    Register {
        username: String,
        password: String,
    },
    Login {
        username: String,
        password: String,
    },
    Recover {
        username: String,
        recovery_code: String,
        new_password: String,
    },
    Challenge {
        account_id: String,
        endpoint_id: String,
        role: RemoteRole,
        purpose: RemoteProofPurpose,
    },
    Prove {
        challenge: String,
        signature: String,
        label: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        device_kind: Option<RemoteDeviceKind>,
    },
    /// A one-time sign-in for this device's other key, so one computer that
    /// both opens others and accepts connections signs in once.
    Companion,
    Rename {
        endpoint_id: String,
        label: String,
    },
    /// Ask a computer on the same account for access. Only that computer can
    /// approve, after its owner compares the digits.
    Request {
        host_id: String,
        scopes: Vec<RemoteScope>,
    },
    Sync,
    Invite,
    Redeem {
        code: String,
        scopes: Vec<RemoteScope>,
    },
    Decide {
        request_id: String,
        approve: bool,
        scopes: Vec<RemoteScope>,
    },
    Revoke {
        client_id: String,
    },
    Suspend {
        endpoint_id: String,
    },
    Forget {
        endpoint_id: String,
    },
    Preferences {
        version: u32,
        language: String,
        theme: String,
    },
    GoogleStatus,
    GoogleBegin {
        link_password: Option<String>,
    },
    GoogleFinish {
        poll_secret: String,
        code: String,
    },
    GoogleUnlink {
        password: String,
    },
    PushKey,
    Subscribe {
        endpoint: String,
        p256dh: String,
        auth: String,
    },
    Unsubscribe,
    Notify {
        client_id: String,
        reference: String,
        category: RemotePushCategory,
        event_id: String,
    },
    Logout,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoteDirectoryDevice {
    pub endpoint_id: String,
    /// Shared by the keys of one device. Absent for clients of the first API.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub device_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kind: Option<RemoteDeviceKind>,
    pub role: RemoteRole,
    pub label: String,
    pub suspended: bool,
    pub online: bool,
    #[ts(type = "number")]
    pub last_seen_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoteDirectoryBinding {
    pub host_id: String,
    pub client_id: String,
    pub request_id: String,
    pub scopes: Vec<RemoteScope>,
    pub active: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemotePairRequest {
    pub request_id: String,
    pub host_id: String,
    pub client_id: String,
    pub label: String,
    pub digits: String,
    pub scopes: Vec<RemoteScope>,
    #[ts(type = "number")]
    pub expires_at_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoteDirectorySnapshot {
    pub account_id: String,
    pub username: String,
    pub devices: Vec<RemoteDirectoryDevice>,
    pub pending: Vec<RemotePairRequest>,
    pub bindings: Vec<RemoteDirectoryBinding>,
    pub version: u32,
    pub language: String,
    pub theme: String,
    #[ts(type = "number")]
    pub lease_until_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum RemoteDirectoryError {
    Invalid,
    Unauthorized,
    Forbidden,
    Conflict,
    Expired,
    RateLimited,
    Unavailable,
}

#[derive(Clone, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum RemoteDirectoryReply {
    Account {
        account_id: String,
        token: String,
        recovery_code: Option<String>,
    },
    Challenge {
        challenge: String,
    },
    Session {
        token: String,
        snapshot: RemoteDirectorySnapshot,
    },
    Snapshot {
        snapshot: RemoteDirectorySnapshot,
    },
    Invitation {
        code: String,
        host_id: String,
        #[ts(type = "number")]
        expires_at_ms: u64,
    },
    Pending {
        request: RemotePairRequest,
    },
    GoogleStatus {
        enabled: bool,
        linked: bool,
    },
    GoogleAuthorization {
        url: String,
        poll_secret: String,
        #[ts(type = "number")]
        expires_at_ms: u64,
    },
    GoogleWaiting,
    PushKey {
        public_key: Option<String>,
    },
    Ok,
    Error {
        code: RemoteDirectoryError,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum RemotePushCategory {
    Completion,
    Failure,
    Limit,
    Approval,
    Question,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemotePushPayload {
    pub host_id: String,
    pub client_id: String,
    pub reference: String,
    pub category: RemotePushCategory,
    pub event_id: String,
}

pub(crate) fn declarations(config: &ts_rs::Config) -> Vec<String> {
    vec![
        RemotePushCategory::decl(config),
        RemotePushPayload::decl(config),
        RemoteRole::decl(config),
        RemoteDeviceKind::decl(config),
        RemoteProofPurpose::decl(config),
        RemoteDirectoryCall::decl(config),
        RemoteDirectoryDevice::decl(config),
        RemoteDirectoryBinding::decl(config),
        RemotePairRequest::decl(config),
        RemoteDirectorySnapshot::decl(config),
        RemoteDirectoryError::decl(config),
        RemoteDirectoryReply::decl(config),
    ]
}
