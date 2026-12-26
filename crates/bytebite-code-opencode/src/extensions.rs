//! Only report plain JSON declarations. JSONC requires a different reader.
use bytebite_code_contracts::{ExtensionKind, LocalExtension};
use bytebite_code_provider::extensions::{ExtensionSource, Format::*, Location::*};
use serde_json::Value;

pub(super) const SOURCES: &[ExtensionSource] = &[
    ExtensionSource(Project, ".opencode/skills", SkillDirectory),
    ExtensionSource(Project, ".agents/skills", SkillDirectory),
    ExtensionSource(Project, "opencode.json", Config(read, None)),
    ExtensionSource(Project, "opencode.jsonc", Config(read, None)),
];

fn read(text: &str) -> Option<Vec<LocalExtension>> {
    let value: Value = serde_json::from_str(text).ok()?;
    let mut rows = Vec::new();
    if let Some(servers) = value.get("mcp") {
        for (name, config) in servers.as_object()? {
            rows.push(LocalExtension {
                service: None,
                skill: None,
                kind: ExtensionKind::McpServer,
                name: name.clone(),
                version: None,
                enabled: config.get("enabled").and_then(Value::as_bool),
            });
        }
    }
    if let Some(plugins) = value.get("plugin") {
        for plugin in plugins.as_array()? {
            let package = plugin.as_str().or_else(|| plugin.get(0)?.as_str())?;
            if !package
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"@_-./".contains(&b))
                || package.starts_with(['.', '/'])
            {
                continue;
            }
            let (name, version) = match package.rsplit_once('@') {
                Some((name, version)) if !name.is_empty() => (name, Some(version.into())),
                _ => (package, None),
            };
            rows.push(LocalExtension {
                service: None,
                skill: None,
                kind: ExtensionKind::Plugin,
                name: name.into(),
                version,
                enabled: None,
            });
        }
    }
    Some(rows)
}
