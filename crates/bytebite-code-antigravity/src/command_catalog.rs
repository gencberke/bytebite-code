//! Antigravity's slash menu list (GEN-75): its `available_commands_update`,
//! with the entries its Skill folders hold marked as Skills, and `plan` left
//! out (D-60). A Skill runs as `/name` text: Antigravity's model reads the
//! Skill file itself (probed with agy 1.5.24).
use bytebite_code_acp::{
    AvailableCommand, CallFailure, Connection, Incoming, SessionUpdate, session_update,
};
use bytebite_code_contracts::{
    ProviderCommand, ProviderCommandKind, ProviderCommandSource, SkillSelection,
};
use bytebite_code_provider::{
    RuntimeRegistry,
    catalog_cancel::{CATALOG_READ_STOPPED, CatalogCancel},
    catalog_reports::CatalogReports,
    protocol::ProviderEvent,
    skill_files,
};
use serde_json::Value;
use std::{
    future::Future,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::{sync::mpsc, time};

/// D-60: the composer has no Plan command, and Antigravity's own may switch
/// its permission mode behind the Session.
const HIDDEN: &[&str] = &["plan"];
/// How long a fresh conversation may take to list its commands.
const LIST_LIMIT: Duration = Duration::from_secs(8);
/// A stopped read still learns its conversation, to close it, within this.
const STOPPING_LIMIT: Duration = Duration::from_secs(1);

/// Where Antigravity reads Skills: the workspace's `.agents/skills` and its
/// two user folders (T3 Code's `AntigravitySkills.ts`). A Project Skill comes
/// first, so it wins over a User Skill of the same name.
fn skill_roots(workspace: &Path) -> Vec<(PathBuf, ProviderCommandSource)> {
    let mut roots = vec![(
        workspace.join(".agents/skills"),
        ProviderCommandSource::Project,
    )];
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let gemini = home.join(".gemini");
        roots.push((gemini.join("config/skills"), ProviderCommandSource::User));
        roots.push((
            gemini.join("antigravity-cli/skills"),
            ProviderCommandSource::User,
        ));
    }
    roots
}

/// The menu entries for one `session/update` holding the list.
fn entries_for_update(params: &Value, workspace: &Path) -> Vec<ProviderCommand> {
    match session_update(params) {
        Ok((_, SessionUpdate::AvailableCommands(commands))) => {
            entries_with_roots(&commands, &skill_roots(workspace))
        }
        _ => Vec::new(),
    }
}

/// `entries_for_update` with Skill discovery on a blocking thread.
pub(crate) async fn entries_of(params: Value, workspace: PathBuf) -> Vec<ProviderCommand> {
    tokio::task::spawn_blocking(move || entries_for_update(&params, &workspace))
        .await
        .unwrap_or_default()
}

/// Report a running Turn's list without holding up the Turn; Antigravity
/// repeats it, and only the latest waiting list is read.
pub(crate) fn report(
    params: &Value,
    workspace: &Path,
    events: &mpsc::UnboundedSender<ProviderEvent>,
    reports: &CatalogReports,
) {
    let (params, workspace) = (params.clone(), workspace.to_owned());
    reports.report(events, move || entries_for_update(&params, &workspace));
}

/// Whether the agent says it closes conversations: `true` or an object.
fn closes_sessions(capabilities: &Value) -> bool {
    matches!(
        capabilities["sessionCapabilities"]["close"],
        Value::Bool(true) | Value::Object(_)
    )
}

