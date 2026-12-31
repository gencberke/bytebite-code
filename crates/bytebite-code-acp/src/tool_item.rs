//! An ACP tool call as a transcript item, shared by the ACP adapters.
use crate::Patches;
use bytebite_code_contracts::{
    FileChange, ItemKind, ToolAction, ToolActionKind, WorkItem, WorkStatus,
};
use bytebite_code_provider::tool_output::{is_mcp_result, mcp_result, readable};
use bytebite_code_runtime::FRAME_LIMIT;
use serde_json::Value;
use std::path::Path;

/// Longest tool title or input kept, in bytes.
const TEXT_LIMIT: usize = 8_000;

/// The shell command of a tool call, from the fields Antigravity has used for
/// it; OpenCode's `rawInput.command` is among them.
pub fn command(tool: &Value) -> Option<String> {
    [&tool["rawInput"], &tool["args"], &tool["rawOutput"]]
        .into_iter()
        .flat_map(|fields| {
            ["CommandLine", "command_line", "commandLine", "command"]
                .into_iter()
                .filter_map(|name| fields[name].as_str())
        })
        .map(str::trim)
        .find(|command| !command.is_empty())
        .map(|command| head(command).to_owned())
}

/// The file a tool call names first.
pub fn path(tool: &Value) -> Option<String> {
    let listed = |name: &str| {
        tool[name]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|entry| entry["path"].as_str())
            .map(str::trim)
            .find(|path| !path.is_empty())
    };
    listed("locations")
        .or_else(|| listed("content"))
        .map(str::to_owned)
}

/// One tool call as a transcript item: its kind, its text and its work.
/// `patches` are the call's own, kept with it.
pub fn item(
    tool: &Value,
    patches: &Patches,
    workspace: &Path,
    denied: bool,
) -> (ItemKind, String, WorkItem) {
    item_titled(
        tool,
        patches,
        tool["title"].as_str().unwrap_or(""),
        workspace,
        denied,
    )
}

/// [`item`] shown under `title` instead of the call's own, such as a
/// subagent's call without the prefix its agent adds, so the call is not
/// copied to change it.
pub fn item_titled(
    tool: &Value,
    patches: &Patches,
    title: &str,
    workspace: &Path,
    denied: bool,
) -> (ItemKind, String, WorkItem) {
    project(tool, patches, title, workspace, denied, None)
}

/// An identified MCP call can arrive as ACP `execute`. Keep its actual
/// arguments and output without inferring a shell command from the title.
pub fn mcp_item(
    tool: &Value,
    title: &str,
    arguments: &Value,
    workspace: &Path,
    denied: bool,
) -> (ItemKind, String, WorkItem) {
    // Shown as an MCP call whatever its kind, so it has no edits to patch.
    let patches = Patches::default();
    project(tool, &patches, title, workspace, denied, Some(arguments))
}

