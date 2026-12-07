//! The `OPENCODE_CONFIG_CONTENT` value a Manual, Accept edits or Plan launch
//! carries (spec, Runtime modes). OpenCode ranks it after the user's global
//! and project files and the last matching rule wins (P1, observed), so:
//!
//! 1. the app's asks before every edit and every shell command;
//! 2. the user's own `deny` rules again, so they stay denials (decision 8);
//! 3. Plan's read-only policy again as `agents.plan.permissions`, because the
//!    app's `edit` ask would otherwise come after Plan's own denial.
//!
//! Agent rules rank after every global rule, so the user's own agent rules
//! need no repeating. Nothing is written to the user's files.
use serde_json::{Value, json};
use sphyrna_provider::RuntimeRegistry;
use std::{path::Path, sync::Arc};

pub(crate) const VARIABLE: &str = "OPENCODE_CONFIG_CONTENT";

/// The rules a launch with the app's asks carries.
pub(crate) fn config_content(user_denials: &[Value]) -> String {
    let rule = |action: &str, resource: &str, effect: &str| json!({"action": action, "resource": resource, "effect": effect});
    let mut permissions = vec![rule("edit", "*", "ask"), rule("shell", "*", "ask")];
    permissions.extend(user_denials.iter().cloned());
    json!({
        "permissions": permissions,
        "agents": {"plan": {"permissions": [
            rule("edit", "*", "deny"),
            rule("edit", "~/.opencode/plan/*", "allow"),
        ]}}
    })
    .to_string()
}

/// The user's own `deny` rules, in order, from `opencode --standalone debug
/// config`: one entry per configuration source, each document's content
/// normalized to the `permissions` list (observed with 2.4.5, also for the
/// older `permission` map). Unlike `debug agents`, it lists only the user's
/// own sources, not OpenCode's built-in agent rules.
pub(crate) fn user_denials(listing: &str) -> Result<Vec<Value>, String> {
    let unknown =
        || "OpenCode reported its configuration in a form this app cannot read".to_owned();
    let sources: Value = serde_json::from_str(listing).map_err(|_| unknown())?;
    let mut denials = vec![];
    for source in sources.as_array().ok_or_else(unknown)? {
        let Some(rules) = source["info"].get("permissions") else {
            continue;
        };
        for rule in rules.as_array().ok_or_else(unknown)? {
            if rule["effect"] != "deny" {
                continue;
            }
            // A denial this app cannot repeat would quietly become an ask.
            let (Some(action), Some(resource)) =
                (rule["action"].as_str(), rule["resource"].as_str())
            else {
                return Err(unknown());
            };
            denials.push(json!({"action": action, "resource": resource, "effect": "deny"}));
        }
    }
    Ok(denials)
}

/// Read the user's denials for a launch in `workspace`, where OpenCode finds
/// the project's files. `--standalone` keeps OpenCode's background service
/// from starting. A launch never goes ahead without them: the app's asks
/// alone would turn the user's denials into questions.
pub(crate) async fn read(
    executable: &Path,
    workspace: &Path,
    registry: Option<Arc<dyn RuntimeRegistry>>,
) -> Result<String, String> {
    // Every source is printed whole, providers and agents included, so it is
    // read up to 2 MiB.
    let denials = sphyrna_runtime::probe_bounded(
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
            user_denials(&String::from_utf8_lossy(&output.bytes))
        },
    )
    .await
    .map_err(|error| {
        format!("{error}. Your OpenCode permission rules are needed before a Turn can start.")
    })?;
    Ok(config_content(&denials))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn denials_come_from_every_source_in_order_and_nothing_else() {
        // The shape `debug config` printed for a global file, its folder, a
        // project file and an inline value (2.4.5, observed).
        let listing = r#"[
            {"type":"document","path":"/home/.config/opencode/opencode.json","info":{
                "permissions":[{"action":"shell","resource":"rm *","effect":"deny"},
                               {"action":"edit","resource":"*","effect":"allow"}],
                "agents":{"build":{"permissions":[{"action":"webfetch","resource":"*","effect":"deny"}]}}}},
            {"type":"directory","path":"/home/.config/opencode"},
            {"type":"document","path":"/work/opencode.json","info":{
                "permissions":[{"action":"edit","resource":"secret/*","effect":"deny"}]}},
            {"type":"document","info":{"model":"opencode/big-pickle"}}
        ]"#;
        assert_eq!(
            user_denials(listing),
            Ok(vec![
                json!({"action":"shell","resource":"rm *","effect":"deny"}),
                json!({"action":"edit","resource":"secret/*","effect":"deny"}),
            ])
        );
        assert_eq!(user_denials("[]"), Ok(vec![]));
        for unreadable in [
            "not json",
            "{}",
            r#"[{"info":{"permissions":{"edit":"deny"}}}]"#,
            r#"[{"info":{"permissions":[{"action":"edit","effect":"deny"}]}}]"#,
        ] {
            assert!(user_denials(unreadable).is_err(), "{unreadable}");
        }
    }
}
