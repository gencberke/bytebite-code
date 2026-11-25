//! Branch list and switch for an open Session's or the New session draft's
//! workspace (D-65, `docs/specs/branch-switching.md`). The workspace is resolved
//! under the state lock; Git runs outside it, and the binding is checked again
//! before reporting. While a switch changes a checkout, its worktree root is
//! claimed in state and no Turn starts in a workspace under it.
use super::{Engine, State, draft};
use sphyrna_checkpoint::BranchCheckout;
use sphyrna_contracts::{
    BranchList, BranchSwitchOutcome, BranchTarget, EntityUpdate, SwitchBranchRequest,
};
use std::path::{Path, PathBuf};

const STOP_TO_SWITCH: &str = "Stop the agent to switch branch.";
const CHANGED: &str = "The workspace changed while reading branches. Try again.";
const SWITCH_CHANGED: &str =
    "The workspace changed while switching branch. Reopen the picker to see the current branch.";
const ALREADY_SWITCHING: &str = "Another branch switch is changing this checkout.";
/// Every direct start refuses with this while its workspace's checkout changes.
pub(super) const SWITCHING: &str =
    "The branch of this checkout is being switched. Send again when it finishes.";

/// A test's hook into a switch's stages ("opened", "claimed").
#[cfg(test)]
pub(super) type StageHook = std::sync::Arc<dyn Fn(&str) + Send + Sync>;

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

fn own_session(target: &BranchTarget) -> Option<&str> {
    match target {
        BranchTarget::Session { session_id } => Some(session_id),
        BranchTarget::Draft => None,
    }
}

fn own_turn_active(state: &State, target: &BranchTarget) -> bool {
    own_session(target)
        .and_then(|own| state.sessions.get(own))
        .is_some_and(|session| session.summary.latest_turn_status.is_active())
}

impl State {
    /// Whether new work may start in `workspace`: not while a branch switch
    /// changes the checkout of the worktree it lies in.
    pub(super) fn admit_during_branch_switch(&self, workspace: &str) -> Result<(), String> {
        if self
            .branch_switches
            .iter()
            .any(|root| Path::new(workspace).starts_with(root))
        {
            Err(SWITCHING.into())
        } else {
            Ok(())
        }
    }
}

/// A claimed worktree root. Released under the lock when the switch reports,
/// or on drop by any other way out (an early return or a panic), which must
/// therefore happen with the state lock released.
struct SwitchClaim {
    engine: Engine,
    root: Option<PathBuf>,
}

impl SwitchClaim {
    fn release(&mut self, state: &mut State) {
        let Some(root) = self.root.take() else {
            return;
        };
        state.branch_switches.retain(|claimed| *claimed != root);
        // A queue head that waited for the switch starts now.
        if tokio::runtime::Handle::try_current().is_err() {
            return;
        }
        let waiting: Vec<_> = state
            .sessions
            .values()
            .filter(|session| {
                Path::new(&session.summary.workspace).starts_with(&root)
                    && !session.summary.queue.entries.is_empty()
            })
            .map(|session| session.summary.id.clone())
            .collect();
        for session_id in waiting {
            self.engine.schedule_queue(state, session_id);
        }
    }
}

impl Drop for SwitchClaim {
    fn drop(&mut self) {
        let engine = self.engine.clone();
        if self.root.is_some()
            && let Ok(mut state) = engine.0.lock_state()
        {
            self.release(&mut state);
        }
    }
}

