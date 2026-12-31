//! Adapters describe their local sources and decode bytes. The engine owns
//! the file handles, budgets and profile/project binding.
pub mod json;

/// One downloaded file, relative to its Skill folder.
pub struct NewSkillFile {
    pub path: String,
    pub bytes: Vec<u8>,
    pub executable: bool,
}

pub use bytebite_code_contracts::ExtensionWriter as WriterKind;
use bytebite_code_contracts::{ExtensionEdit, LocalExtension};

#[derive(Clone, Copy, PartialEq, Eq)]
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
    pub compare: CompareOffer,
}
pub type CompareOffer = fn(&str, &str, &str) -> Option<(String, String, bool)>;
pub type ReadConfig = fn(&str) -> Option<Vec<LocalExtension>>;
pub type EditConfig =
    fn(&str, &ExtensionEdit, Option<&std::path::Path>) -> Result<String, &'static str>;
/// Propose a temporary deny. An existing denial returns no edit and grants no
/// ownership. Removal requires independent proof of the app's exact write.
pub type GuardSkill = fn(&str, &str, bool) -> Result<Option<String>, &'static str>;
type Rules<K> = Option<Vec<(K, bool)>>;
/// How a harness's settings name the Skill they turn on or off.
#[derive(Clone, Copy)]
pub enum SkillRules {
    Paths(fn(&str) -> Rules<std::path::PathBuf>),
    Names(fn(&str) -> Rules<String>),
    GuardedNames {
        read: fn(&str) -> Rules<String>,
        guard: GuardSkill,
    },
}
#[derive(Clone, Copy)]
pub struct ConfigWriter {
    pub edit: EditConfig,
    pub kind: WriterKind,
    pub skill_rules: Option<SkillRules>,
    /// The part a review depends on, for a file its harness rewrites while running.
    pub identity: Option<fn(&str) -> Option<String>>,
}

#[derive(Clone, Copy)]
pub enum Format {
    SkillDirectory,
    /// The folder where this harness keeps its own Skills.
    SkillHome,
    Marketplace(fn(&str) -> Option<Vec<LocalOffer>>),
    Config(ReadConfig, Option<ConfigWriter>),
}

#[derive(Clone, Copy)]
pub struct ExtensionSource(pub Location, pub &'static str, pub Format);

// Only these literal, public endpoints receive a directory identity and icon.
pub fn service(url: &str) -> Option<&'static str> {
    Some(match url {
        "https://mcp.vercel.com" => "vercel",
        "https://mcp.cloudflare.com/mcp" => "cloudflare",
        "https://mcp.figma.com/mcp" => "figma",
        "https://mcp.linear.app/mcp" => "linear",
        "https://mcp.notion.com/mcp" => "notion",
        "https://developers.openai.com/mcp" => "openai-docs",
        "https://api.elevenlabs.io/v1/mcp" => "elevenlabs",
        "https://mcp.heygen.com/mcp/hyperframes/" => "hyperframes",
        "https://mcp.sentry.dev/mcp" => "sentry",
        _ => return None,
    })
}

/// Avoid interpolated variables, credentials and fragments when adding remote servers.
pub fn valid_server(name: &str, url: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        && ![crate::agent_endpoint::AGENT_SERVER, "codex_apps"]
            .iter()
            .any(|id| id.eq_ignore_ascii_case(name))
        && valid_address(url)
}

fn valid_address(url: &str) -> bool {
    url.len() <= 2048
        && url.starts_with("https://")
        && !url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '\\' | '{' | '}' | '$'))
        && url::Url::parse(url).is_ok_and(|u| {
            u.host().is_some()
                && u.username().is_empty()
                && u.password().is_none()
                && u.query().is_none()
                && u.fragment().is_none()
        })
}

/// Only an address without credentials gets an identity. The address stays here.
pub fn endpoint(url: &str) -> Option<String> {
    use sha2::{Digest, Sha256};
    valid_address(url).then(|| format!("{:x}", Sha256::digest(url))[..32].to_owned())
}

/// The same address for the engine, when another harness can receive it.
pub fn address(url: &str) -> Option<String> {
    valid_address(url).then(|| url.to_owned())
}

/// Whether a declaration has nothing beyond these settings. The caller checks
/// what `type` says, since another transport cannot be recreated from an address.
pub fn plain<'a>(keys: impl IntoIterator<Item = &'a str>, address: &str, flag: &str) -> bool {
    keys.into_iter()
        .all(|key| key == address || key == flag || key == "type")
}

/// A change to servers that a harness keeps in a file it rewrites while running.
#[derive(Clone, Debug)]
pub enum ServerChange {
    Add { name: String, url: String },
    Remove { name: String },
}

/// A server name that no command line can read as an option.
pub fn command_name(name: &str) -> bool {
    name.len() <= 64
        && name
            .as_bytes()
            .first()
            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