fn entries_with_roots(
    commands: &[AvailableCommand<'_>],
    roots: &[(PathBuf, ProviderCommandSource)],
) -> Vec<ProviderCommand> {
    let skills: Vec<_> = roots
        .iter()
        .flat_map(|(root, source)| {
            skill_files::skills_in(root)
                .into_iter()
                .map(move |skill| (skill, *source))
        })
        .collect();
    let mut seen = std::collections::HashSet::new();
    commands
        .iter()
        .filter(|command| !HIDDEN.contains(&command.name) && seen.insert(command.name))
        .filter_map(|command| {
            let skill = skills.iter().find(|(skill, _)| skill.name == command.name);
            if skill.is_some_and(|(skill, _)| skill.hidden_from_user) {
                return None;
            }
            let description = Some(command.description.trim())
                .filter(|text| !text.is_empty())
                .map(str::to_owned);
            Some(match skill {
                Some((skill, source)) => ProviderCommand {
                    kind: ProviderCommandKind::Skill,
                    name: command.name.into(),
                    description,
                    argument_hint: command.hint.map(str::to_owned),
                    source: *source,
                    plugin: None,
                    skill_path: Some(skill.path.to_string_lossy().into_owned()),
                    user_invocation_only: skill.user_invocation_only,
                },
                None => ProviderCommand {
                    kind: ProviderCommandKind::Command,
                    name: command.name.into(),
                    description,
                    argument_hint: command.hint.map(str::to_owned),
                    source: ProviderCommandSource::BuiltIn,
                    plugin: None,
                    skill_path: None,
                    user_invocation_only: false,
                },
            })
        })
        .collect()
}

/// The prompt text with each selected Skill written as `/name` before it.
pub(crate) fn prompt_text(text: &str, skills: &[SkillSelection]) -> String {
    if skills.is_empty() {
        return text.to_owned();
    }
    let names: Vec<String> = skills
        .iter()
        .map(|skill| format!("/{}", skill.name))
        .collect();
    let names = names.join(" ");
    if text.trim().is_empty() {
        names
    } else {
        format!("{names} {text}")
    }
}

/// `work`, cut off when the read is stopped and its remaining budget passes.
/// `None` once cut off.
async fn within_stop<T>(
    cancel: &mut CatalogCancel,
    stop_by: &mut Option<time::Instant>,
    work: impl Future<Output = T>,
) -> Option<T> {
    tokio::pin!(work);
    if stop_by.is_none() {
        tokio::select! {
            biased;
            output = &mut work => return Some(output),
            () = cancel.cancelled() => *stop_by = Some(time::Instant::now() + STOPPING_LIMIT),
        }
    }
    time::timeout_at(stop_by.expect("set once stopped"), work)
        .await
        .ok()
}

/// Read the list from a fresh conversation that is sent no prompt. Such a
/// conversation does not appear in Antigravity's `session/list` (probed with
/// agy 1.5.24); it is closed when the agent supports closing, also when the
/// read is stopped.
pub(crate) async fn read(
    executable: &Path,
    workspace: &Path,
    registry: Option<Arc<dyn RuntimeRegistry>>,
    mut cancel: CatalogCancel,
) -> Result<Vec<ProviderCommand>, String> {
    // Stopped before it started, the read starts nothing; stopped while the
    // agent starts, the launch is dropped and its job ended.
    let mut connection = tokio::select! {
        biased;
        () = cancel.cancelled() => return Err(CATALOG_READ_STOPPED.to_string()),
        connection = Connection::spawn(
            crate::AGENT,
            executable,
            workspace,
            &["acp"],
            registry,
            None,
        ) => connection?,
    };
    let mut stop_by: Option<time::Instant> = None;
    let result: Result<Vec<ProviderCommand>, String> = async {
        let agent = tokio::select! {
            biased;
            () = cancel.cancelled() => return Err(CATALOG_READ_STOPPED.to_string()),
            agent = connection.initialize(
                "bytebite-code",
                "ByteBite Code",
                env!("CARGO_PKG_VERSION"),
                true,
            ) => agent.map_err(CallFailure::into_message)?,
        };
        // Nothing awaits between this check and the request being queued.
        if cancel.is_cancelled() {
            return Err(CATALOG_READ_STOPPED.to_string());
        }
        // Antigravity sends the list before it answers `session/new`, so the
        // answer is awaited here, keeping the latest list of each conversation.
        let request = connection
            .request(
                "session/new",
                serde_json::json!({"cwd": workspace.to_string_lossy(), "mcpServers": []}),
            )
            .await?;
        let mut session: Option<String> = None;
        let mut latest: std::collections::HashMap<String, Value> = Default::default();
        let listed = time::timeout(LIST_LIMIT, async {
            // Stopped, the read waits only to learn its conversation, so it can close it.
            loop {
                if let Some(id) = &session
                    && let Some(params) = latest.remove(id)
                {
                    return Ok::<_, String>(params);
                }
                if stop_by.is_some() && session.is_some() {
                    return Err(CATALOG_READ_STOPPED.to_string());
                }
                let incoming = tokio::select! {
                    incoming = connection.read() => incoming?,
                    () = cancel.cancelled(), if stop_by.is_none() => {
                        stop_by = Some(time::Instant::now() + STOPPING_LIMIT);
                        continue;
                    }
                    () = time::sleep_until(stop_by.unwrap_or_else(time::Instant::now)), if stop_by.is_some() => {
                        return Err(CATALOG_READ_STOPPED.to_string());
                    }
                };
                match incoming {
                    Incoming::Response { id, result } if id == request => {
                        let reply = result.map_err(|error| {
                            format!("Antigravity refused session/new: {}", error.message)
                        })?;
                        let id = reply["sessionId"]
                            .as_str()
                            .filter(|id| !id.is_empty())
                            .ok_or("Antigravity opened a conversation without an id")?;
                        session = Some(id.to_owned());
                    }
                    Incoming::Notification { method, params } if method == "session/update" => {
                        let listing = match session_update(&params) {
                            Ok((id, SessionUpdate::AvailableCommands(_))) => Some(id.to_owned()),
                            _ => None,
                        };
                        if let Some(id) = listing {
                            latest.insert(id, params);
                        }
                    }
                    Incoming::Request { id, .. } => connection.refuse(&id).await?,
                    _ => {}
                }
            }
        })
        .await
        .map_err(|_| "Antigravity did not list its commands in time.".to_string())
        .and_then(|listed| listed);
        // Once opened, the conversation is closed whatever became of the list.
        if let Some(session) = &session
            && closes_sessions(&agent.capabilities)
        {
            let call = connection.call(
                "session/close",
                serde_json::json!({"sessionId": session}),
                Duration::from_secs(5),
            );
            let _ = within_stop(&mut cancel, &mut stop_by, call).await;
        }
        let listed = entries_of(listed?, workspace.to_owned()).await;
        Ok(listed)
    }
    .await;
    connection.close();
    // A stopped read's process is ended at once: nothing of it is kept.
    if stop_by.is_none() && !cancel.is_cancelled() {
        let _ = time::timeout(Duration::from_millis(700), connection.drain()).await;
    }
    let cleanup = connection
        .cleanup()
        .await
        .map_err(|error| format!("Antigravity cleanup failed: {error}"));
    let listed = result?;
    cleanup?;
    Ok(listed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command<'a>(name: &'a str, hint: Option<&'a str>) -> AvailableCommand<'a> {
        AvailableCommand {
            name,
            description: "does a thing",
            hint,
        }
    }

    #[test]
    fn skill_folders_mark_skills_and_plan_is_left_out() {
        let root = tempfile::tempdir().unwrap();
        let skills = root.path().join(".agents/skills/probe-echo");
        std::fs::create_dir_all(&skills).unwrap();
        std::fs::write(skills.join("SKILL.md"), "---\nname: probe-echo\n---\n").unwrap();
        let roots = [(
            root.path().join(".agents/skills"),
            ProviderCommandSource::Project,
        )];
        let listed = entries_with_roots(
            &[
                command("goal", Some("objective")),
                command("plan", None),
                command("probe-echo", None),
                command("goal", None),
            ],
            &roots,
        );
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].kind, ProviderCommandKind::Command);
        assert_eq!(listed[0].argument_hint.as_deref(), Some("objective"));
        assert_eq!(listed[1].kind, ProviderCommandKind::Skill);
        assert_eq!(listed[1].source, ProviderCommandSource::Project);
        // Compared by path components: the path is spelled with the platform's separator.
        assert!(
            std::path::Path::new(listed[1].skill_path.as_deref().unwrap())
                .ends_with("probe-echo/SKILL.md")
        );
    }

    #[test]
    fn a_project_skill_wins_over_a_user_skill_of_the_same_name() {
        let root = tempfile::tempdir().unwrap();
        let project = root.path().join("w/.agents/skills");
        let user = root.path().join("home/.gemini/config/skills");
        for folder in [&project, &user] {
            std::fs::create_dir_all(folder.join("review")).unwrap();
            std::fs::write(folder.join("review/SKILL.md"), "---\nname: review\n---\n").unwrap();
        }
        // The workspace's folder is read first, as Antigravity reads it.
        let roots = skill_roots(&root.path().join("w"));
        assert_eq!(roots[0], (project.clone(), ProviderCommandSource::Project));
        let listed = entries_with_roots(
            &[command("review", None)],
            &[roots[0].clone(), (user, ProviderCommandSource::User)],
        );
        assert_eq!(listed[0].source, ProviderCommandSource::Project);
    }

    #[test]
    fn only_a_true_or_described_close_capability_closes() {
        let closes = |close: Value| {
            closes_sessions(&serde_json::json!({"sessionCapabilities": {"close": close}}))
        };
        assert!(closes(Value::Bool(true)));
        assert!(closes(serde_json::json!({})));
        assert!(!closes(Value::Bool(false)));
        assert!(!closes(Value::Null));
    }

    #[tokio::test]
    async fn a_stopped_read_launches_nothing() {
        let (stop, cancel) = CatalogCancel::new();
        stop.stop();
        let result = read(
            Path::new("/does/not/exist"),
            Path::new("/tmp"),
            None,
            cancel,
        )
        .await;
        assert_eq!(result, Err(CATALOG_READ_STOPPED.to_string()));
    }

    #[tokio::test]
    async fn a_close_past_its_stop_deadline_gives_up() {
        let (stop, mut cancel) = CatalogCancel::new();
        stop.stop();
        // The read has already been stopped: work that never finishes is cut
        // off at the stopping limit rather than waited on forever.
        let mut stop_by = Some(time::Instant::now());
        let result = within_stop(
            &mut cancel,
            &mut stop_by,
            std::future::pending::<Result<(), String>>(),
        )
        .await;
        assert!(result.is_none());
    }

    #[test]
    fn skills_are_written_as_slash_names_before_the_text() {
        let skill = |name: &str| SkillSelection {
            provider_instance: "agy".into(),
            workspace: "/w".into(),
            name: name.into(),
            path: None,
            source: ProviderCommandSource::Project,
            user_invocation_only: false,
        };
        assert_eq!(prompt_text("hi", &[]), "hi");
        assert_eq!(prompt_text("", &[skill("a")]), "/a");
        assert_eq!(
            prompt_text("focus", &[skill("a"), skill("b")]),
            "/a /b focus"
        );
    }
}