impl Engine {
    #[cfg(test)]
    fn branch_switch_stage(&self, stage: &str) {
        let hook = self.0.branch_switch_hook.lock().unwrap().clone();
        if let Some(hook) = hook {
            hook(stage);
        }
    }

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
        let refused = |message: &str| {
            Ok(BranchSwitchOutcome::Refused {
                message: message.into(),
            })
        };
        let (epoch, workspace) = {
            let state = self.0.lock_state()?;
            let workspace = workspace_of(&state, &target)?;
            if workspace.is_empty() {
                return refused("There is no workspace folder.");
            }
            if own_turn_active(&state, &target) {
                return refused(STOP_TO_SWITCH);
            }
            (state.epoch.clone(), workspace)
        };
        let checkout = match BranchCheckout::open(Path::new(&workspace)) {
            Ok(checkout) => checkout,
            Err(message) => return refused(&message),
        };
        let root = checkout.root().to_path_buf();
        #[cfg(test)]
        self.branch_switch_stage("opened");
        // Claim the checkout: from here no Turn starts under its root, and a
        // Turn started before is seen below.
        let (mut claim, others) = {
            let mut state = self.0.lock_state()?;
            if state.epoch != epoch || workspace_of(&state, &target).as_ref() != Ok(&workspace) {
                return Err(SWITCH_CHANGED.into());
            }
            if own_turn_active(&state, &target) {
                return refused(STOP_TO_SWITCH);
            }
            if state
                .branch_switches
                .iter()
                .any(|claimed| claimed.starts_with(&root) || root.starts_with(claimed))
            {
                return refused(ALREADY_SWITCHING);
            }
            let own = own_session(&target);
            let others: Vec<_> = state
                .sessions
                .values()
                .filter(|session| {
                    !confirmed
                        && Some(session.summary.id.as_str()) != own
                        && Path::new(&session.summary.workspace).starts_with(&root)
                        && session.summary.latest_turn_status.is_active()
                })
                .map(|session| {
                    (
                        session.summary.last_activity_at_ms,
                        session.summary.title.clone(),
                        session.summary.workspace.clone(),
                    )
                })
                .collect();
            state.branch_switches.push(root.clone());
            (
                SwitchClaim {
                    engine: self.clone(),
                    root: Some(root.clone()),
                },
                others,
            )
        };
        // Other working Sessions in this same worktree, wherever in it their
        // folder is; a linked worktree nested inside the root is another checkout.
        let mut working: Vec<_> = others
            .into_iter()
            .filter(|(_, _, folder)| {
                BranchCheckout::open(Path::new(folder))
                    .is_ok_and(|other| other.root() == root.as_path())
            })
            .map(|(activity, title, _)| (activity, title))
            .collect();
        if !working.is_empty() {
            working.sort_by(|left, right| right.0.total_cmp(&left.0));
            return Ok(BranchSwitchOutcome::NeedsConfirmation {
                working_sessions: working.into_iter().map(|(_, title)| title).collect(),
            });
        }
        #[cfg(test)]
        self.branch_switch_stage("claimed");
        let outcome = checkout.switch(&branch, create);
        let mut state = self.0.lock_state()?;
        claim.release(&mut state);
        if state.epoch != epoch || workspace_of(&state, &target).as_ref() != Ok(&workspace) {
            return Err(SWITCH_CHANGED.into());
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
    use super::{STOP_TO_SWITCH, SWITCHING};
    use async_trait::async_trait;
    use sphyrna_contracts::{
        BranchSwitchOutcome, BranchTarget, CommandReceipt, DraftState, EngineUpdate,
        SwitchBranchRequest,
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

    fn draft_at(engine: &Engine, workspace: &std::path::Path) {
        let workspace = workspace.to_string_lossy().into_owned();
        engine.0.state.lock().unwrap().draft = Some(DraftState {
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

    fn send(engine: &Engine, session_id: &str, command_id: &str, text: &str) -> CommandReceipt {
        engine.dispatch(Command::SendMessage {
            command_id: command_id.into(),
            session_id: session_id.into(),
            text: text.into(),
        })
    }

    fn on_stage(engine: &Engine, hook: impl Fn(&str) + Send + Sync + 'static) {
        *engine.0.branch_switch_hook.lock().unwrap() = Some(Arc::new(hook));
    }

    /// Blocks until every queue kick scheduled so far has run to its end.
    fn settle_queue_kicks(engine: &Engine) {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while engine
            .0
            .state
            .lock()
            .unwrap()
            .queue_kicks
            .iter()
            .any(|finished| !*finished.borrow())
        {
            assert!(
                std::time::Instant::now() < deadline,
                "queue kick did not end"
            );
            std::thread::yield_now();
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn no_turn_starts_in_the_checkout_while_its_branch_switches() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = repository(dir.path());
        let engine = Engine::open(workspace.clone(), Arc::new(Peer), dir.path().join("store"));
        let own = start(&engine, "start-own", "finish");
        let queued = start(&engine, "start-queued", "finish");
        wait_status(&engine, &own, false).await;
        wait_status(&engine, &queued, false).await;
        draft_at(&engine, &workspace);
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        {
            let (engine_in_hook, own, queued, seen) =
                (engine.clone(), own.clone(), queued.clone(), seen.clone());
            on_stage(&engine, move |stage| {
                if stage != "claimed" {
                    return;
                }
                let engine = &engine_in_hook;
                let mut seen = seen.lock().unwrap();
                seen.push(send(engine, &own, "send-during-switch", "finish").error);
                seen.push(
                    engine
                        .dispatch(Command::StartSession {
                            command_id: "start-during-switch".into(),
                            text: "finish".into(),
                            expected_draft_revision: None,
                        })
                        .error,
                );
                let selection = engine.0.state.lock().unwrap().sessions[&queued]
                    .summary
                    .latest_model_selection
                    .clone();
                let receipt = engine.dispatch(Command::QueueMessage {
                    command_id: "queue-during-switch".into(),
                    session_id: queued.clone(),
                    text: "finish".into(),
                    model_selection: selection,
                });
                assert!(receipt.accepted, "{receipt:?}");
                settle_queue_kicks(engine);
                let state = engine.0.state.lock().unwrap();
                let session = &state.sessions[&queued];
                assert!(!session.summary.latest_turn_status.is_active());
                assert_eq!(session.summary.queue.entries.len(), 1);
            });
        }

        let outcome = engine.switch_branch(switch(
            BranchTarget::Session {
                session_id: own.clone(),
            },
            "feature",
            false,
        ));
        assert!(
            matches!(outcome, Ok(BranchSwitchOutcome::Switched { .. })),
            "{outcome:?}"
        );
        assert_eq!(head(&workspace), "feature");
        let switching = Some(SWITCHING.to_string());
        assert_eq!(*seen.lock().unwrap(), [switching.clone(), switching]);

        // The waiting queue head starts once the switch has ended, and the
        // Session takes direct messages again.
        timeout(Duration::from_secs(5), async {
            while !engine.0.state.lock().unwrap().sessions[&queued]
                .summary
                .queue
                .entries
                .is_empty()
            {
                sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        wait_status(&engine, &queued, false).await;
        let receipt = send(&engine, &own, "send-after-switch", "finish");
        assert!(receipt.accepted, "{receipt:?}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_turn_started_while_the_switch_opens_the_checkout_stops_it() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = repository(dir.path());
        let engine = Engine::open(workspace.clone(), Arc::new(Peer), dir.path().join("store"));
        let own = start(&engine, "start-own", "finish");
        wait_status(&engine, &own, false).await;
        {
            let (engine_in_hook, own) = (engine.clone(), own.clone());
            on_stage(&engine, move |stage| {
                if stage == "opened" {
                    let receipt = send(&engine_in_hook, &own, "send-before-claim", "hold");
                    assert!(receipt.accepted, "{receipt:?}");
                }
            });
        }
        assert_eq!(
            engine.switch_branch(switch(
                BranchTarget::Session {
                    session_id: own.clone()
                },
                "feature",
                true,
            )),
            Ok(BranchSwitchOutcome::Refused {
                message: STOP_TO_SWITCH.into()
            })
        );
        assert_eq!(head(&workspace), "main");
        assert!(engine.0.state.lock().unwrap().branch_switches.is_empty());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn working_sessions_anywhere_in_the_same_worktree_need_confirmation() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = repository(dir.path());
        let sub = workspace.join("sub");
        std::fs::create_dir(&sub).unwrap();
        let nested = workspace.join("nested");
        git(
            &workspace,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "nested",
                nested.to_str().unwrap(),
            ],
        );
        let engine = Engine::open(workspace.clone(), Arc::new(Peer), dir.path().join("store"));
        let at_root = start(&engine, "start-root", "hold");
        draft_at(&engine, &nested);
        let in_nested = start(&engine, "start-nested", "hold");
        draft_at(&engine, &sub);
        let in_sub = start(&engine, "start-sub", "finish");
        wait_status(&engine, &at_root, true).await;
        wait_status(&engine, &in_nested, true).await;
        wait_status(&engine, &in_sub, false).await;
        let root_title = engine.0.state.lock().unwrap().sessions[&at_root]
            .summary
            .title
            .clone();

        let from_sub = BranchTarget::Session { session_id: in_sub };
        assert_eq!(
            engine.switch_branch(switch(from_sub.clone(), "feature", false)),
            Ok(BranchSwitchOutcome::NeedsConfirmation {
                working_sessions: vec![root_title]
            })
        );
        assert_eq!(head(&workspace), "main");
        assert!(engine.0.state.lock().unwrap().branch_switches.is_empty());
        assert!(matches!(
            engine.switch_branch(switch(from_sub, "feature", true)),
            Ok(BranchSwitchOutcome::Switched { .. })
        ));
        assert_eq!(head(&workspace), "feature");
        assert_eq!(head(&nested), "nested");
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
