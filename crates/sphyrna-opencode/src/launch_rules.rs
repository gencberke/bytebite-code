//! The `OPENCODE_CONFIG_CONTENT` value a Manual, Accept edits or Plan launch
//! carries (spec, Runtime modes). OpenCode ranks it after the user's global
//! and project files and the last matching rule wins (P1, observed), so:
//!
//! 1. the app's asks before every edit and every shell command;
//! 2. the user's own global and project rules again, in full and in order,
//!    so a later allow or deny of theirs still wins over the asks (decision
//!    8). One change: an allow that covers `edit` or `shell` asks instead, so
//!    Manual still asks;
//! 3. every agent's rules the user configured (`agents.<name>.permissions`),
//!    changed the same way, as that agent's rules: an agent's rules rank after
//!    every global rule, the app's asks included, and the launch value's
//!    agent rules after the user's (observed with 2.4.5), so a user's allow
//!    for `build` or for a subagent would otherwise run without asking;
//! 4. for `plan`, Plan's read-only policy first, because the app's `edit` ask
//!    would otherwise come after Plan's own denial; then each of the user's
//!    global and project denials that covers `edit`, as an `edit` denial, so
//!    the policy's allow of Plan's own folder never overrides it (agent rules
//!    rank after every global rule, observed with 2.4.5); then the user's own
//!    `agents.plan` rules.
//!
//! Nothing is written to the user's files.
use serde_json::{Map, Value, json};
use sphyrna_provider::RuntimeRegistry;
use std::{collections::BTreeMap, path::Path, sync::Arc};

pub(crate) const VARIABLE: &str = "OPENCODE_CONFIG_CONTENT";

/// The actions the app's asks cover.
const ASKED: [&str; 2] = ["edit", "shell"];

/// The user's own rules, in order and already changed for the launch value.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct UserRules {
    /// Every source's top-level `permissions`.
    global: Vec<Value>,
    /// Every source's `agents.<name>.permissions`, by agent.
    agents: BTreeMap<String, Vec<Value>>,
}

fn rule(action: &str, resource: &str, effect: &str) -> Value {
    json!({"action": action, "resource": resource, "effect": effect})
}

/// The rules a launch with the app's asks carries.
pub(crate) fn config_content(user: &UserRules) -> String {
    let mut permissions = vec![rule("edit", "*", "ask"), rule("shell", "*", "ask")];
    permissions.extend(user.global.iter().cloned());
    let mut plan = vec![
        rule("edit", "*", "deny"),
        rule("edit", "~/.opencode/plan/*", "allow"),
    ];
    // Only denials: a user's allow or ask repeated here would loosen Plan's
    // read-only policy. Each is narrowed to `edit`, the one action the policy
    // allows, so a wildcard denial followed by the user's own allows (such as
    // `* *` deny, then `read *` allow) still lets Plan read.
    plan.extend(
        user.global
            .iter()
            .filter(|rule_value| {
                rule_value["effect"] == "deny"
                    && rule_value["action"]
                        .as_str()
                        .is_some_and(|action| wildcard_matches(action, "edit"))
            })
            .filter_map(|rule_value| rule_value["resource"].as_str())
            .map(|resource| rule("edit", resource, "deny")),
    );
    let mut agents = Map::new();
    agents.insert("plan".into(), json!({ "permissions": plan }));
    for (agent, rules) in &user.agents {
        let entry = agents
            .entry(agent.clone())
            .or_insert_with(|| json!({"permissions": []}));
        if let Some(list) = entry["permissions"].as_array_mut() {
            list.extend(rules.iter().cloned());
        }
    }
    json!({"permissions": permissions, "agents": agents}).to_string()
}

