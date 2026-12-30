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
    ReportUsage {
        day: u32,
        run: String,
        totals: Vec<RemoteModelUsage>,
    },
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

/// Cumulative counts from one participating host run on one UTC day.
/// Inputs already include cache reads and writes. Outputs include reasoning.
#[derive(Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoteModelUsage {
    pub model: String,
    pub turns: u32,
    #[ts(type = "number")]
    pub input_tokens: u64,
    #[ts(type = "number")]
    pub output_tokens: u64,
}

impl RemoteModelUsage {
    /// This is a disclosure allowlist. Never forward a custom deployment,
    /// workspace alias, provider prefix or arbitrary model metadata.
    pub fn public_model(name: &str) -> &'static str {
        const MODELS: &[&str] = &[
            "gpt-6.3-astra",
            "gpt-6.2-astra",
            "gpt-6.2-sol",
            "gpt-6.1-sol",
            "gpt-6.1-terra",
            "gpt-6-astra",
            "gpt-6-sol",
            "gpt-6-luna",
            "gpt-5.6-sol",
            "gpt-5.6-terra",
            "gpt-5.6-luna",
            "gpt-5.5",
            "gpt-5.4",
            "gpt-5.4-mini",
            "gpt-5.3-codex",
            "gpt-5.2",
            "gpt-5.1",
            "gpt-5",
            "gpt-5-mini",
            "claude-fable-5-2",
            "claude-mythos-5-2",
            "claude-fable-5-1",
            "claude-mythos-5-1",
            "claude-fable-5",
            "claude-opus-5-6",
            "claude-opus-5-5",
            "claude-opus-5",
            "claude-opus-4-8",
            "claude-opus-4-7",
            "claude-opus-4-6",
            "claude-opus-4-5",
            "claude-sonnet-5-6",
            "claude-sonnet-5-5",
            "claude-sonnet-5",
            "claude-sonnet-4-6",
            "claude-sonnet-4-5",
            "claude-haiku-5-5",
            "claude-haiku-4-5",
            "gemini-4-neon",
            "gemini-4-hydrogen",
            "gemini-4-carbon",
            "gemini-4-argon",
        ];
        let id = name.rsplit('/').next().unwrap_or_default();
        MODELS
            .iter()
            .copied()
            .find(|model| *model == id)
            .unwrap_or("other")
    }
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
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
        RemoteModelUsage::decl(config),
        RemoteDirectoryCall::decl(config),
        RemoteDirectoryDevice::decl(config),
        RemoteDirectoryBinding::decl(config),
        RemotePairRequest::decl(config),
        RemoteDirectorySnapshot::decl(config),
        RemoteDirectoryError::decl(config),
        RemoteDirectoryReply::decl(config),
    ]
}
