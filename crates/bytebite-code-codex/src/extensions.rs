//! Codex local declarations. Never return commands, headers, or credentials to the UI.
mod marketplace;
use bytebite_code_contracts::{ExtensionEdit, ExtensionKind, LocalExtension};
use bytebite_code_provider::agent_endpoint::AGENT_SERVER;
use bytebite_code_provider::extensions::ConfigWriter;
use bytebite_code_provider::extensions::{ExtensionSource, Format::*, Location::*};
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, value};

const WRITER: ConfigWriter = ConfigWriter { edit, skill_rules };

pub(super) const SOURCES: &[ExtensionSource] = &[
    ExtensionSource(Profile, "config.toml", Config(read, Some(WRITER))),
    ExtensionSource(Profile, "skills", SkillDirectory),
    ExtensionSource(User, ".agents/skills", SkillDirectory),
    ExtensionSource(
        Project,
        ".agents/plugins/marketplace.json",
        Marketplace(marketplace::offers),
    ),
    ExtensionSource(
        User,
        ".agents/plugins/marketplace.json",
        Marketplace(marketplace::offers),
    ),
    ExtensionSource(Project, ".codex/config.toml", Config(read, Some(WRITER))),
    ExtensionSource(Project, ".agents/skills", SkillDirectory),
];

const INVALID: &str = "The Codex configuration changed or is invalid. Refresh Extensions.";
const RESERVED: &[&str] = &[AGENT_SERVER, "codex_apps"];

fn read(text: &str) -> Option<Vec<LocalExtension>> {
    let document = text.parse::<DocumentMut>().ok()?;
    let mut entries = Vec::new();
    for (section, kind) in [
        ("plugins", ExtensionKind::Plugin),
        ("mcp_servers", ExtensionKind::McpServer),
    ] {
        let Some(table) = document.get(section) else {
            continue;
        };
        for (name, entry) in table.as_table_like()?.iter() {
            if RESERVED.contains(&name) || name == "_default" {
                continue;
            }
            let config = entry.as_table_like()?;
            let enabled = match config.get("enabled") {
                Some(flag) => Some(flag.as_bool()?),
                None if kind == ExtensionKind::McpServer
                    && (config.contains_key("command") || config.contains_key("url")) =>
                {
                    Some(true)
                }
                None => None,
            };
            entries.push(LocalExtension {
                kind,
                skill: None,
                service: if kind == ExtensionKind::McpServer && !config.contains_key("command") {
                    config
                        .get("url")
                        .and_then(Item::as_str)
                        .and_then(service)
                        .map(str::to_owned)
                } else {
                    None
                },
                name: name.to_owned(),
                version: None,
                enabled,
            });
        }
    }
    Some(entries)
}

// Only these literal, public endpoints receive a directory identity and icon.
fn service(url: &str) -> Option<&'static str> {
    Some(match url {
        "https://mcp.vercel.com" => "vercel",
        "https://mcp.cloudflare.com/mcp" => "cloudflare",
        "https://mcp.figma.com/mcp" => "figma",
        "https://mcp.linear.app/mcp" => "linear",
        "https://mcp.notion.com/mcp" => "notion",
        "https://developers.openai.com/mcp" => "openai-docs",
        _ => return None,
    })
}

fn skill_rules(text: &str) -> Option<Vec<(std::path::PathBuf, bool)>> {
    let doc = text.parse::<DocumentMut>().ok()?;
    let Some(rules) = doc.get("skills").and_then(|t| t.get("config")) else {
        return Some(vec![]);
    };
    let mut paths = Vec::new();
    for rule in rules.as_array_of_tables()?.iter() {
        if let Some(path) = rule.get("path") {
            paths.push((path.as_str()?.into(), rule.get("enabled")?.as_bool()?))
        }
    }
    Some(paths)
}

fn edit_skill(
    doc: &mut DocumentMut,
    path: &std::path::Path,
    enabled: Option<bool>,
) -> Result<(), &'static str> {
    let path = path.to_str().ok_or(INVALID)?;
    if doc.get("skills").is_none() {
        let mut parent = Table::new();
        parent.set_implicit(true);
        doc["skills"] = Item::Table(parent);
    }
    let skills = doc
        .get_mut("skills")
        .and_then(Item::as_table_mut)
        .ok_or(INVALID)?;
    if !skills.contains_key("config") {
        skills["config"] = Item::ArrayOfTables(ArrayOfTables::new())
    }
    let rules = skills
        .get_mut("config")
        .and_then(Item::as_array_of_tables_mut)
        .ok_or("Manage inline Skill rules in Codex.")?;
    let matches = rules
        .iter()
        .enumerate()
        .filter(|(_, r)| r.get("path").and_then(Item::as_str) == Some(path))
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    match (&matches[..], enabled) {
        ([], Some(enabled)) => {
            let mut rule = Table::new();
            rule["path"] = value(path);
            rule["enabled"] = value(enabled);
            rules.push(rule);
        }
        ([i], enabled) => {
            let rule = rules.get_mut(*i).ok_or(INVALID)?;
            if rule.len() != 2 || !rule.contains_key("enabled") {
                return Err(INVALID);
            }
            if let Some(enabled) = enabled {
                replace_flag(rule.get_mut("enabled").ok_or(INVALID)?, enabled)?;
            } else {
                rules.remove(*i);
                if rules.is_empty() {
                    skills.remove("config");
                }
            }
        }
        _ => return Err("Review duplicate or missing path rules in Codex."),
    }
    Ok(())
}

