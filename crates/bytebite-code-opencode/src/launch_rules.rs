//! Manual mode narrows each agent's effective edit and shell policy in the
//! launched process only. Read the merged policy including built-in agents
//! so e.g. Explore's own shell allow cannot bypass the global ask.
use bytebite_code_provider::RuntimeRegistry;
use serde_json::{Value, json};
use std::{path::Path, sync::Arc};

pub(crate) const VARIABLE: &str = "OPENCODE_CONFIG_CONTENT";

/// Whether OpenCode's wildcard `pattern` (`*` any text, `?` one character)
/// matches all of `text`.
pub(crate) fn wildcard_matches(pattern: &str, text: &str) -> bool {
    let (pattern, text): (Vec<char>, Vec<char>) =
        (pattern.chars().collect(), text.chars().collect());
    // The classic two-pointer match with backtracking to the last `*`.
    let (mut p, mut t, mut star, mut mark) = (0, 0, None, 0);
    while t < text.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            mark = t;
            p += 1;
        } else if let Some(position) = star {
            p = position + 1;
            mark += 1;
            t = mark;
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|character| *character == '*')
}

fn restricted_config(
    listing: &[u8],
    inherited: Option<&str>,
    read_only: bool,
) -> Result<String, String> {
    let unknown = || "Cannot safely apply OpenCode permissions".to_owned();
    let agents: Value = serde_json::from_slice(listing).map_err(|_| unknown())?;
    let mut config: Value =
        serde_json::from_str(inherited.filter(|s| !s.trim().is_empty()).unwrap_or("{}"))
            .map_err(|_| unknown())?;
    let overrides = config
        .as_object_mut()
        .ok_or_else(unknown)?
        .entry("agents")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(unknown)?;
    let agent_tools = bytebite_code_provider::AGENT_TOOLS
        .iter()
        .map(|tool| format!("{}_{tool}", bytebite_code_provider::AGENT_SERVER))
        .collect::<Vec<_>>();
    let mut build = false;
    for agent in agents.as_array().ok_or_else(unknown)? {
        let name = agent["id"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(unknown)?;
        build |= name == "build";
        // Last matching rule wins. Replay in the same order, scoped only
        // to the two actions, retaining denials and narrowing allows to asks.
        // Deny unlisted actions (including third-party MCP and arbitrary shell), then
        // replay only the original read permissions. Never override a user's denial.
        let mut rules = if read_only {
            vec![json!({"action":"*", "resource":"*", "effect":"deny"})]
        } else {
            vec![]
        };
        let mut covered = [false; 2];
        for native in agent["permissions"].as_array().ok_or_else(unknown)? {
            let pattern = native["action"].as_str().ok_or_else(unknown)?;
            let resource = native["resource"].as_str().ok_or_else(unknown)?;
            let effect = match native["effect"].as_str() {
                Some("allow" | "ask") => "ask",
                Some("deny") => "deny",
                _ => return Err(unknown()),
            };
            if read_only {
                for action in ["read", "glob", "grep", "list"]
                    .into_iter()
                    .chain(agent_tools.iter().map(String::as_str))
                {
                    if wildcard_matches(pattern, action) {
                        let effect = if native["effect"] == "allow" {
                            "allow"
                        } else {
                            "deny"
                        };
                        rules.push(json!({"action":action,"resource":resource,"effect":effect}));
                    }
                }
                continue;
            }
            for (index, action) in ["edit", "shell"].iter().enumerate() {
                if wildcard_matches(pattern, action) {
                    covered[index] |= resource == "*";
                    rules.push(json!({"action":action,"resource":resource,"effect":effect}));
                }
            }
        }
        if !read_only && !covered.into_iter().all(|known| known) {
            return Err(unknown());
        }
        let settings = overrides
            .entry(name)
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .ok_or_else(unknown)?;
        let existing = settings
            .entry("permissions")
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or_else(unknown)?;
        existing.extend(rules);
    }
    if !build {
        return Err(unknown());
    }
    Ok(config.to_string())
}

pub(crate) async fn read(
    executable: &Path,
    workspace: &Path,
    registry: Option<Arc<dyn RuntimeRegistry>>,
    read_only: bool,
) -> Result<String, String> {
    let inherited = std::env::var_os(VARIABLE)
        .map(|s| {
            s.into_string()
                .map_err(|_| "Unreadable OpenCode configuration")
        })
        .transpose()?;
    bytebite_code_runtime::probe_bounded(
        executable,
        workspace,
        &["--standalone", "debug", "agents"],
        registry,
        None,
        bytebite_code_runtime::LISTING_OUTPUT_LIMIT,
        bytebite_code_runtime::ProcessPolicy::default(),
        crate::listing_failure,
        move |output| {
            if !output.success {
                return Err("OpenCode did not report its agent permissions".into());
            }
            restricted_config(&output.bytes, inherited.as_deref(), read_only)
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    fn manual_config(listing: &[u8], inherited: Option<&str>) -> Result<String, String> {
        restricted_config(listing, inherited, false)
    }
    #[test]
    fn blank_inline_config_is_absent_but_invalid_json_is_refused() {
        let listing =
            br#"[{"id":"build","permissions":[{"action":"*","resource":"*","effect":"allow"}]}]"#;
        let baseline = manual_config(listing, None).unwrap();
        for blank in ["", "  \n\t"] {
            assert_eq!(manual_config(listing, Some(blank)).unwrap(), baseline);
        }
        assert!(manual_config(listing, Some(" {")).is_err());
    }

    #[test]
    fn read_only_keeps_private_reads_blocked_and_restricts_every_agent() {
        let listing = ["build", "explore"].map(|id| {
            json!({"id":id,"permissions":[
                {"action":"*","resource":"*","effect":"allow"},
                {"action":"read","resource":"private/*","effect":"deny"},
                {"action":"shell","resource":"*","effect":"allow"}
            ]})
        });
        let config: Value = serde_json::from_str(
            &restricted_config(&serde_json::to_vec(&listing).unwrap(), None, true).unwrap(),
        )
        .unwrap();
        for agent in ["build", "explore"] {
            let rules = config["agents"][agent]["permissions"].as_array().unwrap();
            let allowed = |action, resource| {
                rules
                    .iter()
                    .rev()
                    .find(|rule| {
                        wildcard_matches(rule["action"].as_str().unwrap(), action)
                            && wildcard_matches(rule["resource"].as_str().unwrap(), resource)
                    })
                    .is_some_and(|rule| rule["effect"] == "allow")
            };
            assert!(allowed("read", "main.rs"));
            assert!(!allowed("read", "private/data"));
            for action in ["shell", "edit", "external_write", "bytebite-code_unknown"] {
                assert!(!allowed(action, "main.rs"));
            }
        }
    }

    #[test]
    fn manual_preserves_denials_and_agent_specific_rules_without_replaying_unrelated_permissions() {
        let listing = json!([{"id":"build","permissions":[
            {"action":"*","resource":"*","effect":"allow"},
            {"action":"s*l","resource":"private/*","effect":"deny"},
            {"action":"shell","resource":"private/test","effect":"allow"},
            {"action":"read","resource":"*","effect":"allow"}
        ]}]);
        let config: Value = serde_json::from_str(
            &manual_config(
                &serde_json::to_vec(&listing).unwrap(),
                Some(r#"{"agents":{"build":{"description":"keep"}}}"#),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(config["agents"]["build"]["description"], "keep");
        assert_eq!(
            config["agents"]["build"]["permissions"],
            json!([
                {"action":"edit","resource":"*","effect":"ask"},
                {"action":"shell","resource":"*","effect":"ask"},
                {"action":"shell","resource":"private/*","effect":"deny"},
                {"action":"shell","resource":"private/test","effect":"ask"}
            ])
        );
        assert!(manual_config(b"[]", None).is_err());
        assert!(manual_config(br#"[{"id":"build","permissions":[{}]}]"#, None).is_err());
    }
}
