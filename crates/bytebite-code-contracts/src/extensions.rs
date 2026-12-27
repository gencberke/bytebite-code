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
    /// A harness's own Skill folder. Links to Skills can be added to it.
    Skills,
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
    /// Opaque identity of the folder itself. Links to one Skill share it.
    pub origin: String,
    /// The entry is a link, so removing it keeps the Skill.
    pub linked: bool,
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
    /// Skills this profile turns on or off, by their identity or `name:` and
    /// their folder's name. None when the harness has no such setting.
    pub skill_rules: Option<std::collections::BTreeMap<String, bool>>,
    /// Harnesses that keep their own Skills in this folder.
    pub owners: Vec<String>,
    /// Skills the app added. No harness reads this folder itself.
    pub library: bool,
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
    /// Servers an agent proposed, by their ID in the harness's file.
    pub added_by: std::collections::BTreeMap<String, AddedBy>,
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
    /// Link a Skill from another folder into this harness's own folder.
    LinkSkill {
        directory: String,
        name: String,
        revision: String,
    },
    UnlinkSkill {
        name: String,
        revision: String,
    },
    /// Delete the app's own copy of a Skill that no harness uses.
    RemoveSkill {
        name: String,
        revision: String,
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
    /// The approved proposal this addition comes from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub proposal: Option<String>,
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

/// What an agent asks the user to change. It waits for the user in every work mode.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionProposal {
    pub id: String,
    pub session_id: String,
    pub provider_instance: String,
    pub reason: Option<String>,
    pub change: ProposedChange,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ProposedChange {
    /// The address the agent named, so the user can review it.
    AddServer {
        name: String,
        url: String,
        /// Chosen when the card opens. The user can change them.
        instances: Vec<String>,
    },
    ChangeServer {
        name: String,
        action: ServerAction,
        entries: Vec<ProposedEntry>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ServerAction {
    TurnOn,
    TurnOff,
    Remove,
}

/// One declaration: the opaque file and the server's ID in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProposedEntry {
    pub file: String,
    pub name: String,
}

/// The agent whose approved proposal added a server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AddedBy {
    pub provider: String,
    pub session: String,
}

/// A server the public MCP Registry lists. A listing does not verify it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RegistryServer {
    pub name: String,
    /// The domain or GitHub account the registry checked.
    pub publisher: String,
    pub description: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RegistrySearch {
    pub servers: Vec<RegistryServer>,
    /// Matches that need a key, a command or another transport.
    pub unsupported: u32,
}

/// Skills in a GitHub repository at one commit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SkillRepository {
    pub repository: String,
    pub commit: String,
    pub skills: Vec<RepositorySkill>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RepositorySkill {
    pub name: String,
    pub path: String,
}
