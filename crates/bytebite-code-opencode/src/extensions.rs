//! Local OpenCode declarations. Only package and server identities reach the UI.
use crate::launch_rules::wildcard_matches;
use bytebite_code_contracts::{ExtensionEdit, ExtensionKind, LocalExtension};
use bytebite_code_provider::{
    AGENT_SERVER,
    extensions::{
        ConfigWriter, ExtensionSource, Format, Format::*, Location::*, SkillRules, WriterKind,
        address, endpoint, json, plain, service, valid_server,
    },
};
use serde_json::{Map, Value, json};
use std::{collections::BTreeSet, path::Path};

const JSON: Format = Config(
    read::<false>,
    Some(ConfigWriter {
        edit: edit::<false>,
        kind: WriterKind::Servers,
        skill_rules: Some(SkillRules::GuardedNames {
            read: skill_rules::<false>,
            guard: guard_skill::<false>,
        }),
        identity: None,
    }),
);
const JSONC: Format = Config(
    read::<true>,
    Some(ConfigWriter {
        edit: edit::<true>,
        kind: WriterKind::Servers,
        skill_rules: Some(SkillRules::GuardedNames {
            read: skill_rules::<true>,
            guard: guard_skill::<true>,
        }),
        identity: None,
    }),
);

pub(super) const SOURCES: &[ExtensionSource] = &[
    ExtensionSource(Profile, "opencode.json", JSON),
    ExtensionSource(Profile, "opencode.jsonc", JSONC),
    ExtensionSource(Profile, "skills", SkillHome),
    ExtensionSource(Profile, "skill", SkillDirectory),
    ExtensionSource(User, ".claude/skills", SkillDirectory),
    ExtensionSource(User, ".agents/skills", SkillDirectory),
    ExtensionSource(Project, "opencode.json", JSON),
    ExtensionSource(Project, "opencode.jsonc", JSONC),
    ExtensionSource(Project, ".opencode/skills", SkillDirectory),
    ExtensionSource(Project, ".opencode/skill", SkillDirectory),
    ExtensionSource(Project, ".claude/skills", SkillDirectory),
    ExtensionSource(Project, ".agents/skills", SkillDirectory),
];

const INVALID: &str = "The OpenCode configuration changed or is invalid. Refresh Extensions.";

struct McpLayout<'a> {
    mcp: Option<&'a Map<String, Value>>,
    native: Option<&'a Map<String, Value>>,
}

impl<'a> McpLayout<'a> {
    fn read(config: &'a Map<String, Value>) -> Result<Self, &'static str> {
        let mcp = config
            .get("mcp")
            .map(|mcp| mcp.as_object().ok_or(INVALID))
            .transpose()?;
        let native = match mcp.and_then(|mcp| mcp.get("servers")) {
            None => None,
            Some(value) => {
                let members = value.as_object().ok_or(INVALID)?;
                let has_server = members.values().any(|member| {
                    matches!(
                        member.get("type").and_then(Value::as_str),
                        Some("local" | "remote")
                    )
                });
                // V1 allows a server to be named "servers". Only descend into
                // this object if its shape identifies it as a V2 collection.
                if server_enabled(value, false).is_some() {
                    if members
                        .values()
                        .any(|member| server_enabled(member, true).is_some())
                    {
                        return Err(INVALID);
                    }
                    None
                } else if members.is_empty()
                    || (has_server && members.values().all(Value::is_object))
                {
                    Some(members)
                } else {
                    return Err(INVALID);
                }
            }
        };
        Ok(Self { mcp, native })
    }

    fn legacy(&self) -> impl Iterator<Item = (&'a String, &'a Value)> + '_ {
        self.mcp
            .into_iter()
            .flatten()
            .filter(|(name, _)| self.native.is_none() || name.as_str() != "servers")
    }
}

