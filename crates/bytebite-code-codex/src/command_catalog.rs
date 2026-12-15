//! Codex's slash menu list (GEN-75): `compact` from the app's operation table
//! (GEN-73), then its Skills from `skills/list` for the workspace, each sent as
//! a native `skill` input item with its path (probed with codex-cli 0.172.0).
//! Codex reports no commands of its own.
use super::*;
use bytebite_code_contracts::{
    ProviderCommand, ProviderCommandKind, ProviderCommandSource, SkillSelection,
};
use bytebite_code_provider::catalog_cancel::{CATALOG_READ_STOPPED, CatalogCancel};

/// `skills/changed`: the listed Skills are stale and should be read again.
pub(crate) const CHANGED_METHOD: &str = "skills/changed";
/// Entries kept from one listing; a larger answer is cut, not refused.
const MAX_SKILLS: usize = 1_000;
const LIST_TIMEOUT: Duration = Duration::from_secs(10);

impl CodexProvider {
    pub(crate) async fn command_catalog(
        &self,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
        mut cancel: CatalogCancel,
    ) -> Result<Vec<ProviderCommand>, String> {
        let executable = self.resolve_executable().await?;
        let mut runtime = Runtime::spawn(
            &executable,
            &workspace,
            self.trace_output(),
            registry,
            "workspace-write",
            "on-request",
            self.home_environment(),
        )
        .await?;
        let listing = async {
            runtime.initialize(false).await?;
            let listed = tokio::time::timeout(
                LIST_TIMEOUT,
                runtime.rpc(
                    "bytebite-code:skills",
                    "skills/list",
                    json!({"cwds": [workspace], "forceReload": true}),
                ),
            )
            .await
            .map_err(|_| "Codex did not list its Skills in time.".to_string())??;
            Ok(std::iter::once(compact_entry())
                .chain(entries(&listed))
                .collect())
        };
        // Stopped, the runtime still shuts down below.
        let result = tokio::select! {
            result = listing => result,
            () = cancel.cancelled() => Err(CATALOG_READ_STOPPED.to_string()),
        };
        let cleanup = runtime.shutdown().await;
        let entries = result.map_err(|error| runtime_job::with_cleanup_error(error, &cleanup))?;
        cleanup?;
        Ok(entries)
    }
}

/// The enabled Skills of a `skills/list` answer, first of a name winning.
pub(crate) fn entries(listed: &Value) -> Vec<ProviderCommand> {
    let mut seen = std::collections::HashSet::new();
    listed["data"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|entry| entry["skills"].as_array().into_iter().flatten())
        .filter(|skill| skill["enabled"] != false)
        .filter_map(|skill| {
            let name = skill["name"].as_str()?.trim();
            // A Skill is sent by its path, so one without a path is not offered.
            let path = skill["path"]
                .as_str()
                .filter(|path| !path.trim().is_empty())?;
            (!name.is_empty() && seen.insert(name.to_owned())).then(|| {
                let plugin = skill["pluginId"].as_str().map(str::to_owned);
                let description = skill["shortDescription"]
                    .as_str()
                    .or(skill["description"].as_str())
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                    .map(str::to_owned);
                ProviderCommand {
                    kind: ProviderCommandKind::Skill,
                    name: name.into(),
                    description,
                    argument_hint: None,
                    source: if plugin.is_some() {
                        ProviderCommandSource::Plugin
                    } else {
                        match skill["scope"].as_str().unwrap_or_default() {
                            "repo" | "project" | "workspace" => ProviderCommandSource::Project,
                            "user" | "personal" => ProviderCommandSource::User,
                            "system" | "admin" => ProviderCommandSource::System,
                            _ => ProviderCommandSource::Provider,
                        }
                    },
                    plugin,
                    skill_path: Some(path.into()),
                    user_invocation_only: false,
                }
            })
        })
        .take(MAX_SKILLS)
        .collect()
}

/// `compact` from the operation table (slash-menu.md): the app runs it as
/// Codex's `thread/compact/start` (GEN-73).
fn compact_entry() -> ProviderCommand {
    ProviderCommand {
        kind: ProviderCommandKind::Command,
        name: "compact".into(),
        description: Some("Summarize the conversation and reduce context usage".into()),
        argument_hint: None,
        source: ProviderCommandSource::BuiltIn,
        plugin: None,
        skill_path: None,
        user_invocation_only: false,
    }
}

/// A message that is exactly `/compact`; any other text, `/compact`
/// followed by more included, goes to Codex as text.
pub(crate) fn is_compaction(text: &str) -> bool {
    text.trim() == "/compact"
}

/// Why `/feedback`, an operation not built yet, is refused, so it never
/// reaches the model as literal text. `/goal` follows in GEN-303.
const FEEDBACK_REFUSAL: &str = "/feedback is not available in ByteBite Code yet. Run codex and use /feedback there to send it.";

/// The refusal for a message that is `/feedback` with an optional description.
pub(crate) fn refusal(text: &str) -> Option<String> {
    let name = text.trim().strip_prefix('/')?.split_whitespace().next()?;
    (name == "feedback").then(|| FEEDBACK_REFUSAL.to_owned())
}

/// Each selected Skill as Codex's own `skill` input item, before the text.
pub(crate) fn skill_items(skills: &[SkillSelection]) -> Vec<Value> {
    skills
        .iter()
        .filter_map(|skill| {
            let path = skill.path.as_deref()?;
            Some(json!({"type": "skill", "name": skill.name, "path": path}))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enabled_skills_are_listed_once_with_their_scope_as_source() {
        let listed = json!({"data": [{"cwd": "/w", "skills": [
            {"name": "probe-echo", "description": "Long", "shortDescription": "Short",
             "path": "/w/.agents/skills/probe-echo/SKILL.md", "scope": "repo", "enabled": true, "pluginId": null},
            {"name": "off", "path": "/x/SKILL.md", "scope": "user", "enabled": false},
            {"name": "probe-echo", "path": "/u/SKILL.md", "scope": "user", "enabled": true},
            {"name": "pathless", "path": "", "scope": "user", "enabled": true},
            {"name": "docs", "path": "/p/SKILL.md", "scope": "user", "enabled": true, "pluginId": "docs@market"}
        ]}]});
        let listed = entries(&listed);
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].name, "probe-echo");
        assert_eq!(listed[0].description.as_deref(), Some("Short"));
        assert_eq!(listed[0].source, ProviderCommandSource::Project);
        assert_eq!(listed[1].source, ProviderCommandSource::Plugin);
        assert_eq!(listed[1].plugin.as_deref(), Some("docs@market"));
    }

    #[test]
    fn only_feedback_is_refused_and_only_a_bare_compact_compacts() {
        assert!(
            refusal("  /feedback the model looped")
                .unwrap()
                .contains("/feedback")
        );
        assert_eq!(refusal("/compact"), None);
        assert_eq!(refusal("/review"), None);
        assert!(is_compaction(" /compact "));
        assert!(!is_compaction("/compact the summary table in README.md"));
        assert!(!is_compaction("please /compact"));
    }

    #[test]
    fn a_selected_skill_becomes_a_skill_item_with_its_path() {
        let skill = SkillSelection {
            provider_instance: "codex".into(),
            workspace: "/w".into(),
            name: "probe-echo".into(),
            path: Some("/w/.agents/skills/probe-echo/SKILL.md".into()),
            source: ProviderCommandSource::Project,
            user_invocation_only: false,
        };
        assert_eq!(
            skill_items(&[skill]),
            vec![json!({"type": "skill", "name": "probe-echo",
                        "path": "/w/.agents/skills/probe-echo/SKILL.md"})]
        );
    }
}
