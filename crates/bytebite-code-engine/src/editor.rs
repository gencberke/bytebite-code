use crate::Engine;
use bytebite_code_contracts::{EDITOR_SETTING_KEY, EditorPreference};
use serde::Deserialize;
use std::path::PathBuf;

impl Engine {
    /// Read the saved workspace and editor together, before the host resolves and opens a file.
    pub fn editor_context(&self, session_id: &str) -> Result<(PathBuf, EditorPreference), String> {
        let state = self.0.lock_state()?;
        if state.store.is_none() {
            return Err("Settings are unavailable because the store could not be opened".into());
        }
        let session = state.sessions.get(session_id).ok_or("Session not found")?;
        let editor = match state.settings.get(EDITOR_SETTING_KEY) {
            Some(setting) => EditorPreference::deserialize(&setting.value)
                .map_err(|_| "The saved editor is unsupported. Choose an editor in Settings.")?,
            None => EditorPreference::default(),
        };
        Ok((PathBuf::from(&session.summary.workspace), editor))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use bytebite_code_contracts::{Command, Setting};
    use bytebite_code_provider::{
        Provider,
        protocol::{Outcome, ProviderEvent},
    };
    use serde_json::json;
    use std::sync::Arc;

    struct CompletedProvider;

    #[async_trait]
    impl Provider for CompletedProvider {
        fn for_turn(&self) -> Arc<dyn Provider> {
            Arc::new(Self)
        }

        async fn open_runtime(
            &self,
            launch: bytebite_code_provider::RuntimeLaunch,
            _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
        ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
            Ok(
                bytebite_code_provider_test_support::execution::scripted_runtime(
                    launch,
                    move |_, _, events| async move {
                        let _ = events.send(ProviderEvent::Terminal {
                            outcome: Outcome::Completed,
                        });
                        Ok(())
                    },
                ),
            )
        }
    }

    #[tokio::test]
    async fn editor_context_reads_the_saved_session_workspace_and_choice_after_restart() {
        let directory = tempfile::tempdir().unwrap();
        let workspace = directory.path().join("saved workspace");
        std::fs::create_dir(&workspace).unwrap();
        let workspace = bytebite_code_contracts::path_spelling::canonical(&workspace).unwrap();
        let store = directory.path().join("store");
        let engine = Engine::open(
            workspace.clone(),
            Arc::new(CompletedProvider),
            store.clone(),
        );
        let receipt = engine.dispatch(Command::StartSession {
            command_id: "start".into(),
            text: "Open a file from this workspace".into(),
            expected_draft_revision: None,
        });
        assert!(receipt.accepted, "{receipt:?}");
        let session = receipt.session_id.unwrap();
        assert_eq!(
            engine.editor_context(&session).unwrap(),
            (workspace.clone(), EditorPreference::System)
        );
        let save = |engine: &Engine, id: &str, value| {
            let receipt = engine.dispatch(Command::SaveSetting {
                command_id: id.into(),
                setting: Setting {
                    key: EDITOR_SETTING_KEY.into(),
                    value,
                },
            });
            assert!(receipt.accepted, "{receipt:?}");
        };
        save(&engine, "editor", json!("vscode"));
        engine.shutdown().await;
        drop(engine);

        let restarted = Engine::open(directory.path().into(), Arc::new(CompletedProvider), store);
        assert_eq!(
            restarted.editor_context(&session).unwrap(),
            (workspace, EditorPreference::Vscode)
        );
        assert!(restarted.editor_context("missing").is_err());
        save(&restarted, "unknown-editor", json!("newer-editor"));
        assert!(
            restarted
                .editor_context(&session)
                .unwrap_err()
                .contains("saved editor is unsupported")
        );
    }
}