/// The effect of a permission rule that names exactly one Skill.
fn skill_effect<'a>(rule: &'a Value, name: Option<&str>) -> Option<(&'a str, &'a str)> {
    let resource = rule.get("resource")?.as_str()?;
    (rule.get("action")? == "skill"
        && !resource.contains(['*', '?'])
        && name.is_none_or(|name| name == resource))
    .then_some((resource, rule.get("effect")?.as_str()?))
}

/// The outcome for each named Skill, and `*` for the others when one rule covers
/// them all. Later rules win, as in OpenCode. Asking first still offers the Skill.
fn skill_rules<const COMMENTS: bool>(text: &str) -> Option<Vec<(String, bool)>> {
    let config = json::read(text, COMMENTS)?;
    let Some(rules) = config.as_object()?.get("permissions") else {
        return Some(Vec::new());
    };
    let rules: Vec<_> = rules
        .as_array()?
        .iter()
        .filter(|rule| rule.get("action").is_some_and(|action| action == "skill"))
        .filter_map(|rule| {
            Some((
                rule.get("resource")?.as_str()?,
                rule.get("effect")?.as_str()?,
            ))
        })
        .collect();
    let names: BTreeSet<_> = rules
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| *name == "*" || !name.contains(['*', '?']))
        .collect();
    Some(
        names
            .into_iter()
            .filter_map(|name| {
                let (_, effect) = rules
                    .iter()
                    .rfind(|(pattern, _)| wildcard_matches(pattern, name))?;
                Some((name.to_owned(), *effect != "deny"))
            })
            .collect(),
    )
}

/// The temporary guard must never replace an explicit Skill choice. Unlike a
/// user-requested edit it also checks wildcard actions and the order of rules.
fn guard_skill<const COMMENTS: bool>(
    text: &str,
    name: &str,
    add: bool,
) -> Result<Option<String>, &'static str> {
    const CONFLICT: &str = "Check this Skill's permissions in OpenCode before changing its link.";
    let pattern = |value: &str| {
        !value.is_empty()
            && value.trim() == value
            && !value.chars().any(char::is_control)
            && !value.contains(['\\', '[', ']', '{', '}'])
    };
    let config = json::read(text, COMMENTS).ok_or(INVALID)?;
    let config = config.as_object().ok_or(INVALID)?;
    if !pattern(name) || name.contains(['*', '?', '/']) || config.contains_key("permission") {
        return Err(CONFLICT);
    }
    // A global rule cannot guarantee what an agent-specific override will do.
    for agents in ["agent", "agents"]
        .iter()
        .filter_map(|key| config.get(*key))
    {
        for agent in agents.as_object().ok_or(INVALID)?.values() {
            let agent = agent.as_object().ok_or(INVALID)?;
            if agent.contains_key("permission") || agent.contains_key("permissions") {
                return Err(CONFLICT);
            }
        }
    }

    let rules = match config.get("permissions") {
        Some(value) => value.as_array().ok_or(INVALID)?.as_slice(),
        None => &[],
    };
    let mut exact = None;
    let mut effective = None;
    for (index, rule) in rules.iter().enumerate() {
        let action = rule["action"].as_str().ok_or(INVALID)?;
        let resource = rule["resource"].as_str().ok_or(INVALID)?;
        let effect = rule["effect"].as_str().ok_or(INVALID)?;
        if !pattern(action)
            || resource.is_empty()
            || resource.chars().any(char::is_control)
            || !matches!(effect, "ask" | "allow" | "deny")
        {
            return Err(INVALID);
        }
        if !wildcard_matches(action, "skill") {
            continue;
        }
        if !pattern(resource) || rule.as_object().ok_or(INVALID)?.len() != 3 {
            return Err(CONFLICT);
        }
        if !wildcard_matches(resource, name) {
            continue;
        }
        if action == "skill" && resource == name {
            if effect != "deny" || exact.is_some() {
                return Err(CONFLICT);
            }
            exact = Some(index);
        } else if !add {
            // We would never have inserted a guard over an existing match.
            return Err(CONFLICT);
        }
        effective = Some(effect);
    }

    if !add {
        return json::remove_item(text, COMMENTS, "permissions", exact.ok_or(CONFLICT)?).map(Some);
    }
    match effective {
        Some("deny") => Ok(None),
        Some(_) => Err(CONFLICT),
        None => {
            let rule = json!({"action":"skill","resource":name,"effect":"deny"});
            json::push(text, COMMENTS, "permissions", &rule).map(Some)
        }
    }
}

