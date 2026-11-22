// What a Codex shell command did, from the `commandActions` Codex parses out of it, so the
// timeline can say "Read docs/status.md" instead of the raw `/bin/zsh -lc '…'`. Only a command
// whose every part reads, every part lists or every part searches gets an action; anything
// else, including an unparsed part, stays a plain command.
use serde_json::Value;
use sphyrna_contracts::{ToolAction, ToolActionKind};
use std::path::Path;

pub(super) fn command_action(native: &Value) -> Option<ToolAction> {
    let actions = native["commandActions"]
        .as_array()
        .filter(|a| !a.is_empty())?;
    let cwd = native["cwd"].as_str().map(Path::new);
    let kind = match actions[0]["type"].as_str()? {
        "read" => ToolActionKind::Read,
        "listFiles" => ToolActionKind::List,
        "search" => ToolActionKind::Search,
        _ => return None,
    };
    let mut targets: Vec<String> = Vec::new();
    for action in actions {
        if action["type"] != actions[0]["type"] {
            return None;
        }
        let text = |key: &str| {
            action[key]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        };
        let path = |key: &str| text(key).map(|p| relative(p, cwd));
        let target = match kind {
            ToolActionKind::Read => path("path").or_else(|| text("name").map(Into::into)),
            // A listing without a path names none; the UI shows the command instead.
            ToolActionKind::List => path("path"),
            _ => match (text("query"), path("path")) {
                (Some(query), Some(within)) => Some(format!("{query} in {within}")),
                (Some(query), None) => Some(query.into()),
                (None, within) => within,
            },
        };
        if let Some(target) = target.filter(|t| !targets.contains(t)) {
            targets.push(target);
        }
    }
    Some(ToolAction::new(kind, &targets.join(", "), None))
}

fn relative(path: &str, cwd: Option<&Path>) -> String {
    match cwd.and_then(|cwd| Path::new(path).strip_prefix(cwd).ok()) {
        Some(inside) if !inside.as_os_str().is_empty() => inside.display().to_string(),
        _ => path.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn action(actions: Value) -> Option<(ToolActionKind, String)> {
        command_action(&json!({"cwd": "/work/app", "commandActions": actions}))
            .map(|a| (a.kind, a.target))
    }

    #[test]
    fn reads_name_their_files_relative_to_the_command_folder() {
        assert_eq!(
            action(json!([
                {"type":"read","command":"cat docs/a.md","name":"a.md","path":"/work/app/docs/a.md"},
                {"type":"read","command":"cat b.md","name":"b.md","path":"/work/app/b.md"}
            ])),
            Some((ToolActionKind::Read, "docs/a.md, b.md".into()))
        );
    }

    #[test]
    fn listings_and_searches_name_their_folder_and_query() {
        assert_eq!(
            action(json!([{"type":"listFiles","command":"ls"}])),
            Some((ToolActionKind::List, String::new()))
        );
        assert_eq!(
            action(
                json!([{"type":"search","command":"rg x crates","query":"ToolKind","path":"crates"}])
            ),
            Some((ToolActionKind::Search, "ToolKind in crates".into()))
        );
    }

    #[test]
    fn mixed_or_unparsed_commands_stay_commands() {
        assert_eq!(action(json!([])), None);
        assert_eq!(
            action(json!([{"type":"unknown","command":"pnpm test"}])),
            None
        );
        assert_eq!(
            action(json!([
                {"type":"listFiles","command":"ls"},
                {"type":"read","command":"cat a","name":"a","path":"/work/app/a"}
            ])),
            None
        );
    }
}
