//! Native Antigravity declarations, with credentials kept in the original files.
use std::path::Path;

use bytebite_code_contracts::{ExtensionEdit, ExtensionKind, LocalExtension};
use bytebite_code_provider::AGENT_SERVER;
use bytebite_code_provider::extensions::{
    ConfigWriter, ExtensionSource, Format::*, Location::*, WriterKind, address, endpoint, json,
    plain, service, valid_server,
};
use serde_json::{Map, Value};

const SERVERS: ConfigWriter = ConfigWriter {
    edit: edit_servers,
    kind: WriterKind::Servers,
    skill_rules: None,
    identity: None,
};
const PLUGINS: ConfigWriter = ConfigWriter {
    edit: edit_plugins,
    kind: WriterKind::Plugins,
    skill_rules: None,
    identity: None,
};

pub(super) const SOURCES: &[ExtensionSource] = &[
    ExtensionSource(
        Profile,
        "mcp_config.json",
        Config(read_servers, Some(SERVERS)),
    ),
    ExtensionSource(Profile, "config.json", Config(read_plugins, Some(PLUGINS))),
    ExtensionSource(
        Project,
        ".agents/mcp_config.json",
        Config(read_servers, Some(SERVERS)),
    ),
    ExtensionSource(Project, ".agents/skills", SkillDirectory),
    ExtensionSource(User, ".gemini/config/skills", SkillDirectory),
    ExtensionSource(User, ".agents/skills", SkillDirectory),
    ExtensionSource(User, ".gemini/antigravity-cli/skills", SkillDirectory),
];

const INVALID: &str = "The Antigravity configuration changed or is invalid. Refresh Extensions.";
const MCP: &str = "mcpServers";
const PLUGIN_SETTINGS: &str = "plugins";

fn declarations<'a>(
    document: &'a Value,
    section: &str,
) -> Result<Option<&'a Map<String, Value>>, &'static str> {
    document
        .as_object()
        .ok_or(INVALID)?
        .get(section)
        .map(|section| section.as_object().ok_or(INVALID))
        .transpose()
}

fn server(name: &str, config: &Value) -> Option<LocalExtension> {
    if name.is_empty() || name.eq_ignore_ascii_case(AGENT_SERVER) {
        return None;
    }
    let config = config.as_object()?;
    let (service, endpoint, address) = match (
        config.get("command"),
        config.get("serverUrl"),
        config.get("url"),
    ) {
        (Some(command), None, None) if !command.as_str()?.trim().is_empty() => (None, None, None),
        (None, Some(url), None) | (None, None, Some(url)) => {
            let url = url.as_str()?;
            if url.trim().is_empty() {
                return None;
            }
            (service(url).map(str::to_owned), endpoint(url), address(url))
        }
        // A flag alone can suspend a plugin-supplied server, but is not
        // a complete declaration with its own activation control.
        _ => return None,
    };
    let disabled = match config.get("disabled") {
        Some(flag) => flag.as_bool()?,
        None => false,
    };
    Some(LocalExtension {
        kind: ExtensionKind::McpServer,
        name: name.to_owned(),
        version: None,
        service,
        endpoint,
        address,
        plain: plain(config.keys().map(String::as_str), "serverUrl", "disabled"),
        skill: None,
        enabled: Some(!disabled),
    })
}

fn read_servers(text: &str) -> Option<Vec<LocalExtension>> {
    let document = json::read(text, true)?;
    Some(
        declarations(&document, MCP)
            .ok()?
            .into_iter()
            .flatten()
            .filter_map(|(name, config)| server(name, config))
            .collect(),
    )
}

fn edit_servers(
    text: &str,
    edit: &ExtensionEdit,
    _: Option<&Path>,
) -> Result<String, &'static str> {
    let document = json::read(text, true).ok_or(INVALID)?;
    let servers = declarations(&document, MCP)?;
    match edit {
        ExtensionEdit::SetEnabled {
            extension: ExtensionKind::McpServer,
            name,
            enabled,
        } => {
            let old = servers
                .and_then(|servers| servers.get(name))
                .and_then(|config| server(name, config))
                .and_then(|server| server.enabled)
                .ok_or(INVALID)?;
            if old == *enabled {
                return Err(INVALID);
            }
            json::set(
                text,
                true,
                &[MCP, name, "disabled"],
                Some(Value::Bool(!enabled)),
            )
        }
        ExtensionEdit::RemoveServer { name } => {
            servers
                .and_then(|servers| servers.get(name))
                .and_then(|config| server(name, config))
                .ok_or(INVALID)?;
            json::set(text, true, &[MCP, name], None)
        }
        ExtensionEdit::AddServer { name, url, enabled } => {
            if !valid_server(name, url) {
                return Err(
                    "Choose a valid server name and an HTTPS address without credentials, query parameters or fragments.",
                );
            }
            if servers
                .is_some_and(|servers| servers.keys().any(|key| key.eq_ignore_ascii_case(name)))
            {
                return Err("This file already has a server with that name.");
            }
            json::set(
                text,
                true,
                &[MCP, name],
                Some(serde_json::json!({ "serverUrl": url, "disabled": !enabled })),
            )
        }
        _ => Err(INVALID),
    }
}