fn edit_skill<const COMMENTS: bool>(
    text: &str,
    config: &Map<String, Value>,
    name: &str,
    enabled: Option<bool>,
) -> Result<String, &'static str> {
    if name.contains(['*', '?'])
        || (config.contains_key("permission") && !config.contains_key("permissions"))
    {
        return Err("Manage Skill permissions in OpenCode.");
    }
    let mut next = text.to_owned();
    let rules = match config.get("permissions") {
        Some(rules) => rules.as_array().ok_or(INVALID)?.as_slice(),
        None => &[],
    };
    for (index, rule) in rules.iter().enumerate().rev() {
        match skill_effect(rule, Some(name)) {
            Some((_, "allow" | "deny")) => {
                next = json::remove_item(&next, COMMENTS, "permissions", index)?;
            }
            Some(_) => {
                return Err("This Skill has its own permission in OpenCode. Change it there.");
            }
            None => (),
        }
    }
    if let Some(enabled) = enabled {
        let effect = if enabled { "allow" } else { "deny" };
        let rule = json!({ "action": "skill", "resource": name, "effect": effect });
        next = json::push(&next, COMMENTS, "permissions", &rule)?;
    }
    Ok(next)
}

fn read<const COMMENTS: bool>(text: &str) -> Option<Vec<LocalExtension>> {
    let config = json::read(text, COMMENTS)?;
    let config = config.as_object()?;
    let mcp = McpLayout::read(config).ok()?;
    let mut rows: Vec<_> = mcp
        .legacy()
        .filter_map(|(name, server)| {
            if mcp.native.is_some_and(|servers| servers.contains_key(name)) {
                return None;
            }
            server_row(name, server, false)
        })
        .collect();
    if let Some(servers) = mcp.native {
        rows.extend(
            servers
                .iter()
                .filter_map(|(name, server)| server_row(name, server, true)),
        );
    }
    for key in ["plugin", "plugins"] {
        if let Some(plugins) = config.get(key).and_then(Value::as_array) {
            rows.extend(plugins.iter().filter_map(plugin_row));
        }
    }
    Some(rows)
}

fn server_name(name: &str) -> bool {
    !name.trim().is_empty()
        && !name.eq_ignore_ascii_case(AGENT_SERVER)
        && name.len() <= 256
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" _-.".contains(&b))
}

fn server_enabled(server: &Value, native: bool) -> Option<bool> {
    match server.get("type")?.as_str()? {
        "local" => {
            let command = server.get("command")?.as_array()?;
            if command.first()?.as_str()?.trim().is_empty() || !command.iter().all(Value::is_string)
            {
                return None;
            }
        }
        "remote" => {
            let url = server.get("url")?.as_str()?;
            if !["https://", "http://", "{env:", "{file:"]
                .iter()
                .any(|&prefix| {
                    url.strip_prefix(prefix)
                        .is_some_and(|rest| !rest.trim().is_empty())
                })
            {
                return None;
            }
        }
        _ => return None,
    }
    let flag = if native { "disabled" } else { "enabled" };
    match server.get(flag) {
        Some(value) => value.as_bool().map(|value| value != native),
        None => Some(true),
    }
}

