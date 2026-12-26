//! Adapters describe their local sources and decode bytes. The engine owns
//! the file handles, budgets and profile/project binding.
use bytebite_code_contracts::{ExtensionEdit, LocalExtension};

#[derive(Clone, Copy)]
pub enum Location {
    Profile,
    Project,
    User,
}

/// Only paths relative to the marketplace or profile root. The engine
/// supplies bounded, symlink-free reads and keeps credentials out of the UI.
pub struct LocalOffer {
    pub name: String,
    pub cached: std::path::PathBuf,
    pub offered: std::path::PathBuf,
    pub compare: fn(&str, &str, &str) -> Option<(String, String, bool)>,
}
pub type ReadConfig = fn(&str) -> Option<Vec<LocalExtension>>;
pub type EditConfig =
    fn(&str, &ExtensionEdit, Option<&std::path::Path>) -> Result<String, &'static str>;
pub type SkillRules = fn(&str) -> Option<Vec<(std::path::PathBuf, bool)>>;
#[derive(Clone, Copy)]
pub struct ConfigWriter {
    pub edit: EditConfig,
    pub skill_rules: SkillRules,
}

#[derive(Clone, Copy)]
pub enum Format {
    SkillDirectory,
    Marketplace(fn(&str) -> Option<Vec<LocalOffer>>),
    Config(ReadConfig, Option<ConfigWriter>),
}

#[derive(Clone, Copy)]
pub struct ExtensionSource(pub Location, pub &'static str, pub Format);