fn read_plugins(text: &str) -> Option<Vec<LocalExtension>> {
    let document = json::read(text, true)?;
    Some(
        declarations(&document, PLUGIN_SETTINGS)
            .ok()?
            .into_iter()
            .flatten()
            .filter_map(|(name, config)| {
                Some(LocalExtension {
                    kind: ExtensionKind::Plugin,
                    name: name.to_owned(),
                    version: None,
                    service: None,
                    skill: None,
                    endpoint: None,
                    address: None,
                    plain: false,
                    enabled: Some(plugin_enabled(name, config)?),
                })
            })
            .collect(),
    )
}

fn plugin_enabled(name: &str, config: &Value) -> Option<bool> {
    if name.is_empty() {
        return None;
    }
    config.get("enabled")?.as_bool()
}

fn edit_plugins(
    text: &str,
    edit: &ExtensionEdit,
    _: Option<&Path>,
) -> Result<String, &'static str> {
    let ExtensionEdit::SetEnabled {
        extension: ExtensionKind::Plugin,
        name,
        enabled,
    } = edit
    else {
        return Err(INVALID);
    };
    let document = json::read(text, true).ok_or(INVALID)?;
    let old = declarations(&document, PLUGIN_SETTINGS)?
        .and_then(|plugins| plugins.get(name))
        .and_then(|config| plugin_enabled(name, config))
        .ok_or(INVALID)?;
    if old == *enabled {
        return Err(INVALID);
    }
    json::set(
        text,
        true,
        &[PLUGIN_SETTINGS, name, "enabled"],
        Some(Value::Bool(*enabled)),
    )
}

