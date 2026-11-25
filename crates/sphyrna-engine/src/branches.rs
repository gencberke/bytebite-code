//! Branch list and switch for an open Session's or the New session draft's
//! workspace (D-65, `docs/specs/branch-switching.md`). The workspace is resolved
//! under the state lock; Git runs outside it, and the binding is checked again
//! before reporting.
use super::{Engine, State, draft};
use sphyrna_contracts::{
    BranchList, BranchSwitchOutcome, BranchTarget, EntityUpdate, SwitchBranchRequest,
};
use std::path::Path;

const STOP_TO_SWITCH: &str = "Stop the agent to switch branch.";
const CHANGED: &str = "The workspace changed while reading branches. Try again.";

fn workspace_of(state: &State, target: &BranchTarget) -> Result<String, String> {
    match target {
        BranchTarget::Session { session_id } => state
            .sessions
            .get(session_id)
            .map(|session| session.summary.workspace.clone())
            .ok_or_else(|| "Session not found".into()),
        BranchTarget::Draft => state
            .draft
            .as_ref()
            .map(|draft| draft.workspace.clone())
            .ok_or_else(|| "New session has no draft".into()),
    }
}

impl Engine {
    pub fn read_branches(&self, target: BranchTarget) -> Result<BranchList, String> {
        let (epoch, workspace) = {
            let state = self.0.lock_state()?;
            (state.epoch.clone(), workspace_of(&state, &target)?)
        };
        let list = if workspace.is_empty() {
            BranchList {
                workspace: workspace.clone(),
                current: None,
                branches: Vec::new(),
                unavailable: Some("There is no workspace folder.".into()),
            }
        } else {
            sphyrna_checkpoint::list_local_branches(Path::new(&workspace))
        };
        let state = self.0.lock_state()?;
        if state.epoch != epoch || workspace_of(&state, &target).as_ref() != Ok(&workspace) {
            return Err(CHANGED.into());
        }
        Ok(list)
    }

    pub fn switch_branch(
        &self,
        request: SwitchBranchRequest,
    ) -> Result<BranchSwitchOutcome, String> {
        let SwitchBranchRequest {
            target,
            branch,
            create,
            confirmed,
        } = request;
        let (epoch, workspace) = {
            let state = self.0.lock_state()?;
            let workspace = workspace_of(&state, &target)?;
            if workspace.is_empty() {
                return Ok(BranchSwitchOutcome::Refused {
                    message: "There is no workspace folder.".into(),
                });
            }
            let own = match &target {
                BranchTarget::Session { session_id } => Some(session_id.as_str()),
                BranchTarget::Draft => None,
            };
            if let Some(own) = own
                && state.sessions[own].summary.latest_turn_status.is_active()
            {
                return Ok(BranchSwitchOutcome::Refused {
                    message: STOP_TO_SWITCH.into(),
                });
            }
            if !confirmed {
                let mut working: Vec<_> = state
                    .sessions
                    .values()
                    .filter(|session| {
                        Some(session.summary.id.as_str()) != own
                            && session.summary.workspace == workspace
                            && session.summary.latest_turn_status.is_active()
                    })
                    .map(|session| {
                        (
                            session.summary.last_activity_at_ms,
                            session.summary.title.clone(),
                        )
                    })
                    .collect();
                if !working.is_empty() {
                    working.sort_by(|left, right| right.0.total_cmp(&left.0));
                    return Ok(BranchSwitchOutcome::NeedsConfirmation {
                        working_sessions: working.into_iter().map(|(_, title)| title).collect(),
                    });
                }
            }
            (state.epoch.clone(), workspace)
        };
        let path = Path::new(&workspace);
        let outcome = if create {
            sphyrna_checkpoint::create_branch(path, &branch)
        } else {
            sphyrna_checkpoint::switch_branch(path, &branch)
        };
        let mut state = self.0.lock_state()?;
        if state.epoch != epoch || workspace_of(&state, &target).as_ref() != Ok(&workspace) {
            return Err("The workspace changed while switching branch. Reopen the picker to see the current branch.".into());
        }
        if let BranchSwitchOutcome::Switched { checkout } = &outcome
            && matches!(target, BranchTarget::Draft)
            && let Some(mut current) = state.draft.clone()
            && current.checkout.as_ref() != Some(checkout)
        {
            current.checkout = draft::checkout_for(&current.workspace).or(Some(checkout.clone()));
            self.publish(
                &mut state,
                EntityUpdate::DraftChanged {
                    draft: Some(current),
                },
            );
        }
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use async_trait::async_trait;
    use sphyrna_contracts::{
        BranchSwitchOutcome, BranchTarget, DraftState, EngineUpdate, SwitchBranchRequest,
    };
    use tokio::time::{Duration, sleep, timeout};

    /// Finishes every Turn except one whose prompt is "hold", which stays working.
    struct Peer;
    #[async_trait]
    impl Provider for Peer {
        fn for_turn(&self) -> Arc<dyn Provider> {
            Arc::new(Peer)
        }
        async fn open_runtime(
            &self,
            launch: sphyrna_provider::RuntimeLaunch,
            _: &tokio::sync::mpsc::UnboundedSender<sphyrna_provider::protocol::ProviderEvent>,
        ) -> Result<Box<dyn sphyrna_provider::ProviderRuntime + '_>, String> {
            Ok(sphyrna_provider_test_support::execution::scripted_runtime(
                launch,
                move |request, mut controls, events| async move {
                    if request.text == "hold" {
                        let _ = controls.recv().await;
                    } else {
                        let _ = events.send(ProviderEvent::ConversationConfirmed {
                            reference: "native-ref".into(),
                        });
                        let _ = events.send(ProviderEvent::Terminal {
                            outcome: Outcome::Completed,
                        });
                    }
                    Ok(())
                },
            ))
        }
    }

