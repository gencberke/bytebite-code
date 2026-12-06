//! The provider's own commands and Skills offered in the composer's slash menu
//! (GEN-75, D-71 item 6): one catalog per provider instance and workspace folder.
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ProviderCommandKind {
    /// Inserted as `/name ` text and sent as text.
    Command,
    /// Selected as a pill and dispatched the provider's way.
    Skill,
}

/// Where an entry comes from, as far as the provider or discovery says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ProviderCommandSource {
    BuiltIn,
    Project,
    User,
    Plugin,
    System,
    /// The provider did not say.
    Provider,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProviderCommand {
    pub kind: ProviderCommandKind,
    /// Without the slash; it may contain `:` and, for MCP prompts, spaces.
    pub name: String,
    pub description: Option<String>,
    pub argument_hint: Option<String>,
    pub source: ProviderCommandSource,
    /// The plugin's name when the source is a plugin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub plugin: Option<String>,
    /// A Skill's file, when the provider or discovery reports one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub skill_path: Option<String>,
    /// A Skill the model may not start on its own (Claude's
    /// `disable-model-invocation`).
    #[serde(default)]
    pub user_invocation_only: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum CommandCatalogState {
    /// No list yet; one is being read.
    Loading,
    Ready,
    /// The last read failed. Earlier entries, if any, are still listed.
    Failed {
        message: String,
    },
    /// The provider has no way to list commands.
    Unsupported,
    /// The provider cannot be used right now; the reason is its own.
    Unavailable {
        reason: String,
    },
}

/// The menu's list for one provider instance and workspace folder. Not saved:
/// a new application run reads it again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CommandCatalog {
    pub provider_instance: String,
    pub workspace: String,
    /// Raised on every change of entries.
    pub generation: u32,
    pub state: CommandCatalogState,
    /// A refresh is in flight; the entries stay until it settles.
    pub refreshing: bool,
    pub checked_at_ms: Option<f64>,
    pub entries: Vec<ProviderCommand>,
}

/// A Skill chosen from the menu, carried beside a message's text. It resolves
/// only in the provider instance and folder it was chosen for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SkillSelection {
    pub provider_instance: String,
    pub workspace: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub path: Option<String>,
    pub source: ProviderCommandSource,
    #[serde(default)]
    pub user_invocation_only: bool,
}
