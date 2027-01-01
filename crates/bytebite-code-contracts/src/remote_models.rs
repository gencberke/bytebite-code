//! Narrow model catalog projections for Remote. Never expose provider
//! instances, executable paths, binding details or raw provider errors.
use super::{ModelMode, ModelSelection, ProviderCheckFailure, WorkModeInfo, known_modes};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RemoteModelOption {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub efforts: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub default_effort: Option<String>,
    pub is_default: bool,
    /// Absent on a host without modes, which would ignore one that is turned on.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "known_modes"
    )]
    #[ts(optional, as = "Option<Vec<ModelMode>>")]
    pub modes: Vec<ModelMode>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RemoteModelCatalog {
    pub session_id: String,
    /// The provider name, never the host's provider instance or binding.
    pub provider: String,
    /// The Session revision a next-turn selection must present.
    pub revision: String,
    /// The effective next-turn selection on the host right now.
    pub selection: ModelSelection,
    pub models: Vec<RemoteModelOption>,
    /// Models the user hid on the host. Not offered, yet a choice already made
    /// with one still runs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<RemoteModelOption>>")]
    pub hidden_models: Vec<RemoteModelOption>,
    /// Informational only. Changing host permissions is not a remote command.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub permission: Option<WorkModeInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub supports_attachments: Option<bool>,
    /// False while the selection cannot be changed (archived, unavailable
    /// catalog, missing or changed provider binding, and so on).
    pub editable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reason: Option<String>,
    /// Some models or efforts were omitted to keep the reply bounded.
    #[serde(default)]
    pub truncated: bool,
}

/// A host profile, identified only by a revision scoped to this draft.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RemoteHarness {
    pub name: String,
    pub provider: String,
    pub current: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub failure: Option<ProviderCheckFailure>,
    pub catalog: Option<RemoteModelCatalog>,
}

pub(crate) fn declarations(config: &ts_rs::Config) -> Vec<String> {
    vec![
        RemoteHarness::decl(config),
        RemoteModelOption::decl(config),
        RemoteModelCatalog::decl(config),
    ]
}
