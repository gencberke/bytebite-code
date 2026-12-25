// What a Claude tool call did, read from its tool name and input, so the timeline can say
// "Read src/main.rs" instead of "Used Read". Unknown tools keep their name and no action.
use bytebite_code_contracts::{ToolAction, ToolActionKind, WorkStatus, path_spelling};
use serde_json::Value;
use std::path::Path;

/// The Item title and action for one tool use. Bash's title is its full command, which the
/// timeline shows when the line opens; every other title stays the tool name.
pub(crate) fn describe(
    name: &str,
    input: &Value,
    workspace: &Path,
) -> (String, Option<ToolAction>) {
    let text = |key: &str| input[key].as_str().map(str::trim).filter(|s| !s.is_empty());
    let path = |key: &str| text(key).map(|p| path_spelling::shown(p, workspace));
    let action = |kind, target: Option<String>| target.map(|t| ToolAction::new(kind, &t, None));
    let file_action = |kind, key| {
        let path = path(key)?;
        let mut action = ToolAction::new(kind, &path, None);
        if !path.contains("://") {
            action.path = Some(path);
        }
        Some(action)
    };
    match name {
        "Bash" => match input["command"].as_str().filter(|s| !s.trim().is_empty()) {
            Some(command) => {
                let intent = text("description");
                let short = if intent.is_none() {
                    bytebite_code_provider::command_title::short_label(command, Some(workspace))
                } else {
                    None
                };
                (
                    command.to_owned(),
                    Some(ToolAction::new(
                        ToolActionKind::Command,
                        short.as_deref().unwrap_or(command),
                        intent,
                    )),
                )
            }
            None => (name.to_owned(), None),
        },
        "Read" => (name.into(), file_action(ToolActionKind::Read, "file_path")),
        "WebFetch" => (
            name.into(),
            action(ToolActionKind::Read, text("url").map(Into::into)),
        ),
        "Write" | "Edit" | "MultiEdit" => {
            (name.into(), file_action(ToolActionKind::Edit, "file_path"))
        }
        "NotebookEdit" => (
            name.into(),
            file_action(ToolActionKind::Edit, "notebook_path"),
        ),
        "LS" => (name.into(), action(ToolActionKind::List, path("path"))),
        "Grep" | "Glob" => {
            let target = text("pattern").map(|pattern| match path("path") {
                Some(within) => format!("{pattern} in {within}"),
                None => pattern.to_owned(),
            });
            (name.into(), action(ToolActionKind::Search, target))
        }
        "WebSearch" => (
            name.into(),
            action(ToolActionKind::Web, text("query").map(Into::into)),
        ),
        _ => match name
            .strip_prefix("mcp__")
            .and_then(|rest| rest.split_once("__"))
        {
            Some((server, tool)) => (
                name.into(),
                Some(ToolAction::new(
                    ToolActionKind::Mcp,
                    &format!("{server}.{tool}"),
                    None,
                )),
            ),
            None => (name.into(), None),
        },
    }
}

/// Claude puts a failed command's exit code on the first line of its output.
pub(crate) fn with_exit(
    mut action: Option<ToolAction>,
    output: &str,
    status: WorkStatus,
) -> Option<ToolAction> {
    if status == WorkStatus::Failed
        && let Some(action) = &mut action
        && action.kind == ToolActionKind::Command
    {
        action.exit_code = output
            .lines()
            .next()
            .and_then(|line| line.strip_prefix("Exit code"))
            .and_then(|rest| rest.strip_prefix(':').or_else(|| rest.strip_prefix(' ')))
            .and_then(|code| code.trim().parse().ok());
    }
    action
}