fn server_row(name: &str, server: &Value, native: bool) -> Option<LocalExtension> {
    if !server_name(name) {
        return None;
    }
    let remote = (server.get("type").and_then(Value::as_str) == Some("remote"))
        .then(|| server.get("url").and_then(Value::as_str))
        .flatten();
    Some(LocalExtension {
        kind: ExtensionKind::McpServer,
        name: name.to_owned(),
        version: None,
        enabled: Some(server_enabled(server, native)?),
        service: if server.get("type").and_then(Value::as_str) == Some("remote") {
            server
                .get("url")
                .and_then(Value::as_str)
                .and_then(service)
                .map(str::to_owned)
        } else {
            None
        },
        endpoint: remote.and_then(endpoint),
        address: remote.and_then(address),
        plain: server.as_object().is_some_and(|server| {
            plain(
                server.keys().map(String::as_str),
                "url",
                if native { "disabled" } else { "enabled" },
            )
        }),
        skill: None,
    })
}

fn plugin_row(plugin: &Value) -> Option<LocalExtension> {
    let package = match plugin {
        Value::String(package) => package,
        Value::Array(tuple) => match tuple.as_slice() {
            [Value::String(package), Value::Object(_)] => package,
            _ => return None,
        },
        Value::Object(entry) if entry.get("options").is_none_or(Value::is_object) => {
            entry.get("package")?.as_str()?
        }
        _ => return None,
    };
    let (name, version) = match package.rsplit_once('@') {
        Some((name, version)) if !name.is_empty() => {
            if !package_version(version) {
                return None;
            }
            (name, Some(version.to_owned()))
        }
        _ => (package, None),
    };
    let package_segment = |segment: &str| {
        segment
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
            && segment
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    };
    let valid = match name.strip_prefix('@') {
        Some(scoped) => scoped
            .split_once('/')
            .is_some_and(|(scope, name)| package_segment(scope) && package_segment(name)),
        None => package_segment(name),
    };
    valid.then(|| LocalExtension {
        kind: ExtensionKind::Plugin,
        name: name.to_owned(),
        version,
        enabled: None,
        service: None,
        endpoint: None,
        address: None,
        plain: false,
        skill: None,
    })
}

fn package_version(version: &str) -> bool {
    if version.is_empty() || version.len() > 128 || version.trim() != version {
        return false;
    }
    // A single npm tag, or version tokens and separators from an npm range.
    if version
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        && version.as_bytes()[0].is_ascii_alphanumeric()
    {
        return true;
    }
    version.split_ascii_whitespace().all(|part| {
        if matches!(part, "||" | "-") {
            return version.split_ascii_whitespace().count() >= 3;
        }
        let value = part.trim_start_matches(['^', '~', '<', '>', '=']);
        value
            .as_bytes()
            .first()
            .is_some_and(|b| b.is_ascii_digit() || b"*xX".contains(b))
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-+*".contains(&b))
    })
}

