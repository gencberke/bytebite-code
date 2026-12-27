//! Local declarations. A configured extension is not evidence of a live connection.
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ExtensionWriter {
    Codex,
    Servers,
    Plugins,
    ProfilePlugins,
    ProjectPlugins,
    ProjectServers,
    /// Changed by the harness's own command, never by editing its file.
    UserServers,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ExtensionKind {
    Plugin,
    McpServer,
    Skill,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LocalExtension {
    pub kind: ExtensionKind,
    pub name: String,
    pub version: Option<String>,
    /// A public directory match, never an arbitrary configured URL.
    pub service: Option<String>,
    /// Opaque identity of a plain HTTPS address. Equal values name the same server.
    pub endpoint: Option<String>,
    /// Holds only an address, so adding it again loses nothing.
    pub plain: bool,
    /// The address behind `endpoint`. It stays in the engine and is never serialized.
    #[serde(skip)]
    #[ts(skip)]
    pub address: Option<String>,
    /// Opaque path and identity of a discovered SKILL.md.
    pub skill: Option<SkillFile>,
    /// None when the source does not specify activation.
    pub enabled: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SkillFile {
    pub id: String,
    pub revision: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionFile {
    /// Opaque identity of the file, independent of its readers.
    pub id: String,
    pub instances: Vec<String>,
    pub project_id: Option<String>,
    /// Relative to the project or profile. Never contains file contents.
    pub source: String,
    pub revision: String,
    pub writer: Option<ExtensionWriter>,
    /// Exact-file rules from this profile, indexed by opaque Skill identity.
    pub skill_rules: std::collections::BTreeMap<String, bool>,
    pub entries: Vec<LocalExtension>,
}

/// A comparison of two local manifests. Neither version proves what a Session loaded.
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PluginComparison {
    pub instance: String,
    pub project_id: Option<String>,
    pub name: String,
    pub cached: String,
    pub offered: String,
    pub newer: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionInventory {
    pub files: Vec<ExtensionFile>,
    pub comparisons: Vec<PluginComparison>,
    pub markets: Vec<MarketProfile>,
    pub partial: bool,
    /// Profiles whose harness can sign in to a server from the app.
    pub sign_in: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ExtensionEdit {
    SetEnabled {
        extension: ExtensionKind,
        name: String,
        enabled: bool,
    },
    ProjectPlugin {
        profile: String,
        profile_revision: String,
        name: String,
        enabled: Option<bool>,
    },
    SkillRule {
        directory: String,
        name: String,
        revision: String,
        enabled: Option<bool>,
    },
    BlockServer {
        declaration: String,
        source_revision: String,
        name: String,
        blocked: bool,
    },
    AddServer {
        name: String,
        url: String,
        /// The user reviewed the address and chose to use it now.
        enabled: bool,
    },
    /// Add a server another file declares, without showing its address to the app window.
    #[serde(rename_all = "camelCase")]
    CopyServer {
        declaration: String,
        source_revision: String,
        server: String,
        name: String,
        enabled: bool,
    },
    RemoveServer {
        name: String,
    },
}

/// One declared server, signed in with the harness's own command.
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ServerSignIn {
    pub instance: String,
    /// The file that declares it.
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionChange {
    pub id: String,
    pub revision: String,
    pub edit: ExtensionEdit,
}

/// Browsing this catalog is explicit. A local inventory never starts a CLI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum PluginMarket {
    Claude,
    Codex,
    Antigravity,
    OpenCode,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct MarketProfile {
    pub instance: String,
    pub binding: String,
    pub market: PluginMarket,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum PluginAction {
    Install,
    Update,
    Enable,
    Disable,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct MarketPlugin {
    pub selector: String,
    pub version: Option<String>,
    pub origin: String,
    pub revision: String,
    pub installed: bool,
    pub actions: Vec<PluginAction>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct PluginChange {
    pub selector: String,
    pub revision: Option<String>,
    pub action: PluginAction,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct MarketplaceRequest {
    pub instance: String,
    pub binding: String,
    pub change: Option<PluginChange>,
}