/// Write can overwrite a file. Only a matching successful result can confirm creation.
pub(crate) fn completed_action(
    name: &str,
    mut action: Option<ToolAction>,
    result: Option<&Value>,
) -> Option<ToolAction> {
    if name == "Write"
        && result.is_some_and(|result| result["type"] == "create")
        && let Some(action) = &mut action
    {
        action.kind = ToolActionKind::Create;
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn run(name: &str, input: Value) -> (String, Option<(ToolActionKind, String, Option<String>)>) {
        let (title, action) = describe(name, &input, Path::new("/work/app"));
        (title, action.map(|a| (a.kind, a.target, a.intent)))
    }

    #[test]
    fn a_failed_command_carries_the_exit_code_claude_wrote_first() {
        let input = serde_json::json!({"command":"cargo test","description":"Run tests"});
        let (_, action) = describe("Bash", &input, std::path::Path::new("/work"));
        let code =
            |output: &str, status| with_exit(action.clone(), output, status).unwrap().exit_code;
        assert_eq!(code("Exit code 101\nerror", WorkStatus::Failed), Some(101));
        assert_eq!(code("Exit code 101\nerror", WorkStatus::Succeeded), None);
        assert_eq!(code("Command timed out", WorkStatus::Failed), None);
    }

    #[test]
    fn file_actions_keep_a_path_through_completion_but_web_fetch_has_none() {
        let workspace = Path::new("/work/app");
        for (name, input, expected) in [
            (
                "Read",
                json!({"file_path": "/work/app/docs/a.md"}),
                Some("docs/a.md"),
            ),
            (
                "Edit",
                json!({"file_path": "/elsewhere/a.rs"}),
                Some("/elsewhere/a.rs"),
            ),
            (
                "Write",
                json!({"file_path": "/work/app/docs/a.md"}),
                Some("docs/a.md"),
            ),
            (
                "WebFetch",
                json!({"url": "https://example.test/a.md"}),
                None,
            ),
        ] {
            let (_, action) = describe(name, &input, workspace);
            let action = completed_action(name, action, Some(&json!({"type": "create"}))).unwrap();
            assert_eq!(action.path.as_deref(), expected);
            if name == "Write" {
                assert_eq!(action.kind, ToolActionKind::Create);
            }
        }
    }

    /// Claude names an edited file by its absolute path, spelled with the
    /// platform's own separators; inside the workspace it reads relative and
    /// `/`-separated, as on macOS.
    #[test]
    fn an_edit_named_with_the_platforms_separators_reads_relative_with_slashes() {
        let workspace = std::env::temp_dir().join("workspace");
        let edited = workspace.join("src").join("updated.txt");
        let (_, action) = describe(
            "Edit",
            &json!({"file_path": edited.to_str().unwrap()}),
            &workspace,
        );
        assert_eq!(action.unwrap().path.as_deref(), Some("src/updated.txt"));
    }

    #[test]
    fn bash_keeps_its_command_as_title_and_its_description_as_intent() {
        let (title, action) = run(
            "Bash",
            json!({"command": "  cat docs/status.md\nls\n", "description": "Read project status"}),
        );
        assert_eq!(title, "  cat docs/status.md\nls\n");
        assert_eq!(
            action,
            Some((
                ToolActionKind::Command,
                "cat docs/status.md".into(),
                Some("Read project status".into())
            ))
        );
    }

    #[test]
    fn file_tools_name_the_file_relative_to_the_workspace() {
        assert_eq!(
            run("Read", json!({"file_path": "/work/app/docs/decisions.md"})).1,
            Some((ToolActionKind::Read, "docs/decisions.md".into(), None))
        );
        assert_eq!(
            run("Edit", json!({"file_path": "/elsewhere/a.rs"})).1,
            Some((ToolActionKind::Edit, "/elsewhere/a.rs".into(), None))
        );
    }

    #[test]
    fn searches_name_their_pattern_and_folder() {
        assert_eq!(
            run(
                "Grep",
                json!({"pattern": "ToolKind", "path": "/work/app/crates"})
            )
            .1,
            Some((ToolActionKind::Search, "ToolKind in crates".into(), None))
        );
        assert_eq!(
            run("mcp__docs__lookup", json!({})).1,
            Some((ToolActionKind::Mcp, "docs.lookup".into(), None))
        );
    }

    #[test]
    fn unknown_tools_and_missing_inputs_keep_the_tool_name_alone() {
        assert_eq!(
            run("TodoWrite", json!({"todos": []})),
            ("TodoWrite".into(), None)
        );
        assert_eq!(run("Read", json!({})), ("Read".into(), None));
    }
}