fn edit<const COMMENTS: bool>(
    text: &str,
    edit: &ExtensionEdit,
    _: Option<&Path>,
) -> Result<String, &'static str> {
    let config = json::read(text, COMMENTS).ok_or(INVALID)?;
    let config = config.as_object().ok_or(INVALID)?;
    let mcp = McpLayout::read(config)?;

    match edit {
        ExtensionEdit::SkillRule { name, enabled, .. } => {
            edit_skill::<COMMENTS>(text, config, name, *enabled)
        }
        ExtensionEdit::RemoveServer { name } if server_name(name) => {
            if mcp.native.is_some_and(|servers| servers.contains_key(name)) {
                json::set(text, COMMENTS, &["mcp", "servers", name], None)
            } else {
                mcp.legacy().find(|(key, _)| *key == name).ok_or(INVALID)?;
                json::set(text, COMMENTS, &["mcp", name], None)
            }
        }
        ExtensionEdit::AddServer { name, url, enabled } => {
            if !valid_server(name, url) {
                return Err("Use a unique server name and an HTTPS URL.");
            }
            if mcp.legacy().any(|(key, _)| key.eq_ignore_ascii_case(name))
                || mcp
                    .native
                    .is_some_and(|servers| servers.keys().any(|key| key.eq_ignore_ascii_case(name)))
            {
                return Err("An OpenCode declaration already uses this server name.");
            }
            let use_legacy = mcp.native.is_none()
                && (mcp
                    .legacy()
                    .any(|(_, server)| server_enabled(server, false).is_some())
                    || (config.contains_key("plugin") && !config.contains_key("plugins")));
            if use_legacy {
                json::set(
                    text,
                    COMMENTS,
                    &["mcp", name],
                    Some(json!({
                        "type": "remote", "url": url, "enabled": enabled
                    })),
                )
            } else {
                json::set(
                    text,
                    COMMENTS,
                    &["mcp", "servers", name],
                    Some(json!({
                        "type": "remote", "url": url, "disabled": !enabled
                    })),
                )
            }
        }
        ExtensionEdit::SetEnabled {
            extension: ExtensionKind::McpServer,
            name,
            enabled,
        } if server_name(name) => {
            if let Some(server) = mcp.native.and_then(|servers| servers.get(name)) {
                server_enabled(server, true).ok_or(INVALID)?;
                json::set(
                    text,
                    COMMENTS,
                    &["mcp", "servers", name, "disabled"],
                    Some(json!(!enabled)),
                )
            } else {
                let (_, server) = mcp.legacy().find(|(key, _)| *key == name).ok_or(INVALID)?;
                server_enabled(server, false).ok_or(INVALID)?;
                json::set(
                    text,
                    COMMENTS,
                    &["mcp", name, "enabled"],
                    Some(json!(enabled)),
                )
            }
        }
        _ => Err(INVALID),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_temporary_guard_only_changes_an_unclaimed_skill() {
        let Config(_, Some(writer)) = JSONC else {
            panic!("expected writable JSONC")
        };
        let Some(SkillRules::GuardedNames { guard, read }) = writer.skill_rules else {
            panic!("expected a guard")
        };
        let source = r#"{"permissions":[{"action":"skill","resource":"other","effect":"ask"} // keep
], "theme": "dark",}"#;
        let guarded = guard(source, "review", true).unwrap().unwrap();
        assert_eq!(
            read(&guarded).unwrap(),
            [("other".to_owned(), true), ("review".to_owned(), false)]
        );
        assert_eq!(guard(&guarded, "review", true), Ok(None));
        assert_eq!(
            guard(&guarded, "review", false).unwrap().as_deref(),
            Some(source)
        );
        assert!(guard(source, "review", false).is_err());

        let fresh = guard_skill::<false>("", "review", true).unwrap().unwrap();
        assert_eq!(
            skill_rules::<false>(&fresh).unwrap(),
            [("review".to_owned(), false)]
        );
        let denied = r#"{"permissions":[{"action":"*","resource":"*","effect":"allow"},{"action":"s*","resource":"rev?ew","effect":"deny"}]}"#;
        assert_eq!(guard(denied, "review", true), Ok(None));
        assert!(guard(denied, "review", false).is_err());
    }

    #[test]
    fn a_temporary_guard_does_not_override_or_clean_up_user_choices() {
        for text in [
            r#"{"permission":"deny","permissions":[]}"#,
            r#"{"permissions":[{"action":"*","resource":"*","effect":"allow"}]}"#,
            r#"{"permissions":[{"action":"skill","resource":"review","effect":"ask"}]}"#,
            r#"{"permissions":[{"action":"skill","resource":"review","effect":"allow"}]}"#,
            r#"{"permissions":[{"action":"skill","resource":"review","effect":"deny"},{"action":"skill","resource":"re*","effect":"allow"}]}"#,
            r#"{"permissions":[{"action":"skill","resource":"review","effect":"deny"},{"action":"skill","resource":"review","effect":"deny"}]}"#,
            r#"{"permissions":[{"action":"skill","resource":"review","effect":"deny","if":"custom"}]}"#,
            r#"{"permissions":[{"action":"skill","resource":"review"}]}"#,
            r#"{"permissions":[{"action":"skill","resource":"re[av]*","effect":"deny"}]}"#,
            r#"{"agents":{"build":{"permissions":[{"action":"skill","resource":"*","effect":"allow"}]}}}"#,
        ] {
            assert!(guard_skill::<false>(text, "review", true).is_err());
            assert!(guard_skill::<false>(text, "review", false).is_err());
        }
    }

    #[test]
    fn a_skill_rule_wins_over_earlier_patterns_and_leaves_no_trace() {
        let initial = "{\"permissions\":[{\"action\":\"skill\",\"resource\":\"*\",\"effect\":\"allow\"} // all\n]}";
        let rule = |enabled| ExtensionEdit::SkillRule {
            directory: "d".into(),
            name: "review".into(),
            revision: "1".into(),
            enabled,
        };
        let off = edit::<true>(initial, &rule(Some(false)), None).unwrap();
        assert_eq!(
            skill_rules::<true>(&off).unwrap(),
            [("*".to_owned(), true), ("review".to_owned(), false)]
        );
        let rules = json::read(&off, true).unwrap()["permissions"].clone();
        assert_eq!(rules[1]["effect"], "deny");
        assert_eq!(edit::<true>(&off, &rule(None), None).unwrap(), initial);
        let later = r#"{"permissions":[{"action":"skill","resource":"review","effect":"deny"},{"action":"skill","resource":"re*","effect":"allow"}]}"#;
        assert_eq!(
            skill_rules::<true>(later).unwrap(),
            [("review".to_owned(), true)]
        );
        assert!(edit::<true>(r#"{"permission":"ask"}"#, &rule(Some(false)), None).is_err());
    }

    #[test]
    fn reads_jsonc_declarations_without_exposing_private_values() {
        let text = r#"{
          // Native and legacy declarations can coexist.
          "mcp": {
            "figma": {"type":"remote","url":"http://localhost:8080/mcp","enabled":false},
            "legacy": {"type":"remote","url":"https://private.example/mcp?key=token"},
            "servers": {
              "figma": {"type":"remote","url":"https://mcp.figma.com/mcp"},
              "local": {"type":"local","command":["/private/tool","secret-arg"],"disabled":true},
            },
          },
          "plugin": [
            ["@acme/tool@1.2.0", {"token":"secret"}],
            ["ambiguous@2.0.0","secret"],
            "repo/private",
            "opencode-private@https://user:password@example.com",
            "opencode-private@TOKEN=secret",
          ],
          "plugins": [{"package":"modern@^2.0.0","options":{"key":"secret"}}, "bare"],
        }"#;
        assert!(read::<false>(text).is_none());
        let rows = read::<true>(text).unwrap();
        let rows: Vec<_> = rows
            .iter()
            .map(|row| {
                (
                    row.name.as_str(),
                    row.version.as_deref(),
                    row.enabled,
                    row.service.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("legacy", None, Some(true), None),
                ("figma", None, Some(true), Some("figma")),
                ("local", None, Some(false), None),
                ("@acme/tool", Some("1.2.0"), None, None),
                ("modern", Some("^2.0.0"), None, None),
                ("bare", None, None, None),
            ]
        );
    }

    #[test]
    fn switches_native_jsonc_in_place_and_refuses_an_invalid_server() {
        let text = r#"{
            "mcp": {
                "servers": {
                    // Keep the local command and its settings.
                    "example": {"type":"local","command":["example","--arg"],"disabled":false,},
                    "invalid": {"type":"local","command":[]},
                },
            },
            "plugins": ["my-plugin@1.2.0"],
        }"#;
        let toggle = |name: &str| ExtensionEdit::SetEnabled {
            extension: ExtensionKind::McpServer,
            name: name.into(),
            enabled: false,
        };
        assert_eq!(
            edit::<true>(text, &toggle("example"), None).unwrap(),
            text.replace("disabled\":false", "disabled\":true")
        );
        assert!(edit::<true>(text, &toggle("invalid"), None).is_err());
    }

    #[test]
    fn distinguishes_a_legacy_server_named_servers_from_the_native_collection() {
        let legacy = r#"{
            "mcp": {
                // This object is the server itself.
                "servers": {"type":"local","command":["example"],"enabled":true,},
            },
        }"#;
        let native = r#"{
            "mcp": {
                // This object contains the server.
                "servers": {"servers":{"type":"local","command":["example"],"disabled":false,},},
            },
        }"#;
        let add = ExtensionEdit::AddServer {
            name: "new-server".into(),
            url: "https://mcp.linear.app/mcp".into(),
            enabled: false,
        };
        let toggle = ExtensionEdit::SetEnabled {
            extension: ExtensionKind::McpServer,
            name: "servers".into(),
            enabled: false,
        };

        for text in [legacy, native] {
            let rows = read::<true>(text).unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].name, "servers");
            assert_eq!(rows[0].enabled, Some(true));
        }
        assert_eq!(
            edit::<true>(legacy, &toggle, None).unwrap(),
            legacy.replace("enabled\":true", "enabled\":false")
        );
        assert_eq!(
            edit::<true>(native, &toggle, None).unwrap(),
            native.replace("disabled\":false", "disabled\":true")
        );

        let added_legacy = edit::<true>(legacy, &add, None).unwrap();
        assert!(added_legacy.contains("// This object is the server itself."));
        let mut expected_legacy = json::read(legacy, true).unwrap();
        expected_legacy["mcp"]["new-server"] =
            json!({"type":"remote", "url":"https://mcp.linear.app/mcp", "enabled":false});
        assert_eq!(json::read(&added_legacy, true), Some(expected_legacy));

        let added_native = edit::<true>(native, &add, None).unwrap();
        assert!(added_native.contains("// This object contains the server."));
        let mut expected_native = json::read(native, true).unwrap();
        expected_native["mcp"]["servers"]["new-server"] =
            json!({"type":"remote", "url":"https://mcp.linear.app/mcp", "disabled":true});
        assert_eq!(json::read(&added_native, true), Some(expected_native));
    }

    #[test]
    fn rejects_ambiguous_or_malformed_servers_objects() {
        let add = ExtensionEdit::AddServer {
            name: "new-server".into(),
            url: "https://mcp.linear.app/mcp".into(),
            enabled: false,
        };
        for text in [
            r#"{"mcp":{"servers":{"type":"local","command":[],"enabled":true}}}"#,
            r#"{"mcp":{"servers":{"type":"local","command":["outer"],"inner":{"type":"local","command":["inner"]}}}}"#,
            r#"{"mcp":{"servers":false}}"#,
        ] {
            assert!(read::<false>(text).is_none());
            assert!(edit::<false>(text, &add, None).is_err());
        }
    }

    #[test]
    fn adds_a_disabled_server_in_the_existing_dialect_and_defaults_to_native() {
        let add = ExtensionEdit::AddServer {
            name: "new-server".into(),
            url: "https://mcp.linear.app/mcp".into(),
            enabled: false,
        };
        let legacy = r#"{"mcp":{"old":{"type":"local","command":["example"],"enabled":true}}}"#;
        let edited = edit::<false>(legacy, &add, None).unwrap();
        let mut expected = json::read(legacy, false).unwrap();
        expected["mcp"]["new-server"] = json!({
            "type": "remote", "url": "https://mcp.linear.app/mcp", "enabled": false,
        });
        assert_eq!(json::read(&edited, false), Some(expected));
        assert!(edit::<false>(&edited, &add, None).is_err());

        let edited = edit::<false>("", &add, None).unwrap();
        let native = json::read(&edited, false).unwrap();
        assert_eq!(
            native["mcp"]["servers"]["new-server"],
            json!({"type": "remote", "url": "https://mcp.linear.app/mcp", "disabled": true})
        );
        let unsafe_add = ExtensionEdit::AddServer {
            name: "new-server".into(),
            url: "https://user:password@example.com".into(),
            enabled: false,
        };
        assert!(edit::<false>("", &unsafe_add, None).is_err());
    }
}
