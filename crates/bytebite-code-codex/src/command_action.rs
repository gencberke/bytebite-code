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

// Shell syntax is only read for display. When the executable is computed or missing,
// the timeline falls back to "command".
fn command_target(command: &str, cwd: Option<&Path>) -> Option<String> {
    let mut line = command.trim();
    let mut unwrapped;
    loop {
        let (step, rest) = first_step(line);
        let words = shlex::split(step)?;
        if words.is_empty() && !rest.is_empty() {
            line = rest;
            continue;
        }
        let mut args = words.iter().map(String::as_str).peekable();
        let program = loop {
            let word = args.next()?;
            if is_assignment(word) {
                continue;
            }
            if !literal_program(word) {
                return None;
            }
            let name = Path::new(word).file_name()?.to_str()?;
            let next = args.peek().copied();
            if matches!(name, "env" | "time" | "sudo" | "npx" | "bunx")
                && next.is_some_and(|arg| !arg.starts_with('-'))
            {
                continue;
            }
            if matches!(
                (name, next),
                ("pnpm" | "npm" | "yarn" | "bun", Some("exec" | "dlx" | "x"))
                    | ("uv" | "poetry", Some("run"))
            ) {
                args.next();
                continue;
            }
            break word;
        };
        let name = Path::new(program).file_name()?.to_str()?;
        if name == "cd" && !rest.trim().is_empty() {
            line = rest;
            continue;
        }
        let subcommand = args.next();
        let shell = matches!(name, "sh" | "bash" | "zsh");
        if shell && matches!(subcommand, Some("-c" | "-lc" | "-cl")) {
            unwrapped = args.next()?.to_owned();
            line = &unwrapped;
            continue;
        }
        if name == "deno" && subcommand == Some("run") {
            return args.next().and_then(|script| script_target(script, cwd));
        }
        if shell || matches!(name, "node" | "python" | "python3" | "ruby" | "tsx") {
            let script = if subcommand == Some("--") {
                args.next()
            } else {
                subcommand
            };
            return Some(
                script
                    .and_then(|script| script_target(script, cwd))
                    .unwrap_or_else(|| name.to_owned()),
            );
        }
        let path = program.strip_prefix("./").unwrap_or(program);
        let relative_path = relative(path, cwd);
        let mut target = if Path::new(&relative_path).is_relative() {
            relative_path
        } else {
            name.to_owned()
        };
        if takes_subcommand(name)
            && let Some(word) = subcommand.filter(|word| subcommand_name(word))
        {
            target.push(' ');
            target.push_str(word);
            if word == "run"
                && matches!(name, "npm" | "pnpm" | "yarn" | "bun")
                && let Some(script) = args.next().filter(|arg| subcommand_name(arg))
            {
                target.push(' ');
                target.push_str(script);
            }
        }
        return Some(target);
    }
}

// Positional words for other programs are arguments, such as the text passed to echo.
fn takes_subcommand(name: &str) -> bool {
    matches!(
        name,
        "cargo"
            | "git"
            | "pnpm"
            | "npm"
            | "yarn"
            | "bun"
            | "vite"
            | "vitest"
            | "go"
            | "gh"
            | "docker"
            | "kubectl"
            | "uv"
    )
}

fn subcommand_name(word: &str) -> bool {
    word.starts_with(|ch: char| ch.is_ascii_alphabetic())
        && word
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || "-_:".contains(ch))
}

fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(key, _)| {
        key.starts_with(|ch: char| ch.is_ascii_alphabetic() || ch == '_')
            && key
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    })
}

fn literal_program(word: &str) -> bool {
    !word.is_empty()
        && !word.starts_with('-')
        && !word.contains(['$', '`', '*', '?', '(', ')', '<', '>', '\n'])
}

fn script_target(script: &str, cwd: Option<&Path>) -> Option<String> {
    literal_program(script).then(|| relative(script.strip_prefix("./").unwrap_or(script), cwd))
}

// Shlex handles the words; shell operators also delimit steps when no spaces surround them.
fn first_step(line: &str) -> (&str, &str) {
    let mut quote = None;
    let mut escaped = false;
    for (index, ch) in line.char_indices() {
        if escaped {
            escaped = false;
        } else if ch == '\\' && quote != Some('\'') {
            escaped = true;
        } else if let Some(end) = quote {
            if ch == end {
                quote = None;
            }
        } else if matches!(ch, '\'' | '"') {
            quote = Some(ch);
        } else if matches!(ch, '&' | '|' | ';' | '\n') {
            return (
                &line[..index],
                line[index..].trim_start_matches(['&', '|', ';', '\n', ' ', '\t']),
            );
        }
    }
    (line, "")
}

/// `path` as shown beside the command's folder (`path_spelling::shown`), or
/// whole when the folder is unknown.
pub(super) fn relative(path: &str, cwd: Option<&Path>) -> String {
    match cwd {
        Some(cwd) => bytebite_code_contracts::path_spelling::shown(path, cwd),
        None => path.to_owned(),
    }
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
