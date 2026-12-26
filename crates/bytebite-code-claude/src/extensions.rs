//! Read declaration names only. Claude project settings and installations
//! can describe different scopes, so keep their origins separate.
use bytebite_code_contracts::{ExtensionKind, LocalExtension};
use bytebite_code_provider::extensions::{ExtensionSource, Format::*, Location::*};
use serde_json::Value;

pub(super) const SOURCES: &[ExtensionSource] = &[
    ExtensionSource(Profile, "skills", SkillDirectory),
    ExtensionSource(Profile, "settings.json", Config(settings, None)),
    ExtensionSource(Project, ".claude/skills", SkillDirectory),
    ExtensionSource(Project, ".claude/settings.json", Config(settings, None)),
    ExtensionSource(
        Project,
        ".claude/settings.local.json",
        Config(settings, None),
    ),
    ExtensionSource(Project, ".mcp.json", Config(servers, None)),
];
fn settings(text: &str) -> Option<Vec<LocalExtension>> {
    let value: Value = serde_json::from_str(text).ok()?;
    let mut rows = Vec::new();
    if let Some(plugins) = value.get("enabledPlugins") {
        for (name, enabled) in plugins.as_object()? {
            rows.push(LocalExtension {
                service: None,
                skill: None,
                kind: ExtensionKind::Plugin,
                name: name.clone(),
                version: None,
                enabled: enabled.as_bool(),
            });
        }
    }
    Some(rows)
}
fn servers(text: &str) -> Option<Vec<LocalExtension>> {
    let value: Value = serde_json::from_str(text).ok()?;
    Some(
        value["mcpServers"]
            .as_object()?
            .keys()
            .map(|name| LocalExtension {
                service: None,
                skill: None,
                kind: ExtensionKind::McpServer,
                name: name.clone(),
                version: None,
                enabled: None,
            })
            .collect(),
    )
}
