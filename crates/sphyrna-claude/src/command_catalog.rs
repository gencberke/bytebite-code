//! Claude Code's slash menu list (GEN-75): the `commands` of its `initialize`
//! reply, with Skill folders marking which are Skills, and the names that would
//! change the Session behind the app hidden. A Skill expands only when `/name`
//! starts the message's last text block (probed with Claude Code 2.1.330, as
//! T3 Code's `ClaudeSkillDispatch.ts` does it).
use super::*;
use sphyrna_contracts::{
    ProviderCommand, ProviderCommandKind, ProviderCommandSource, SkillSelection,
};
use sphyrna_provider::skill_files;

/// Names that duplicate a composer control or change the conversation behind
/// the Session, with the sentence that refuses them when typed by hand.
const DENIED: &[(&str, &str)] = &[
    ("model", "Choose the model in the composer's model picker."),
    (
        "effort",
        "Choose the effort in the composer's model picker.",
    ),
    ("fast", "Choose the model in the composer's model picker."),
    (
        "config",
        "Claude Code settings are not changed from a ByteBite Code Session.",
    ),
    (
        "output-style",
        "Claude Code settings are not changed from a ByteBite Code Session.",
    ),
    (
        "clear",
        "To start over, start a new Session from the sidebar.",
    ),
    ("rename", "Rename the Session from the sidebar."),
];
/// Terminal screens and the names `system/init` reports in
/// `terminal_slash_commands`; hidden, but harmless when typed.
const TERMINAL: &[&str] = &["color", "focus", "reload-plugins", "doctor"];
/// Entries kept from one list; Claude listed about a hundred.
const MAX_ENTRIES: usize = 500;
const MAX_PLUGINS: usize = 200;

struct Discovered {
    path: PathBuf,
    source: ProviderCommandSource,
    plugin: Option<String>,
    user_invocation_only: bool,
}

/// Where Claude reads Skills: the configuration directory, the workspace's
/// `.claude/skills` and installed plugins (as `plugin:name`).
fn discover(workspace: &Path, config: &Path) -> HashMap<String, Discovered> {
    let mut found = HashMap::new();
    let mut add = |name: String, skill: skill_files::SkillFile, source, plugin: Option<String>| {
        if skill.hidden_from_user {
            return;
        }
        found.entry(name).or_insert(Discovered {
            path: skill.path,
            source,
            plugin,
            user_invocation_only: skill.user_invocation_only,
        });
    };
    for skill in skill_files::skills_in(&workspace.join(".claude/skills")) {
        add(
            skill.name.clone(),
            skill,
            ProviderCommandSource::Project,
            None,
        );
    }
    for skill in skill_files::skills_in(&config.join("skills")) {
        add(skill.name.clone(), skill, ProviderCommandSource::User, None);
    }
    let installed = std::fs::read(config.join("plugins/installed_plugins.json"))
        .ok()
        .filter(|bytes| bytes.len() <= 1024 * 1024)
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    if let Some(plugins) = installed
        .as_ref()
        .and_then(|value| value["plugins"].as_object())
    {
        for (key, installs) in plugins.iter().take(MAX_PLUGINS) {
            let plugin = key.split('@').next().unwrap_or(key).to_owned();
            let Some(path) = installs
                .as_array()
                .and_then(|installs| installs.first())
                .and_then(|install| install["installPath"].as_str())
            else {
                continue;
            };
            for skill in skill_files::skills_in(&Path::new(path).join("skills")) {
                let name = if skill.name.contains(':') {
                    skill.name.clone()
                } else {
                    format!("{plugin}:{}", skill.name)
                };
                add(
                    name,
                    skill,
                    ProviderCommandSource::Plugin,
                    Some(plugin.clone()),
                );
            }
        }
    }
    found
}

fn hidden(command: &Value) -> bool {
    let names = std::iter::once(&command["name"])
        .chain(command["aliases"].as_array().into_iter().flatten())
        .filter_map(Value::as_str);
    names
        .into_iter()
        .any(|name| TERMINAL.contains(&name) || DENIED.iter().any(|(denied, _)| *denied == name))
}