fn replace_flag(item: &mut Item, enabled: bool) -> Result<(), &'static str> {
    let previous = item.as_value_mut().ok_or(INVALID)?;
    if previous.as_bool().is_none() {
        return Err(INVALID);
    }
    let mut flag = toml_edit::Value::from(enabled);
    *flag.decor_mut() = previous.decor().clone();
    *previous = flag;
    Ok(())
}

fn project_plugin(
    doc: &mut DocumentMut,
    name: &str,
    enabled: Option<bool>,
) -> Result<(), &'static str> {
    if !name
        .split_once('@')
        .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty() && !b.contains('@'))
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"@_-.".contains(&b))
    {
        return Err("Use a plugin from a named marketplace.");
    }
    if doc.get("plugins").is_none() {
        let mut parent = Table::new();
        parent.set_implicit(true);
        doc["plugins"] = Item::Table(parent);
    }
    let plugins = doc
        .get_mut("plugins")
        .and_then(Item::as_table_mut)
        .ok_or(INVALID)?;
    if plugins.get(name).is_none() {
        plugins[name] = Item::Table(Table::new());
    }
    let plugin = plugins
        .get_mut(name)
        .and_then(Item::as_table_like_mut)
        .ok_or(INVALID)?;
    if let Some(enabled) = enabled {
        if let Some(flag) = plugin.get_mut("enabled") {
            replace_flag(flag, enabled)?;
        } else {
            plugin.insert("enabled", value(enabled));
        }
    } else {
        plugin.remove("enabled").ok_or(INVALID)?;
        if plugin.is_empty() {
            plugins.remove(name);
        }
    }
    Ok(())
}

fn edit(
    text: &str,
    change: &ExtensionEdit,
    skill_path: Option<&std::path::Path>,
) -> Result<String, &'static str> {
    let mut doc = text.parse::<DocumentMut>().map_err(|_| INVALID)?;
    match change {
        ExtensionEdit::ProjectPlugin { name, enabled, .. } => {
            project_plugin(&mut doc, name, *enabled)?
        }
        ExtensionEdit::SkillRule { enabled, .. } => {
            edit_skill(&mut doc, skill_path.ok_or(INVALID)?, *enabled)?
        }
        ExtensionEdit::SetEnabled {
            extension,
            name,
            enabled,
        } => {
            let section = match extension {
                ExtensionKind::Plugin => "plugins",
                ExtensionKind::McpServer => "mcp_servers",
                ExtensionKind::Skill => return Err(INVALID),
            };
            let old = read(text)
                .ok_or(INVALID)?
                .into_iter()
                .find(|row| row.kind == *extension && row.name == *name)
                .and_then(|e| e.enabled)
                .ok_or(INVALID)?;
            if old == *enabled {
                return Err(INVALID);
            }
            let entry = doc
                .get_mut(section)
                .and_then(|t| t.get_mut(name))
                .and_then(Item::as_table_like_mut)
                .ok_or(INVALID)?;
            if let Some(previous) = entry.get_mut("enabled") {
                replace_flag(previous, *enabled)?;
            } else {
                entry.insert("enabled", value(*enabled));
            }
        }
        ExtensionEdit::AddServer { name, url } => {
            if name.is_empty()
                || name.len() > 64
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                || RESERVED.iter().any(|id| id.eq_ignore_ascii_case(name))
            {
                return Err(
                    "Choose a different server name using letters, digits, hyphens or underscores.",
                );
            }
            let valid_url = url.len() <= 2048
                && url.starts_with("https://")
                && !url
                    .chars()
                    .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
                && url::Url::parse(url).is_ok_and(|u| {
                    u.host().is_some()
                        && u.username().is_empty()
                        && u.password().is_none()
                        && u.query().is_none()
                        && u.fragment().is_none()
                });
            if !valid_url {
                return Err(
                    "Enter an HTTPS address without credentials, query parameters or fragments.",
                );
            }
            if doc.get("mcp_servers").is_none() {
                let mut parent = Table::new();
                parent.set_implicit(true);
                doc["mcp_servers"] = Item::Table(parent);
            }
            let servers = doc
                .get_mut("mcp_servers")
                .and_then(Item::as_table_mut)
                .ok_or(INVALID)?;
            if servers
                .iter()
                .any(|(key, _)| key.eq_ignore_ascii_case(name))
            {
                return Err("This file already has a server with that name.");
            }
            let mut server = Table::new();
            server["url"] = value(url);
            server["enabled"] = value(false);
            servers.insert(name, Item::Table(server));
        }
    }
    let next = doc.to_string();
    read(&next).ok_or(INVALID)?;
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edit_only_the_named_declaration_and_add_remote_servers_off() {
        let text = "# user notes\n[plugins.'tools@office']\nenabled = true # keep\n[mcp_servers.docs]\ncommand = 'local'\n[mcp_servers.bytebite-code]\nurl='http://localhost'\n";
        let next = edit(
            text,
            &ExtensionEdit::SetEnabled {
                extension: ExtensionKind::Plugin,
                name: "tools@office".into(),
                enabled: false,
            },
            None,
        )
        .unwrap();
        assert_eq!(next, text.replace("true", "false"));
        let add = |name: &str, url: &str| {
            edit(
                &next,
                &ExtensionEdit::AddServer {
                    name: name.into(),
                    url: url.into(),
                },
                None,
            )
        };
        for bad in ["bytebite-code", "docs", "a.b", "x\n"] {
            assert!(add(bad, "https://example.org").is_err())
        }
        assert!(add("new", "https://secret@example.org").is_err());
        let added = add("new", "https://example.org/mcp").unwrap();
        let entries = read(&added).unwrap();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[2].enabled, Some(false));
        assert_eq!(entries[1].enabled, Some(true));
    }
}
