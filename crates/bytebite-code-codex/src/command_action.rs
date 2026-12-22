use bytebite_code_provider::command_title::command_target;
pub(super) use bytebite_code_provider::command_title::relative;
// What a Codex shell command did, from the `commandActions` Codex parses out of it, so the
// timeline can say "Read docs/status.md" instead of the raw `/bin/zsh -lc '…'`. Only a command
// whose every part reads, every part lists or every part searches gets that action.
use bytebite_code_contracts::{ToolAction, ToolActionKind};
use serde_json::Value;
use std::path::Path;

pub(super) fn command_action(
    native: &Value,
    command: &str,
    prior: Option<&ToolAction>,
    workspace: &Path,
) -> Option<ToolAction> {
    let cwd = native["cwd"].as_str().map(Path::new);
    let actions = native["commandActions"].as_array().map(Vec::as_slice);
    if let Some(action) = classified_action(actions, cwd, workspace) {
        return Some(action);
    }
    if command.is_empty() || actions.is_none_or(<[_]>::is_empty) && prior.is_some() {
        return prior.cloned();
    }
    let target = command_target(command, cwd).unwrap_or_default();
    Some(ToolAction::new(ToolActionKind::Command, &target, None))
}

fn classified_action(
    actions: Option<&[Value]>,
    cwd: Option<&Path>,
    workspace: &Path,
) -> Option<ToolAction> {
    let actions = actions?;
    let action_type = &actions.first()?["type"];
    let kind = match action_type.as_str()? {
        "read" => ToolActionKind::Read,
        "listFiles" => ToolActionKind::List,
        "search" => ToolActionKind::Search,
        _ => return None,
    };
    let mut targets: Vec<String> = Vec::new();
    for action in actions {
        if &action["type"] != action_type {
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
    let mut action = ToolAction::new(kind, &targets.join(", "), None);
    if let [read] = actions
        && kind == ToolActionKind::Read
        && let Some(path) = read["path"]
            .as_str()
            .map(str::trim)
            .filter(|path| !path.is_empty())
    {
        let absolute = if Path::new(path).is_absolute() {
            Some(Path::new(path).to_path_buf())
        } else {
            cwd.filter(|cwd| cwd.is_absolute())
                .map(|cwd| cwd.join(path))
        };
        action.path = absolute
            .and_then(|path| path.into_os_string().into_string().ok())
            .map(|path| relative(&path, Some(workspace)));
    }
    Some(action)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn action(actions: Value) -> Option<(ToolActionKind, String)> {
        let native = json!({"cwd": "/work/app", "commandActions": actions});
        command_action(&native, "", None, Path::new("/work/app")).map(|a| (a.kind, a.target))
    }

    // The fixture's absolute paths are POSIX paths, which Windows does not
    // count as absolute; a Windows twin needs drive paths.
    #[cfg(unix)]
    #[test]
    fn read_links_use_the_workspace_and_require_a_path() {
        let workspace = Path::new("/work/app");
        for (path, expected) in [
            (json!("package.json"), Some("apps/desktop/package.json")),
            (
                json!("/work/app/apps/desktop/package.json"),
                Some("apps/desktop/package.json"),
            ),
            (
                json!("/elsewhere/package.json"),
                Some("/elsewhere/package.json"),
            ),
            (Value::Null, None),
        ] {
            let native = json!({
                "cwd": "/work/app/apps/desktop",
                "commandActions": [{"type":"read","name":"package.json","path":path}]
            });
            let action = command_action(&native, "cat package.json", None, workspace).unwrap();
            assert_eq!(action.kind, ToolActionKind::Read);
            assert_eq!(action.path.as_deref(), expected);
            if path.is_null() {
                assert_eq!(action.target, "package.json");
            }
        }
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
        for actions in [
            json!([]),
            json!([{"type":"unknown","command":"pnpm test"}]),
            json!([
                {"type":"listFiles","command":"ls"},
                {"type":"read","command":"cat a","name":"a","path":"/work/app/a"}
            ]),
        ] {
            let native = json!({"commandActions": actions});
            let action = command_action(
                &native,
                "pnpm test --filter engine",
                None,
                Path::new("/work/app"),
            )
            .unwrap();
            assert_eq!(
                (action.kind, action.target.as_str()),
                (ToolActionKind::Command, "pnpm test")
            );
        }
    }

    #[test]
    fn plain_commands_name_the_program_or_script() {
        let native = json!({"cwd": "/work/app"});
        for (line, expected) in [
            ("cargo test -p engine backpressure", "cargo test"),
            (
                "node /work/app/scripts/check.mjs --quick",
                "scripts/check.mjs",
            ),
            ("pnpm exec vite build --mode production", "vite build"),
            (
                "/bin/zsh -lc 'cd apps/desktop&&pnpm exec vite build'",
                "vite build",
            ),
            ("NODE_ENV=test npx vitest run src/engine", "vitest run"),
            ("npm run dev -- --port 5179", "npm run dev"),
            ("git log -3 --oneline | cat", "git log"),
            ("echo start", "echo"),
            (
                "python3 'scripts/check | notes.py' --quick",
                "scripts/check | notes.py",
            ),
            ("python3 -c 'print(1)'", "python3"),
            ("\"$PROGRAM\" test", ""),
        ] {
            assert_eq!(
                command_action(&native, line, None, Path::new("/work/app"))
                    .unwrap()
                    .target,
                expected,
                "{line}"
            );
        }
    }
}