/// The menu entries for a list of Claude command objects in this workspace.
pub(crate) fn entries(
    commands: &Value,
    workspace: &Path,
    config: Option<&Path>,
) -> Vec<ProviderCommand> {
    let skills = config
        .map(|config| discover(workspace, config))
        .unwrap_or_default();
    let mut seen = HashSet::new();
    commands
        .as_array()
        .into_iter()
        .flatten()
        .take(MAX_ENTRIES)
        .filter(|command| !hidden(command))
        .filter_map(|command| {
            let name = command["name"].as_str()?.trim();
            let description = command["description"]
                .as_str()
                .map(str::trim)
                .filter(|text| !text.is_empty());
            if name.is_empty()
                || !seen.insert(name.to_owned())
                || description.is_some_and(|text| text.starts_with("(removed)"))
            {
                return None;
            }
            let argument_hint = command["argumentHint"]
                .as_str()
                .map(str::trim)
                .filter(|hint| !hint.is_empty())
                .map(str::to_owned);
            let description = description.map(str::to_owned);
            Some(match skills.get(name) {
                Some(skill) => ProviderCommand {
                    kind: ProviderCommandKind::Skill,
                    name: name.into(),
                    description,
                    argument_hint,
                    source: skill.source,
                    plugin: skill.plugin.clone(),
                    skill_path: Some(skill.path.to_string_lossy().into_owned()),
                    user_invocation_only: skill.user_invocation_only,
                },
                None => ProviderCommand {
                    kind: ProviderCommandKind::Command,
                    name: name.into(),
                    description,
                    argument_hint,
                    source: if command["builtin"] == true {
                        ProviderCommandSource::BuiltIn
                    } else {
                        ProviderCommandSource::Provider
                    },
                    plugin: None,
                    skill_path: None,
                    user_invocation_only: false,
                },
            })
        })
        .collect()
}

/// The refusal for a hidden name typed at the start of a message. Terminal
/// screens pass: Claude answers them itself without a model turn.
pub(crate) fn refusal(text: &str) -> Option<String> {
    let name = text
        .trim_start()
        .strip_prefix('/')?
        .split_whitespace()
        .next()?;
    let alias = match name {
        "reset" | "new" => "clear",
        "name" => "rename",
        "settings" => "config",
        name => name,
    };
    DENIED
        .iter()
        .find(|(denied, _)| *denied == alias)
        .map(|(_, sentence)| (*sentence).to_owned())
}

/// The message content: without Skills, as before; with them, the last Skill
/// and the text form the last text block, after any attachments, and with more
/// than one Skill a leading block holds the whole message with each Skill as
/// `/name`.
pub(crate) fn message_content(
    text: &str,
    attachments: &[sphyrna_provider::attached_input::PreparedAttachment],
    skills: &[SkillSelection],
) -> Value {
    let Some(last) = skills.last() else {
        return attached_input::claude_content(text, attachments);
    };
    let with_text = |head: String| {
        if text.trim().is_empty() {
            head
        } else {
            format!("{head} {text}")
        }
    };
    let mut blocks = vec![];
    if skills.len() > 1 {
        let names: Vec<String> = skills
            .iter()
            .enumerate()
            .map(|(index, skill)| match &skill.path {
                Some(path) if skill.user_invocation_only && index + 1 < skills.len() => format!(
                    "/{} [The user invoked this skill. Follow the instructions at: {path}]",
                    skill.name
                ),
                _ => format!("/{}", skill.name),
            })
            .collect();
        blocks.push(json!({"type": "text", "text": with_text(names.join(" "))}));
    }
    if let Value::Array(attached) = attached_input::claude_content("", attachments) {
        blocks.extend(attached);
    }
    blocks.push(json!({"type": "text", "text": with_text(format!("/{}", last.name))}));
    Value::Array(blocks)
}