    fn git(workspace: &std::path::Path, args: &[&str]) -> String {
        let output = std::process::Command::new("git")
            .current_dir(workspace)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }

    fn repository(dir: &std::path::Path) -> std::path::PathBuf {
        let workspace = dir.join("workspace");
        std::fs::create_dir(&workspace).unwrap();
        git(&workspace, &["init", "-q", "--initial-branch=main"]);
        std::fs::write(workspace.join("file.txt"), "base\n").unwrap();
        git(&workspace, &["add", "-A"]);
        git(&workspace, &["commit", "-qm", "base"]);
        git(&workspace, &["branch", "feature"]);
        workspace.canonicalize().unwrap()
    }

    fn start(engine: &Engine, command_id: &str, text: &str) -> String {
        let receipt = engine.dispatch(Command::StartSession {
            command_id: command_id.into(),
            text: text.into(),
            expected_draft_revision: None,
        });
        assert!(receipt.accepted, "{receipt:?}");
        receipt.session_id.unwrap()
    }

    async fn wait_status(engine: &Engine, id: &str, working: bool) {
        timeout(Duration::from_secs(5), async {
            loop {
                let done = {
                    let state = engine.0.state.lock().unwrap();
                    let session = &state.sessions[id];
                    if working {
                        session.summary.latest_turn_status.is_active()
                    } else {
                        !session.summary.latest_turn_status.is_active() && !state.has_runtime(id)
                    }
                };
                if done {
                    break;
                }
                sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
    }

    fn switch(target: BranchTarget, branch: &str, confirmed: bool) -> SwitchBranchRequest {
        SwitchBranchRequest {
            target,
            branch: branch.into(),
            create: false,
            confirmed,
        }
    }

    fn head(workspace: &std::path::Path) -> String {
        git(workspace, &["symbolic-ref", "--short", "HEAD"])
            .trim()
            .into()
    }

    #[tokio::test]
    async fn own_working_turn_refuses_and_other_working_sessions_need_confirmation() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = repository(dir.path());
        let engine = Engine::open(workspace.clone(), Arc::new(Peer), dir.path().join("store"));
        let idle = start(&engine, "start-idle", "finish");
        wait_status(&engine, &idle, false).await;
        let busy = start(&engine, "start-busy", "hold");
        wait_status(&engine, &busy, true).await;
        let busy_title = engine.0.state.lock().unwrap().sessions[&busy]
            .summary
            .title
            .clone();

        let own = BranchTarget::Session {
            session_id: busy.clone(),
        };
        assert_eq!(
            engine.switch_branch(switch(own.clone(), "feature", true)),
            Ok(BranchSwitchOutcome::Refused {
                message: "Stop the agent to switch branch.".into()
            })
        );
        assert_eq!(head(&workspace), "main");

        let other = BranchTarget::Session {
            session_id: idle.clone(),
        };
        let list = engine.read_branches(other.clone()).unwrap();
        assert_eq!(list.current.as_deref(), Some("main"));
        assert_eq!(list.branches.len(), 2);

        assert_eq!(
            engine.switch_branch(switch(other.clone(), "feature", false)),
            Ok(BranchSwitchOutcome::NeedsConfirmation {
                working_sessions: vec![busy_title.clone()]
            })
        );
        assert_eq!(
            engine.switch_branch(switch(BranchTarget::Draft, "feature", false)),
            Err("New session has no draft".into())
        );
        assert_eq!(head(&workspace), "main");

        let Ok(BranchSwitchOutcome::Switched { checkout }) =
            engine.switch_branch(switch(other.clone(), "feature", true))
        else {
            panic!("confirmed switch did not switch");
        };
        assert_eq!(checkout.label, "feature");
        assert_eq!(head(&workspace), "feature");
        assert_eq!(
            engine.read_branches(other).unwrap().current.as_deref(),
            Some("feature")
        );
    }

    #[tokio::test]
    async fn the_draft_checkout_follows_a_switch() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = repository(dir.path());
        let engine = Engine::open(workspace.clone(), Arc::new(Peer), dir.path().join("store"));
        {
            let mut state = engine.0.state.lock().unwrap();
            let workspace = workspace.to_string_lossy().into_owned();
            state.draft = Some(DraftState {
                work_mode_revision: "revision".into(),
                work_modes: None,
                checkout: draft::checkout_for(&workspace),
                provider_instance: "default".into(),
                project_id: None,
                workspace,
                provider: "Peer".into(),
                checking: false,
                availability: None,
                selection: None,
                error: None,
                runtime_mode: "test".into(),
            });
        }
        assert_eq!(
            engine
                .0
                .state
                .lock()
                .unwrap()
                .draft
                .as_ref()
                .unwrap()
                .checkout
                .as_ref()
                .map(|c| c.label.as_str()),
            Some("main")
        );
        let mut updates = engine.0.updates.subscribe();

        let outcome = engine
            .switch_branch(SwitchBranchRequest {
                target: BranchTarget::Draft,
                branch: "feat/draft".into(),
                create: true,
                confirmed: false,
            })
            .unwrap();
        let BranchSwitchOutcome::Switched { checkout } = outcome else {
            panic!("create did not switch: {outcome:?}");
        };
        assert_eq!(checkout.label, "feat/draft");
        assert_eq!(head(&workspace), "feat/draft");
        let draft = engine.0.state.lock().unwrap().draft.clone().unwrap();
        assert_eq!(draft.checkout, Some(checkout.clone()));
        let event = updates.try_recv().unwrap();
        let EngineUpdate::DraftChanged {
            draft: Some(published),
        } = event.update
        else {
            panic!("expected a draft update, got {:?}", event.update);
        };
        assert_eq!(published.checkout, Some(checkout));
        assert_eq!(
            engine
                .read_branches(BranchTarget::Draft)
                .unwrap()
                .current
                .as_deref(),
            Some("feat/draft")
        );
    }
}