fn project(
    tool: &Value,
    patches: &Patches,
    title: &str,
    workspace: &Path,
    denied: bool,
    mcp_input: Option<&Value>,
) -> (ItemKind, String, WorkItem) {
    let command = command(tool);
    let kind = match tool["kind"].as_str() {
        _ if mcp_input.is_some() => "other",
        Some(kind) if !kind.is_empty() => kind,
        _ if command.is_some() => "execute",
        _ => "other",
    };
    let raw_output = &tool["rawOutput"];
    let exit_code = ["exitCode", "exit_code"]
        .into_iter()
        .find_map(|name| raw_output[name].as_i64());
    let status = match tool["status"].as_str().unwrap_or("pending") {
        "completed" if exit_code.is_some_and(|code| code != 0) => WorkStatus::Failed,
        "completed" => WorkStatus::Succeeded,
        "failed" if denied => WorkStatus::Declined,
        "failed" => WorkStatus::Failed,
        _ => WorkStatus::Running,
    };
    let title = title.trim();
    let work = |title: String, output: &str, action, changes| {
        let cut = output.ceil_char_boundary(output.len().saturating_sub(FRAME_LIMIT));
        WorkItem {
            title,
            status,
            output: output[cut..].to_owned(),
            output_dropped_bytes: cut.min(u32::MAX as usize) as u32,
            changes,
            action,
        }
    };
    let content_text = || {
        tool["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|entry| entry["type"] == "content")
            .filter_map(|entry| entry["content"]["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n")
    };
    match kind {
        "execute" => {
            let command = command.unwrap_or_else(|| head(title).to_owned());
            let output = ["combinedOutput", "combined_output"]
                .into_iter()
                .find_map(|name| raw_output[name].as_str())
                .or(raw_output.as_str())
                .map(str::to_owned)
                .unwrap_or_else(content_text);
            let action = (!command.is_empty()).then(|| {
                let target =
                    bytebite_code_provider::command_title::short_label(&command, Some(workspace));
                let mut action = ToolAction::new(
                    ToolActionKind::Command,
                    target.as_deref().unwrap_or(&command),
                    None,
                );
                action.exit_code = exit_code.and_then(|code| i32::try_from(code).ok());
                action
            });
            (
                ItemKind::CommandExecution,
                String::new(),
                work(command, &output, action, vec![]),
            )
        }
        "edit" if path(tool).is_some() => {
            let changes = changes(tool, patches);
            let action_kind = if changes.iter().all(|change| change.change == "add") {
                ToolActionKind::Create
            } else {
                ToolActionKind::Edit
            };
            let target = match changes.as_slice() {
                [one] => file_name(&one.path),
                _ => "",
            };
            let mut action = ToolAction::new(action_kind, target, None);
            if let [one] = changes.as_slice() {
                action.path = Some(relative(&one.path, workspace));
            }
            (
                ItemKind::FileChange,
                String::new(),
                work(target.to_owned(), "", Some(action), changes),
            )
        }
        _ => {
            let file = path(tool);
            let action = match (kind, file) {
                ("read", Some(file)) => {
                    let mut action = ToolAction::new(ToolActionKind::Read, file_name(&file), None);
                    action.path = Some(relative(&file, workspace));
                    Some(action)
                }
                ("search", _) => ["query", "pattern", "Query", "Pattern"]
                    .into_iter()
                    .find_map(|name| tool["rawInput"][name].as_str())
                    .map(|query| ToolAction::new(ToolActionKind::Search, query, None)),
                ("fetch", _) => ["url", "Url", "URL"]
                    .into_iter()
                    .find_map(|name| tool["rawInput"][name].as_str())
                    .map(|url| ToolAction::new(ToolActionKind::Web, url, None)),
                _ => None,
            };
            let output = if mcp_input.is_some() && is_mcp_result(raw_output) {
                // Keep structuredContent when ACP display content omits or only summarizes it.
                mcp_result(raw_output)
                    .filter(|text| !text.is_empty())
                    .unwrap_or_else(content_text)
            } else {
                match content_text() {
                    text if !text.is_empty() => text,
                    // An MCP result keeps its content blocks inside the raw output.
                    _ if is_mcp_result(raw_output) => mcp_result(raw_output).unwrap_or_default(),
                    _ => readable(raw_output),
                }
            };
            let input = match mcp_input.unwrap_or(&tool["rawInput"]) {
                Value::Null => String::new(),
                input => tool_input(input),
            };
            let title = if title.is_empty() {
                "Tool"
            } else {
                head(title)
            };
            (
                if mcp_input.is_some() {
                    ItemKind::McpToolCall
                } else {
                    ItemKind::Tool
                },
                input,
                work(title.to_owned(), &output, action, vec![]),
            )
        }
    }
}

/// The edit's `diff` blocks as file changes. A block without old text is a new
/// file and carries its body; any other carries a patch between the two texts.
/// An edit that names only a path is listed without a diff.
fn changes(tool: &Value, patches: &Patches) -> Vec<FileChange> {
    let mut changes: Vec<FileChange> = tool["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|entry| entry["type"] == "diff")
        .enumerate()
        .filter_map(|(place, entry)| {
            let path = entry["path"].as_str().filter(|path| !path.is_empty())?;
            let new = entry["newText"].as_str().unwrap_or("");
            Some(match entry["oldText"].as_str() {
                Some(old) => FileChange {
                    path: path.into(),
                    change: "update".into(),
                    diff: patches.patch(place, old, new),
                },
                None => FileChange {
                    path: path.into(),
                    change: "add".into(),
                    diff: new.into(),
                },
            })
        })
        .collect();
    if changes.is_empty()
        && let Some(path) = path(tool)
    {
        changes.push(FileChange {
            path,
            change: "update".into(),
            diff: String::new(),
        });
    }
    changes
}

fn file_name(path: &str) -> &str {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
}

fn relative(path: &str, workspace: &Path) -> String {
    bytebite_code_contracts::path_spelling::shown(path, workspace)
}

/// The retained prefix is shown in the transcript. Include the notice within
/// the same budget and count omitted bytes from the actual UTF-8 boundary.
fn tool_input(input: &Value) -> String {
    let text = input.to_string();
    if text.len() <= TEXT_LIMIT {
        return text;
    }
    let notice = |bytes| format!("\n[Input truncated: {bytes} bytes omitted]");
    let end = text.floor_char_boundary(TEXT_LIMIT - notice(text.len()).len());
    format!("{}{}", &text[..end], notice(text.len() - end))
}

/// The start of a long text, cut at a character.
fn head(text: &str) -> &str {
    &text[..text.floor_char_boundary(TEXT_LIMIT.min(text.len()))]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(tool: Value, denied: bool) -> (ItemKind, String, WorkItem) {
        item(&tool, &Patches::default(), Path::new("/work/app"), denied)
    }

    #[test]
    fn a_command_shows_its_line_its_output_and_its_exit() {
        let (kind, _, work) = read(
            json!({"toolCallId":"t1","title":"Running run_command","kind":"execute",
                   "status":"completed","name":"run_command",
                   "rawInput":{"CommandLine":"echo hi","Cwd":"/work/app"},
                   "rawOutput":{"combinedOutput":"hi\n","exitCode":0}}),
            false,
        );
        assert_eq!(kind, ItemKind::CommandExecution);
        assert_eq!(work.title, "echo hi");
        assert_eq!(work.output, "hi\n");
        assert_eq!(work.status, WorkStatus::Succeeded);
        let action = work.action.unwrap();
        assert_eq!(
            (action.kind, action.target.as_str()),
            (ToolActionKind::Command, "echo hi")
        );

        let (_, _, failed) = read(
            json!({"kind":"execute","status":"completed","rawInput":{"command":"false"},
                   "rawOutput":{"exit_code":1}}),
            false,
        );
        assert_eq!(failed.status, WorkStatus::Failed);
        // A command with no kind yet is still a command.
        let (kind, _, running) = read(json!({"rawInput":{"command":"sleep 5"}}), false);
        assert_eq!(kind, ItemKind::CommandExecution);
        assert_eq!(running.status, WorkStatus::Running);
    }

    #[test]
    fn an_edit_lists_its_file_with_a_body_or_a_patch() {
        let (kind, _, created) = read(
            json!({"kind":"edit","status":"completed","title":"Write hello.txt",
                   "content":[{"type":"diff","path":"/work/app/src/hello.txt","newText":"hi\n"}]}),
            false,
        );
        assert_eq!(kind, ItemKind::FileChange);
        assert_eq!(created.title, "hello.txt");
        assert_eq!(
            created.changes,
            [FileChange {
                path: "/work/app/src/hello.txt".into(),
                change: "add".into(),
                diff: "hi\n".into()
            }]
        );
        let action = created.action.unwrap();
        assert_eq!(action.kind, ToolActionKind::Create);
        assert_eq!(action.path.as_deref(), Some("src/hello.txt"));

        let (_, _, edited) = read(
            json!({"kind":"edit","status":"failed",
                   "content":[{"type":"diff","path":"/work/app/a.txt","oldText":"a\n","newText":"b\n"}]}),
            true,
        );
        assert_eq!(edited.status, WorkStatus::Declined);
        assert_eq!(edited.changes[0].change, "update");
        assert_eq!(edited.changes[0].diff, "@@ -1,1 +1,1 @@\n-a\n+b\n");
        assert_eq!(edited.action.unwrap().kind, ToolActionKind::Edit);

        // Full access reports only where the edit lands.
        let (kind, _, located) = read(
            json!({"kind":"edit","status":"in_progress","locations":[{"path":"/work/app/a.txt"}]}),
            false,
        );
        assert_eq!(kind, ItemKind::FileChange);
        assert_eq!(located.changes[0].diff, "");
    }

    #[test]
    fn a_clipped_input_discloses_the_omission_without_splitting_a_character() {
        let input = json!({"query": "🦈".repeat(2_100)});
        let (_, shown, _) = read(json!({"kind":"search","rawInput":input}), false);
        let full = input.to_string();
        let (kept, notice) = shown.split_once('\n').expect("a visible truncation notice");
        assert!(full.starts_with(kept));
        assert!(shown.len() <= TEXT_LIMIT);
        assert_eq!(
            notice,
            format!(
                "[Input truncated: {} bytes omitted]",
                full.len() - kept.len()
            )
        );
    }

    #[test]
    fn other_tools_keep_their_title_input_and_text() {
        let (kind, input, work) = read(
            json!({"kind":"read","status":"completed","title":"Read notes.md",
                   "locations":[{"path":"/work/app/notes.md"}],"rawInput":{"path":"notes.md"},
                   "content":[{"type":"content","content":{"type":"text","text":"# Notes"}}]}),
            false,
        );
        assert_eq!(kind, ItemKind::Tool);
        assert_eq!(input, r#"{"path":"notes.md"}"#);
        assert_eq!(work.title, "Read notes.md");
        assert_eq!(work.output, "# Notes");
        let action = work.action.unwrap();
        assert_eq!(action.kind, ToolActionKind::Read);
        assert_eq!(action.path.as_deref(), Some("notes.md"));

        let (kind, _, plain) = read(json!({"status":"failed","rawOutput":"boom"}), false);
        assert_eq!(kind, ItemKind::Tool);
        assert_eq!(plain.title, "Tool");
        assert_eq!(plain.output, "boom");
        assert_eq!(plain.status, WorkStatus::Failed);
        assert_eq!(plain.action, None);
    }
}