/// Whether OpenCode's wildcard `pattern` (`*` any text, `?` one character)
/// matches all of `text`.
fn wildcard_matches(pattern: &str, text: &str) -> bool {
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

/// One of the user's rules as the launch value repeats it. An allow of `edit`
/// or `shell` becomes an ask; an allow whose wildcard action also covers them
/// stays, followed by an ask for each covered action on the same resource, so
/// the other actions it allows stay allowed.
fn replayed(rule_value: &Value, into: &mut Vec<Value>) -> Result<(), ()> {
    let (Some(action), Some(resource), Some(effect)) = (
        rule_value["action"].as_str(),
        rule_value["resource"].as_str(),
        rule_value["effect"].as_str(),
    ) else {
        return Err(());
    };
    if !matches!(effect, "allow" | "ask" | "deny") {
        return Err(());
    }
    if effect == "allow" && ASKED.contains(&action) {
        into.push(rule(action, resource, "ask"));
        return Ok(());
    }
    into.push(rule(action, resource, effect));
    if effect == "allow" {
        for asked in ASKED {
            if wildcard_matches(action, asked) {
                into.push(rule(asked, resource, "ask"));
            }
        }
    }
    Ok(())
}

/// The user's own rules from `opencode --standalone debug config`: one entry
/// per configuration source, each document's content normalized to the
/// `permissions` list (observed with 2.4.5, also for the older `permission`
/// map). Unlike `debug agents`, it lists only the user's own sources, not
/// OpenCode's built-in agent rules. A rule this app cannot repeat makes the
/// whole listing unreadable: dropping it would quietly change what it means.
pub(crate) fn user_rules(listing: &str) -> Result<UserRules, String> {
    let unknown =
        || "OpenCode reported its configuration in a form this app cannot read".to_owned();
    let sources: Value = serde_json::from_str(listing).map_err(|_| unknown())?;
    let mut user = UserRules::default();
    let add = |rules: Option<&Value>, into: &mut Vec<Value>| -> Result<(), String> {
        let Some(rules) = rules else { return Ok(()) };
        for rule_value in rules.as_array().ok_or_else(unknown)? {
            replayed(rule_value, into).map_err(|()| unknown())?;
        }
        Ok(())
    };
    for source in sources.as_array().ok_or_else(unknown)? {
        let info = &source["info"];
        add(info.get("permissions"), &mut user.global)?;
        let Some(agents) = info.get("agents") else {
            continue;
        };
        for (agent, settings) in agents.as_object().ok_or_else(unknown)? {
            if !settings.is_object() {
                return Err(unknown());
            }
            if let Some(rules) = settings.get("permissions") {
                add(Some(rules), user.agents.entry(agent.clone()).or_default())?;
            }
        }
    }
    Ok(user)
}

/// Read the user's rules for a launch in `workspace`, where OpenCode finds
/// the project's files. `--standalone` keeps OpenCode's background service
/// from starting. A launch never goes ahead without them: the app's asks
/// alone would turn the user's allows and denials into questions.
pub(crate) async fn read(
    executable: &Path,
    workspace: &Path,
    registry: Option<Arc<dyn RuntimeRegistry>>,
) -> Result<String, String> {
    // Every source is printed whole, providers and agents included, so it is
    // read up to 2 MiB.
    let user = sphyrna_runtime::probe_bounded(
        executable,
        workspace,
        &["--standalone", "debug", "config"],
        registry,
        None,
        sphyrna_runtime::LISTING_OUTPUT_LIMIT,
        crate::listing_failure,
        |output| {
            if !output.success {
                return Err("OpenCode did not report its configuration".into());
            }
            user_rules(&String::from_utf8_lossy(&output.bytes))
        },
    )
    .await
    .map_err(|error| {
        format!("{error}. Your OpenCode permission rules are needed before a Turn can start.")
    })?;
    Ok(config_content(&user))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_source_is_repeated_in_order_with_edit_and_shell_allows_asking() {
        // The shape `debug config` printed for a global file, its folder, a
        // project file and an inline value (2.4.5, observed).
        let listing = r#"[
            {"type":"document","path":"/home/.config/opencode/opencode.json","info":{
                "permissions":[{"action":"shell","resource":"*","effect":"deny"},
                               {"action":"shell","resource":"git status","effect":"allow"},
                               {"action":"edit","resource":"*","effect":"allow"},
                               {"action":"webfetch","resource":"*","effect":"allow"},
                               {"action":"*","resource":"secret/*","effect":"deny"},
                               {"action":"*","resource":"docs/*","effect":"allow"},
                               {"action":"read","resource":".env","effect":"ask"}],
                "agents":{"build":{"permissions":[{"action":"webfetch","resource":"*","effect":"deny"},
                                                  {"action":"shell","resource":"*","effect":"allow"}]},
                          "plan":{"permissions":[{"action":"edit","resource":"~/.opencode/plan/*","effect":"deny"},
                                                 {"action":"edit","resource":"PLAN.md","effect":"allow"}]},
                          "reviewer":{"description":"Reviews code"}}}},
            {"type":"directory","path":"/home/.config/opencode"},
            {"type":"document","path":"/work/opencode.json","info":{
                "permissions":[{"action":"edit","resource":"secret/*","effect":"deny"}],
                "agents":{"build":{"permissions":[{"action":"*","resource":"*","effect":"allow"}]}}}},
            {"type":"document","info":{"model":"opencode/big-pickle"}}
        ]"#;
        let user = user_rules(listing).unwrap();
        assert_eq!(
            user,
            UserRules {
                global: vec![
                    rule("shell", "*", "deny"),
                    rule("shell", "git status", "ask"),
                    rule("edit", "*", "ask"),
                    rule("webfetch", "*", "allow"),
                    rule("*", "secret/*", "deny"),
                    rule("*", "docs/*", "allow"),
                    rule("edit", "docs/*", "ask"),
                    rule("shell", "docs/*", "ask"),
                    rule("read", ".env", "ask"),
                    rule("edit", "secret/*", "deny"),
                ],
                agents: BTreeMap::from([
                    (
                        "build".into(),
                        vec![
                            rule("webfetch", "*", "deny"),
                            rule("shell", "*", "ask"),
                            rule("*", "*", "allow"),
                            rule("edit", "*", "ask"),
                            rule("shell", "*", "ask"),
                        ]
                    ),
                    (
                        "plan".into(),
                        vec![
                            rule("edit", "~/.opencode/plan/*", "deny"),
                            rule("edit", "PLAN.md", "ask"),
                        ]
                    ),
                ]),
            }
        );
        let value: Value = serde_json::from_str(&config_content(&user)).unwrap();
        let permissions = value["permissions"].as_array().unwrap();
        assert_eq!(
            permissions[..2],
            [rule("edit", "*", "ask"), rule("shell", "*", "ask")]
        );
        assert_eq!(permissions[2..], user.global);
        // Plan's own policy comes first, then the user's global denials that
        // cover edits, as edit denials; every agent's rules follow, in order.
        assert_eq!(
            value["agents"],
            json!({
                "plan": {"permissions": [
                    rule("edit", "*", "deny"),
                    rule("edit", "~/.opencode/plan/*", "allow"),
                    rule("edit", "secret/*", "deny"),
                    rule("edit", "secret/*", "deny"),
                    rule("edit", "~/.opencode/plan/*", "deny"),
                    rule("edit", "PLAN.md", "ask"),
                ]},
                "build": {"permissions": user.agents["build"]},
            })
        );
        // Without the user's agent rules, Plan's policy is still carried.
        let value: Value = serde_json::from_str(&config_content(&UserRules::default())).unwrap();
        assert_eq!(
            value["agents"],
            json!({"plan": {"permissions": [
                rule("edit", "*", "deny"),
                rule("edit", "~/.opencode/plan/*", "allow"),
            ]}})
        );
        assert_eq!(user_rules("[]"), Ok(UserRules::default()));
        for unreadable in [
            "not json",
            "{}",
            r#"[{"info":{"permissions":{"edit":"deny"}}}]"#,
            r#"[{"info":{"permissions":[{"action":"edit","effect":"deny"}]}}]"#,
            r#"[{"info":{"permissions":[{"action":"edit","resource":"*","effect":"maybe"}]}}]"#,
            r#"[{"info":{"agents":{"plan":{"permissions":[{"action":"edit"}]}}}}]"#,
            r#"[{"info":{"agents":{"build":{"permissions":{"edit":"allow"}}}}}]"#,
            r#"[{"info":{"agents":["build"]}}]"#,
            r#"[{"info":{"agents":{"build":"allow"}}}]"#,
        ] {
            assert!(user_rules(unreadable).is_err(), "{unreadable}");
        }
    }

    #[test]
    fn wildcard_actions_cover_what_they_match() {
        for (pattern, text, matches) in [
            ("*", "edit", true),
            ("e*", "edit", true),
            ("?dit", "edit", true),
            ("*it", "edit", true),
            ("edit", "edit", true),
            ("read", "edit", false),
            ("ed", "edit", false),
            ("s*l", "edit", false),
            ("*x*", "shell", false),
        ] {
            assert_eq!(wildcard_matches(pattern, text), matches, "{pattern} {text}");
        }
    }
}
