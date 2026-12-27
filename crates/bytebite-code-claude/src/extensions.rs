//! A Claude project server declaration and a user's project decision are separate files.
use bytebite_code_contracts::{ExtensionEdit, ExtensionKind, LocalExtension};
use bytebite_code_provider::extensions::{
    ConfigWriter, ExtensionSource,
    Format::{self, *},
    Location::*,
    SkillRules, WriterKind, address, endpoint, json, plain, service, valid_server,
};
use serde_json::{Value, json};

const INVALID: &str =
    "The Claude settings changed or have an unsupported format. Refresh Extensions.";
const fn writer(kind: WriterKind) -> Option<ConfigWriter> {
    Some(ConfigWriter {
        edit,
        kind,
        skill_rules: match kind {
            WriterKind::ProfilePlugins => Some(SkillRules::Names(skill_rules)),
            _ => None,
        },
        identity: None,
    })
}
const SKILLS: &str = "skillOverrides";
/// Claude Code rewrites this file while it runs. Read it, and change it only with its CLI.
const USER_SERVERS: Format = Config(
    servers,
    Some(ConfigWriter {
        edit: |_, _, _| Err(INVALID),
        kind: WriterKind::UserServers,
        skill_rules: None,
        identity: Some(|text| Some(json::read(text, false)?["mcpServers"].to_string())),
    }),
);
/// A chosen configuration directory holds the file. The default one keeps it beside `.claude`.
pub(super) const SOURCES: &[ExtensionSource] =
    &sources(ExtensionSource(User, ".claude.json", USER_SERVERS));
pub(super) const DIRECTORY_SOURCES: &[ExtensionSource] =
    &sources(ExtensionSource(Profile, ".claude.json", USER_SERVERS));
const fn sources(user_servers: ExtensionSource) -> [ExtensionSource; 7] {
    [
        user_servers,
        ExtensionSource(Profile, "skills", SkillHome),
        ExtensionSource(
            Profile,
            "settings.json",
            Config(settings, writer(WriterKind::ProfilePlugins)),
        ),
        ExtensionSource(Project, ".claude/skills", SkillDirectory),
        ExtensionSource(
            Project,
            ".claude/settings.json",
            Config(settings, writer(WriterKind::Plugins)),
        ),
        ExtensionSource(
            Project,
            ".claude/settings.local.json",
            Config(local, writer(WriterKind::ProjectPlugins)),
        ),
        ExtensionSource(
            Project,
            ".mcp.json",
            Config(servers, writer(WriterKind::ProjectServers)),
        ),
    ]
}

fn entry(kind: ExtensionKind, name: &str, enabled: Option<bool>) -> LocalExtension {
    LocalExtension {
        kind,
        name: name.into(),
        enabled,
        service: None,
        endpoint: None,
        address: None,
        plain: false,
        version: None,
        skill: None,
    }
}

fn settings(text: &str) -> Option<Vec<LocalExtension>> {
    let document = json::read(text, false)?;
    let mut rows = Vec::new();
    if let Some(plugins) = document.as_object()?.get("enabledPlugins") {
        for (name, state) in plugins.as_object()? {
            rows.push(entry(ExtensionKind::Plugin, name, state.as_bool()));
        }
    }
    Some(rows)
}

/// Only `off` hides a Skill. The other settings change how it is offered.
fn skill_rules(text: &str) -> Option<Vec<(String, bool)>> {
    let document = json::read(text, false)?;
    let Some(rules) = document.as_object()?.get(SKILLS) else {
        return Some(Vec::new());
    };
    Some(
        rules
            .as_object()?
            .iter()
            .map(|(name, rule)| (name.clone(), rule != "off"))
            .collect(),
    )
}

fn rejected(document: &Value) -> Option<Vec<&str>> {
    match document.get("disabledMcpjsonServers") {
        None => Some(Vec::new()),
        Some(v) => v.as_array()?.iter().map(Value::as_str).collect(),
    }
}

fn local(text: &str) -> Option<Vec<LocalExtension>> {
    let mut rows = settings(text)?;
    for name in rejected(&json::read(text, false)?)? {
        rows.push(entry(ExtensionKind::McpServer, name, Some(false)));
    }
    Some(rows)
}

fn servers(text: &str) -> Option<Vec<LocalExtension>> {
    let document = json::read(text, false)?;
    let mut rows = Vec::new();
    if let Some(servers) = document.as_object()?.get("mcpServers") {
        for (name, server) in servers.as_object()? {
            let object = server.as_object()?;
            let mut row = entry(ExtensionKind::McpServer, name, None);
            if !object.contains_key("command") {
                row.service = server["url"].as_str().and_then(service).map(str::to_owned);
                row.endpoint = server["url"].as_str().and_then(endpoint);
                row.address = server["url"].as_str().and_then(address);
                row.plain = server.get("type").is_none_or(|kind| kind == "http")
                    && plain(object.keys().map(String::as_str), "url", "type");
            }
            rows.push(row);
        }
    }
    Some(rows)
}