pub(super) fn plugins(bytes: &[u8]) -> Result<Vec<bytebite_code_contracts::MarketPlugin>, String> {
    use bytebite_code_contracts::{MarketPlugin, PluginAction::*};
    use bytebite_code_provider::marketplace::{INVALID, fingerprint, part, version};
    let data: Value = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
    let mut items = Vec::new();
    for item in data.as_array().ok_or(INVALID)? {
        let Some(name) = item["name"].as_str().filter(|s| part(s)) else {
            continue;
        };
        let Some(enabled) = item["enabled"].as_bool() else {
            continue;
        };
        items.push(MarketPlugin {
            selector: name.into(),
            version: version(&item["version"]),
            installed: true,
            origin: "Antigravity".into(),
            revision: fingerprint(item),
            actions: vec![if enabled { Disable } else { Enable }],
        })
    }
    for (name, source) in [
        ("firebase", "antigravity-plugins-official"),
        ("stripe", "antigravity-plugins-partners"),
    ] {
        if !items.iter().any(|item| item.selector == name) {
            items.push(MarketPlugin {
                selector: format!("{name}@{source}"),
                installed: false,
                origin: source.into(),
                actions: vec![Install],
                revision: source.into(),
                version: None,
            })
        }
    }
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toggle(extension: ExtensionKind, name: &str, enabled: bool) -> ExtensionEdit {
        ExtensionEdit::SetEnabled {
            extension,
            name: name.into(),
            enabled,
        }
    }

    fn add(name: &str, url: &str) -> ExtensionEdit {
        ExtensionEdit::AddServer {
            name: name.into(),
            url: url.into(),
            enabled: false,
        }
    }

    #[test]
    fn toggles_native_servers_without_exposing_or_rewriting_credentials() {
        let text = r#"// settings
{
  "mcpServers": {
    "remote": {
      "serverUrl": "https://api.example.org/sensitive-path?token=private-value",
      "disabled": true, // Keep the note.
      "headers": {"Authorization": "Bearer private-header"},
    },
    "script": {"command": "node", "env": {"TOKEN": "private-env"}},
    "linear": {"url": "https://mcp.linear.app/mcp"},
  },
  "other": [123, "keep"],
}
"#;
        let servers = read_servers(text).unwrap();
        let remote = servers.iter().find(|row| row.name == "remote").unwrap();
        assert_eq!(remote.enabled, Some(false));
        assert_eq!(remote.service, None);
        let linear = servers.iter().find(|row| row.name == "linear").unwrap();
        assert_eq!(linear.service.as_deref(), Some("linear"));
        assert_eq!(linear.enabled, Some(true));
        let exposed = serde_json::to_string(&servers).unwrap();
        for secret in [
            "api.example.org",
            "private-value",
            "private-header",
            "private-env",
        ] {
            assert!(!exposed.contains(secret));
        }

        let next = edit_servers(
            text,
            &toggle(ExtensionKind::McpServer, "remote", true),
            None,
        )
        .unwrap();
        assert_eq!(
            next,
            text.replace("\"disabled\": true", "\"disabled\": false")
        );
        let next = edit_servers(
            &next,
            &toggle(ExtensionKind::McpServer, "script", false),
            None,
        )
        .unwrap();
        let servers = read_servers(&next).unwrap();
        assert_eq!(
            servers
                .iter()
                .find(|row| row.name == "script")
                .unwrap()
                .enabled,
            Some(false)
        );
        assert!(next.contains(r#""env": {"TOKEN": "private-env"}"#));
    }

    #[test]
    fn adds_only_unique_https_servers_and_starts_them_disabled() {
        let url = "https://example.org/mcp";
        let next = edit_servers("", &add("new-server", url), None).unwrap();
        let config = json::read(&next, true).unwrap();
        assert_eq!(
            config[MCP]["new-server"],
            serde_json::json!({"serverUrl": url, "disabled": true})
        );
        assert_eq!(read_servers(&next).unwrap()[0].enabled, Some(false));
        for name in ["NEW-SERVER", "a.b", AGENT_SERVER] {
            assert!(edit_servers(&next, &add(name, url), None).is_err());
        }
        for bad_url in ["http://example.org/mcp", "https://secret@example.org/mcp"] {
            assert!(edit_servers(&next, &add("other", bad_url), None).is_err());
        }
    }

    #[test]
    fn toggles_only_existing_plugin_activation_declarations() {
        let text = r#"{
  "plugins": {
    "tools": {"enabled": false /* Preserve note */, "settings": {"token": "private-plugin"}},
    "missing-flag": {},
    "invalid-flag": {"enabled": "false"}
  },
  "extra": {"keep": true}
}"#;
        let rows = read_plugins(text).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "tools");
        assert_eq!(rows[0].enabled, Some(false));
        assert!(
            !serde_json::to_string(&rows)
                .unwrap()
                .contains("private-plugin")
        );

        let next = edit_plugins(text, &toggle(ExtensionKind::Plugin, "tools", true), None).unwrap();
        assert_eq!(next, text.replacen("false /*", "true /*", 1));
        for name in ["missing-flag", "invalid-flag", "unknown"] {
            assert!(edit_plugins(text, &toggle(ExtensionKind::Plugin, name, true), None).is_err());
        }
        assert!(edit_plugins(text, &add("remote", "https://example.org/mcp"), None).is_err());
    }

    #[test]
    fn rejects_malformed_settings_and_never_creates_an_activation_override() {
        for text in [
            "{",
            "[]",
            r#"{"mcpServers":null}"#,
            r#"{"mcpServers":{},"mcpServers":{}}"#,
        ] {
            assert!(read_servers(text).is_none());
            assert!(
                edit_servers(text, &add("new-server", "https://example.org/mcp"), None).is_err()
            );
        }
        assert!(read_plugins(r#"{"plugins":null}"#).is_none());
        let text = r#"{"mcpServers":{
  "flag-only": {"disabled": true},
  "bad-flag": {"command": "node", "disabled": "yes"},
  "mixed": {"command": "node", "serverUrl": "https://example.org/mcp"},
  "bytebite-code": {"command": "node", "disabled": true}
}}"#;
        assert!(read_servers(text).unwrap().is_empty());
        for name in ["flag-only", "bad-flag", "mixed", AGENT_SERVER, "unknown"] {
            assert!(
                edit_servers(text, &toggle(ExtensionKind::McpServer, name, true), None).is_err()
            );
        }
    }
}
