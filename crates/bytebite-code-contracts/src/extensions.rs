//! Local declarations. A configured extension is not evidence of a live connection.
use serde::{Deserialize, Serialize};
use ts_rs::TS;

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
    pub editable: bool,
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
    pub partial: bool,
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
    AddServer {
        name: String,
        url: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionChange {
    pub id: String,
    pub revision: String,
    pub edit: ExtensionEdit,
}