fn edit(
    text: &str,
    change: &ExtensionEdit,
    _: Option<&std::path::Path>,
) -> Result<String, &'static str> {
    let document = json::read(text, false).ok_or(INVALID)?;
    match change {
        ExtensionEdit::SetEnabled {
            extension: ExtensionKind::Plugin,
            name,
            enabled,
        } => {
            if document["enabledPlugins"][name].as_bool() != Some(!enabled) {
                return Err(INVALID);
            }
            json::set(text, false, &["enabledPlugins", name], Some(json!(enabled)))
        }
        ExtensionEdit::ProjectPlugin { name, enabled, .. } => {
            let old = document.get("enabledPlugins").and_then(|p| p.get(name));
            if old.is_some_and(|v| !v.is_boolean()) || (enabled.is_none() && old.is_none()) {
                return Err(INVALID);
            }
            json::set(
                text,
                false,
                &["enabledPlugins", name],
                enabled.map(Value::Bool),
            )
        }
        ExtensionEdit::SkillRule { name, enabled, .. } => {
            let old = document.get(SKILLS).and_then(|rules| rules.get(name));
            if old.is_some_and(|rule| rule != "off" && rule != "on") {
                return Err("This Skill has its own setting in Claude Code. Change it there.");
            }
            let rule = enabled.map(|on| json!(if on { "on" } else { "off" }));
            json::set(text, false, &[SKILLS, name], rule)
        }
        ExtensionEdit::RemoveServer { name } => {
            document["mcpServers"].get(name).ok_or(INVALID)?;
            json::set(text, false, &["mcpServers", name], None)
        }
        ExtensionEdit::AddServer { name, url, .. } => {
            if !valid_server(name, url)
                || servers(text)
                    .ok_or(INVALID)?
                    .iter()
                    .any(|s| s.name.eq_ignore_ascii_case(name))
            {
                return Err(INVALID);
            }
            json::set(
                text,
                false,
                &["mcpServers", name],
                Some(json!({"type":"http","url":url})),
            )
        }
        ExtensionEdit::BlockServer { name, blocked, .. } => {
            let mut names = rejected(&document).ok_or(INVALID)?;
            if names.contains(&name.as_str()) == *blocked {
                return Err(INVALID);
            }
            if *blocked {
                names.push(name);
            } else {
                names.retain(|n| *n != name);
            }
            json::set(
                text,
                false,
                &["disabledMcpjsonServers"],
                (!names.is_empty()).then(|| json!(names)),
            )
        }
        _ => Err(INVALID),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skill_is_hidden_and_shown_without_losing_other_visibility() {
        let initial = r#"{"skillOverrides":{"legacy":"name-only"},"model":"kept"}"#;
        let rule = |name: &str, enabled| ExtensionEdit::SkillRule {
            directory: "d".into(),
            name: name.into(),
            revision: "1".into(),
            enabled,
        };
        let off = edit(initial, &rule("review", Some(false)), None).unwrap();
        assert!(
            skill_rules(&off)
                .unwrap()
                .contains(&("review".into(), false))
        );
        assert_eq!(edit(&off, &rule("review", None), None).unwrap(), initial);
        assert!(edit(initial, &rule("legacy", Some(false)), None).is_err());
    }

    #[test]
    fn project_decisions_do_not_transfer_approval_or_rewrite_other_settings() {
        let initial = r#"{"enabledMcpjsonServers":["other"], "disabledMcpjsonServers":["db"], "env":{"PRIVATE":"kept"}}"#;
        let block = |blocked| ExtensionEdit::BlockServer {
            declaration: "project".into(),
            source_revision: "1".into(),
            name: "docs".into(),
            blocked,
        };
        let changed = edit(initial, &block(true), None).unwrap();
        assert_eq!(local(&changed).unwrap().len(), 2);
        let restored = edit(&changed, &block(false), None).unwrap();
        assert_eq!(restored, initial);
        let add = ExtensionEdit::AddServer {
            name: "linear".into(),
            url: "https://mcp.linear.app/mcp".into(),
            enabled: true,
        };
        let mcp = edit("", &add, None).unwrap();
        assert_eq!(servers(&mcp).unwrap()[0].service.as_deref(), Some("linear"));
        assert!(edit(&mcp, &add, None).is_err());
        assert_eq!(servers(&mcp).unwrap()[0].enabled, None);
    }
}