impl ClaudeProvider {
    pub(crate) async fn command_catalog(
        &self,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<Vec<ProviderCommand>, String> {
        let path = self.resolve_executable().await?;
        // No prompt is ever written, so no model runs. Unlike setup it keeps the
        // user's plugins and Skills, which the list is about.
        let mut rt = Runtime::spawn(
            &path,
            &workspace,
            &[
                "-p",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--verbose",
                "--tools",
                "",
                "--no-session-persistence",
                "--permission-mode",
                "manual",
            ],
            registry,
            self.home_environment(),
        )
        .await?;
        let result = rt.initialize().await;
        let cleanup = rt.cleanup().await;
        let init = result.map_err(|error| with_cleanup_error(error, &cleanup))?;
        cleanup?;
        let config = self.configuration_directory(&workspace);
        Ok(entries(&init["commands"], &workspace, config.as_deref()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill(name: &str, user_invocation_only: bool, path: Option<&str>) -> SkillSelection {
        SkillSelection {
            provider_instance: "claude".into(),
            workspace: "/w".into(),
            name: name.into(),
            path: path.map(Into::into),
            source: ProviderCommandSource::Project,
            user_invocation_only,
        }
    }

    #[test]
    fn hidden_names_and_aliases_are_left_out_and_skill_folders_mark_skills() {
        let root = tempfile::tempdir().unwrap();
        let workspace = root.path().join("w");
        let config = root.path().join("config");
        std::fs::create_dir_all(workspace.join(".claude/skills/probe-echo")).unwrap();
        std::fs::write(
            workspace.join(".claude/skills/probe-echo/SKILL.md"),
            "---\nname: probe-echo\ndisable-model-invocation: true\n---\n",
        )
        .unwrap();
        let commands = json!([
            {"name": "probe-echo", "description": "Internal probe skill. (project)", "argumentHint": ""},
            {"name": "context", "description": "Show current context usage", "builtin": true},
            {"name": "model", "description": "Set the AI model", "builtin": true},
            {"name": "clear", "aliases": ["reset", "new"], "builtin": true},
            {"name": "rename", "aliases": ["name"], "builtin": true},
            {"name": "color", "builtin": true},
            {"name": "agents", "description": "(removed) Ask Claude", "builtin": true},
            {"name": "compact", "argumentHint": "<instructions>", "builtin": true}
        ]);
        let listed = entries(&commands, &workspace, Some(&config));
        let names: Vec<_> = listed.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["probe-echo", "context", "compact"]);
        assert_eq!(listed[0].kind, ProviderCommandKind::Skill);
        assert!(listed[0].user_invocation_only);
        assert_eq!(listed[0].argument_hint, None);
        assert_eq!(listed[1].kind, ProviderCommandKind::Command);
        assert_eq!(listed[2].argument_hint.as_deref(), Some("<instructions>"));
    }

    #[test]
    fn a_hidden_name_typed_by_hand_is_refused_and_a_terminal_one_passes() {
        assert!(refusal("/model opus").unwrap().contains("model picker"));
        assert!(refusal("  /reset").unwrap().contains("new Session"));
        assert_eq!(refusal("/color red"), None);
        assert_eq!(refusal("/context"), None);
        assert_eq!(refusal("please /model"), None);
    }

    /// Regression for the last-block rule: Claude expands a Skill only when
    /// `/name` starts the last text block, so the Skill and the text go last.
    #[test]
    fn the_last_skill_starts_the_last_text_block() {
        assert_eq!(
            message_content("focus on errors", &[], &[skill("review", false, None)]),
            json!([{"type": "text", "text": "/review focus on errors"}])
        );
        assert_eq!(
            message_content(
                "go",
                &[],
                &[
                    skill("setup", true, Some("/s/SKILL.md")),
                    skill("review", false, None)
                ]
            ),
            json!([
                {"type": "text", "text": "/setup [The user invoked this skill. Follow the instructions at: /s/SKILL.md] /review go"},
                {"type": "text", "text": "/review go"}
            ])
        );
        assert_eq!(message_content("plain", &[], &[]), json!("plain"));
    }
}
