//! Branch list and switch for an open Session's or the New session draft's
//! workspace (D-65, `docs/specs/branch-switching.md`). The workspace is resolved
//! under the state lock; Git runs outside it, and the binding is checked again
//! before reporting. While a switch changes a checkout, its worktree root is
//! claimed in state and no Turn starts in a workspace under it.
use super::{Engine, State, draft};
use bytebite_code_checkpoint::{BranchCheckout, SwitchPreparation};
use bytebite_code_contracts::{
    BranchList, BranchSwitchOutcome, BranchTarget, DraftState, EngineUpdate, EntityUpdate,
    SessionSummary, SessionWorktreeState, SwitchBranchRequest, WorkspaceCheckout,
    WorkspaceCheckoutEntry,
};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::Arc,
};

/// What a branch or worktree read reports when its workspace has no folder.
pub(super) const NO_WORKSPACE: &str = "There is no workspace folder.";
const STOP_TO_SWITCH: &str = "Stop the agent to switch branch.";
const CHANGED: &str = "The workspace changed while reading branches. Try again.";
const SWITCH_CHANGED: &str =
    "The workspace changed while switching branch. Reopen the picker to see the current branch.";
const ALREADY_SWITCHING: &str = "Another branch switch is changing this checkout.";
/// A Session's worktree that is not made yet has no branch of its own (GEN-74).
const WORKTREE_NOT_READY: &str = "Wait until the worktree is created to switch its branch.";
/// A deleted Session's worktree that Git is removing takes no new work (GEN-74).
pub(super) const REMOVING_WORKTREE: &str = "This worktree is being removed.";
const DRAFT_CHANGED: &str =
    "New session changed before the branch switched. Pick the branch again from the current draft.";
/// Why queued work in a checkout waits after its switch was interrupted.
pub(super) const INTERRUPTED: &str = "A branch switch was interrupted, so this checkout may be \
    partly switched. Check its files, then resume the queue.";
/// Every direct start refuses with this while its workspace's checkout changes.
pub(super) const SWITCHING: &str =
    "The branch of this checkout is being switched. Send again when it finishes.";

/// What a branch or worktree picker binds to: the one Session or the draft it
/// was opened for, without the rest of the engine's state.
pub struct CheckoutSource {
    pub epoch: String,
    pub storage_error: Option<String>,
    /// The New session draft, for a draft target.
    pub draft: Option<DraftState>,
    /// The Session's summary, for a Session target that is not archived.
    pub session: Option<SessionSummary>,
}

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
            .draft_checkout_folder()
            .ok_or_else(|| "New session has no draft".into()),
    }
}

/// A draft switch names the draft revision it was chosen in; a Session switch names none.
fn target_revision_matches(state: &State, target: &BranchTarget, expected: Option<&str>) -> bool {
    match target {
        BranchTarget::Session { .. } => expected.is_none(),
        BranchTarget::Draft => state
            .draft
            .as_ref()
            .is_some_and(|draft| expected == Some(draft.work_mode_revision.as_str())),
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
        } else if self
            .removing_worktrees
            .iter()
            .any(|worktree| Path::new(workspace).starts_with(worktree))
        {
            Err(REMOVING_WORKTREE.into())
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
    /// The checkout was interrupted: these Sessions' waiting queues are held
    /// rather than started when the claim is released.
    interrupted: Option<Vec<String>>,
}

impl SwitchClaim {
    fn release(&mut self, state: &mut State) {
        let Some(root) = self.root.take() else {
            return;
        };
        state.branch_switches.retain(|claimed| *claimed != root);
        if let Some(sessions) = &self.interrupted {
            self.engine.hold_interrupted_queues(state, sessions);
            return;
        }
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

    /// The checkout of every workspace an active Session works in, each read once from its Git
    /// HEAD outside the state lock. A workspace outside Git, or one Git cannot read, is left out.
    pub fn read_session_checkouts(&self) -> Result<Vec<WorkspaceCheckoutEntry>, String> {
        let workspaces: BTreeSet<String> = {
            let state = self.0.lock_state()?;
            state
                .order
                .iter()
                .filter(|id| !state.archived(id))
                .filter_map(|id| state.sessions.get(id))
                .map(|session| session.summary.workspace.clone())
                .filter(|workspace| !workspace.is_empty())
                .collect()
        };
        Ok(workspaces
            .into_iter()
            .filter_map(|workspace| {
                let checkout = draft::checkout_for(&workspace)?;
                Some(WorkspaceCheckoutEntry {
                    workspace,
                    checkout,
                })
            })
            .collect())
    }

    pub fn checkout_source(&self, target: &BranchTarget) -> Result<CheckoutSource, String> {
        let state = self.0.lock_state()?;
        let session = |id: &String| {
            state
                .sessions
                .get(id)
                .filter(|session| session.summary.archive.is_none())
                .map(|session| session.summary.clone())
        };
        Ok(CheckoutSource {
            epoch: state.epoch.clone(),
            storage_error: state.storage.as_ref().and_then(|s| s.error.clone()),
            draft: match target {
                BranchTarget::Draft => state.draft.clone(),
                BranchTarget::Session { .. } => None,
            },
            session: match target {
                BranchTarget::Draft => None,
                BranchTarget::Session { session_id } => session(session_id),
            },
        })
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
                unavailable: Some(NO_WORKSPACE.into()),
            }
        } else {
            let _read = self.begin_workspace_read(&workspace)?;
            bytebite_code_checkpoint::list_local_branches(Path::new(&workspace))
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
            expected_draft_revision,
        } = request;
        let expected = expected_draft_revision.as_deref();
        let refused = |message: &str| {
            Ok(BranchSwitchOutcome::Refused {
                message: message.into(),
            })
        };
        let (epoch, workspace) = {
            let state = self.0.lock_state()?;
            let workspace = workspace_of(&state, &target)?;
            if !target_revision_matches(&state, &target, expected) {
                return refused(DRAFT_CHANGED);
            }
            if workspace.is_empty() {
                return refused(NO_WORKSPACE);
            }
            if own_turn_active(&state, &target) {
                return refused(STOP_TO_SWITCH);
            }
            if own_session(&target).is_some_and(|own| state.recovering_worktrees.contains(own)) {
                return refused(super::session_worktrees::CLEANING_UP_WORKTREE);
            }
            if own_session(&target)
                .and_then(|own| state.sessions.get(own))
                .and_then(|session| session.summary.worktree.as_ref())
                .is_some_and(|worktree| worktree.state != SessionWorktreeState::Ready)
            {
                return refused(WORKTREE_NOT_READY);
            }
            (state.epoch.clone(), workspace)
        };
        let unchanged = |state: &State| {
            !state.closing
                && state.epoch == epoch
                && workspace_of(state, &target).as_ref() == Ok(&workspace)
                && target_revision_matches(state, &target, expected)
        };
        let preparing = match self.begin_workspace_read(&workspace) {
            Ok(read) => read,
            Err(message) if message == SWITCHING => return refused(ALREADY_SWITCHING),
            Err(message) => return refused(&message),
        };
        let checkout = match BranchCheckout::open(Path::new(&workspace)) {
            Ok(checkout) => checkout,
            Err(message) => return refused(&message),
        };
        #[cfg(test)]
        let checkout = match *self.0.branch_checkout_limits.lock().unwrap() {
            Some((run, grace)) => checkout.with_checkout_limit(run).with_stop_grace(grace),
            None => checkout,
        };
        let root = checkout.root().to_path_buf();
        // Everything that changes nothing comes first: the branch already
        // current, an invalid name or a missing branch settle here, before
        // any claim, confirmation or invalidated change window.
        let prepared = match checkout.prepare(&branch, create) {
            SwitchPreparation::Ready(prepared) => prepared,
            SwitchPreparation::Settled(outcome) => {
                let state = self.0.lock_state()?;
                if !unchanged(&state) {
                    return Err(SWITCH_CHANGED.into());
                }
                return Ok(outcome);
            }
        };
        drop(preparing);
        // Which saved folders lie in this worktree, worked out before the
        // claim and without Git: no Session, idle or not, costs the claimed
        // switch a process.
        let mut folders = std::collections::HashMap::<String, bool>::new();
        folders.insert(workspace.clone(), true);
        let saved = folders_under(&*self.0.lock_state()?, &root);
        for folder in saved {
            folders
                .entry(folder)
                .or_insert_with_key(|folder| same_worktree(Path::new(folder), &root));
        }
        #[cfg(test)]
        self.branch_switch_stage("opened");
        // Claim the checkout: from here no Turn starts under its root, and a
        // Turn started before is seen below.
        let (mut claim, candidates) = {
            let mut state = self.0.lock_state()?;
            if !target_revision_matches(&state, &target, expected) {
                return refused(DRAFT_CHANGED);
            }
            if !unchanged(&state) {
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
            if state
                .removing_worktrees
                .iter()
                .any(|removing| removing.starts_with(&root) || root.starts_with(removing))
            {
                return refused(REMOVING_WORKTREE);
            }
            let candidates: Vec<_> = state
                .sessions
                .values()
                .filter(|session| Path::new(&session.summary.workspace).starts_with(&root))
                .map(|session| Candidate {
                    session_id: session.summary.id.clone(),
                    working: session.summary.latest_turn_status.is_active(),
                    remote_busy: session.remote_workspace_busy(),
                    activity: session.summary.last_activity_at_ms,
                    title: session.summary.title.clone(),
                    folder: session.summary.workspace.clone(),
                })
                .collect();
            state.branch_switches.push(root.clone());
            (
                SwitchClaim {
                    engine: self.clone(),
                    root: Some(root.clone()),
                    interrupted: None,
                },
                candidates,
            )
        };
        // Sessions in this same worktree, wherever in it their folder is; a linked
        // worktree nested inside the root is another checkout. A folder saved
        // since the scan above is looked at now.
        let mut in_worktree = |folder: &str| {
            *folders
                .entry(folder.to_owned())
                .or_insert_with(|| same_worktree(Path::new(folder), &root))
        };
        let candidates: Vec<_> = candidates
            .into_iter()
            .filter(|candidate| in_worktree(&candidate.folder))
            .collect();
        // A confirmation covers working Turns only. Remote resources were
        // sampled under the claim lock, which now prevents new reservations.
        if candidates.iter().any(|candidate| candidate.remote_busy) {
            return refused(
                "Close remote terminals and finish file transfers in this checkout before switching branches.",
            );
        }
        let own = own_session(&target);
        let mut working: Vec<_> = candidates
            .iter()
            .filter(|candidate| {
                !confirmed && candidate.working && Some(candidate.session_id.as_str()) != own
            })
            .map(|candidate| (candidate.activity, candidate.title.clone()))
            .collect();
        if !working.is_empty() {
            working.sort_by(|left, right| right.0.total_cmp(&left.0));
            return Ok(BranchSwitchOutcome::NeedsConfirmation {
                working_sessions: working.into_iter().map(|(_, title)| title).collect(),
            });
        }
        #[cfg(test)]
        self.branch_switch_stage("claimed");
        if let Err(message) = self.0.workspace_readers.drain(&root) {
            return refused(message);
        }
        // The last Git probe, outside the lock: the branch may have gone
        // since it was prepared. A refusal here has invalidated nothing.
        if let Some(refused) = checkout.recheck(&prepared) {
            let mut state = self.0.lock_state()?;
            claim.release(&mut state);
            if !unchanged(&state) {
                return Err(SWITCH_CHANGED.into());
            }
            return Ok(refused);
        }
        #[cfg(test)]
        self.branch_switch_stage("rechecked");
        {
            // The final serialized step, with nothing blocking after it
            // before Git starts: the draft may have moved on while the
            // probes ran. Otherwise the checkout begins, and an after
            // snapshot still open in this worktree would read the new branch
            // as the Turn's edits.
            let mut state = self.0.lock_state()?;
            if !target_revision_matches(&state, &target, expected) {
                claim.release(&mut state);
                return refused(DRAFT_CHANGED);
            }
            if !unchanged(&state) {
                claim.release(&mut state);
                return Err(SWITCH_CHANGED.into());
            }
            self.branch_switch_began(&mut state, &root);
        }
        // Returns once Git has exited, or once it outlived its stop request.
        let run = checkout.run(prepared);
        let outcome = run.outcome;
        let sessions: Vec<_> = candidates
            .into_iter()
            .map(|candidate| candidate.session_id)
            .collect();
        // Every draft bound to this worktree shows its checkout now, not only
        // one that asked for the switch; after an interrupted checkout, as
        // far as it got.
        let draft_folder = {
            let state = self.0.lock_state()?;
            state.draft_checkout_folder()
        };
        let switched = match &outcome {
            BranchSwitchOutcome::Switched { checkout } => Some(Some(checkout)),
            BranchSwitchOutcome::Interrupted { .. } => Some(None),
            _ => None,
        };
        let draft_checkout = match (switched, draft_folder) {
            (Some(reported), Some(folder))
                if !folder.is_empty()
                    && Path::new(&folder).starts_with(&root)
                    && in_worktree(&folder) =>
            {
                let fresh = draft::checkout_for(&folder);
                let fresh = match reported {
                    Some(checkout) if folder == workspace => fresh.or(Some(checkout.clone())),
                    _ => fresh,
                };
                Some((folder, fresh))
            }
            _ => None,
        };
        let mut state = self.0.lock_state()?;
        match &outcome {
            BranchSwitchOutcome::Switched { .. } => {
                claim.release(&mut state);
                self.checkout_switched(&mut state, draft_checkout, &sessions);
            }
            BranchSwitchOutcome::Interrupted { .. } => {
                // Files and Changes show what Git left; nothing queued starts
                // on a tree that may be partly switched.
                self.hold_interrupted_queues(&mut state, &sessions);
                self.checkout_switched(&mut state, draft_checkout, &sessions);
                claim.interrupted = Some(sessions.clone());
                match run.still_running {
                    None => claim.release(&mut state),
                    // Git may still write the tree: the claim stays until it
                    // exits, and then releases, holds and refreshes again.
                    Some(running) => {
                        let root = claim.root.take();
                        let engine = Arc::downgrade(&self.0);
                        std::thread::spawn(move || {
                            running.wait();
                            let Some(inner) = engine.upgrade() else {
                                return;
                            };
                            let engine = Engine(inner);
                            let Ok(mut state) = engine.0.lock_state() else {
                                return;
                            };
                            SwitchClaim {
                                engine: engine.clone(),
                                root,
                                interrupted: Some(sessions.clone()),
                            }
                            .release(&mut state);
                            engine.checkout_switched(&mut state, None, &sessions);
                        });
                    }
                }
            }
            _ => claim.release(&mut state),
        }
        if !unchanged(&state) {
            return Err(SWITCH_CHANGED.into());
        }
        Ok(outcome)
    }

    /// Tells every view of the switched worktree: the draft bound to it and the
    /// Sessions whose files the switch replaced.
    fn checkout_switched(
        &self,
        state: &mut State,
        draft_checkout: Option<(String, Option<WorkspaceCheckout>)>,
        sessions: &[String],
    ) {
        if let Some((folder, fresh)) = draft_checkout
            && let Some(mut current) = state.draft.clone()
            && state.draft_checkout_folder().as_deref() == Some(folder.as_str())
            && current.checkout != fresh
        {
            current.checkout = fresh;
            self.publish(
                state,
                EntityUpdate::DraftChanged {
                    draft: Some(current),
                },
            );
        }
        let session_ids: Vec<_> = sessions
            .iter()
            .filter(|id| state.sessions.contains_key(*id))
            .cloned()
            .collect();
        if !session_ids.is_empty() {
            self.publish_projection(state, EngineUpdate::CheckoutSwitched { session_ids });
        }
    }

    /// An interrupted checkout may have left these Sessions' tree partly
    /// switched: their waiting queues hold until the user resumes them.
    fn hold_interrupted_queues(&self, state: &mut State, sessions: &[String]) {
        for session_id in sessions {
            let Some(session) = state.sessions.get(session_id) else {
                continue;
            };
            let queue = bytebite_code_queue::hold_waiting(&session.summary.queue, INTERRUPTED);
            if queue == session.summary.queue {
                continue;
            }
            let mut summary = session.summary.clone();
            summary.queue = queue;
            self.transition(
                state,
                vec![EntityUpdate::SessionChanged { session: summary }],
                None,
                true,
            );
        }
    }
}

/// A Session whose folder lies under a switching worktree's root.
struct Candidate {
    session_id: String,
    working: bool,
    remote_busy: bool,
    activity: f64,
    title: String,
    folder: String,
}

/// The distinct saved Session folders under `root`.
fn folders_under(state: &State, root: &Path) -> Vec<String> {
    let mut folders: Vec<_> = state
        .sessions
        .values()
        .map(|session| &session.summary.workspace)
        .filter(|folder| Path::new(folder).starts_with(root))
        .cloned()
        .collect();
    folders.sort();
    folders.dedup();
    folders
}

/// Whether `folder` is in the worktree at `root` rather than in another
/// checkout inside it. A nested repository, linked worktree or submodule has
/// its own `.git` entry between the root and the folder, so a few `lstat`
/// calls answer this without running Git. A folder that cannot be looked at
/// (gone, unreadable) still lies in the worktree and counts as in it.
fn same_worktree(folder: &Path, root: &Path) -> bool {
    let Ok(inside) = folder.strip_prefix(root) else {
        return false;
    };
    let mut current = root.to_path_buf();
    inside.components().all(|part| {
        current.push(part);
        std::fs::symlink_metadata(current.join(".git")).is_err()
    })
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use async_trait::async_trait;
    use tokio::time::{Duration, sleep, timeout};
    use {
        super::{DRAFT_CHANGED, INTERRUPTED, STOP_TO_SWITCH, SWITCHING},
        bytebite_code_contracts::{
            BranchSwitchOutcome, BranchTarget, CommandReceipt, DraftState, EngineUpdate,
            SwitchBranchRequest,
        },
    };

    /// Finishes every Turn except one whose prompt is "hold", which stays working.
    struct Peer;
    #[async_trait]
    impl Provider for Peer {
        fn for_turn(&self) -> Arc<dyn Provider> {
            Arc::new(Peer)
        }
        async fn open_runtime(
            &self,
            launch: bytebite_code_provider::RuntimeLaunch,
            _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
        ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
            Ok(
                bytebite_code_provider_test_support::execution::scripted_runtime(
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
                ),
            )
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
        bytebite_code_contracts::path_spelling::canonical(&workspace).unwrap()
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
            expected_draft_revision: None,
        }
    }

    fn draft_switch(engine: &Engine, branch: &str, confirmed: bool) -> SwitchBranchRequest {
        let revision = engine
            .0
            .state
            .lock()
            .unwrap()
            .draft
            .as_ref()
            .map(|draft| draft.work_mode_revision.clone());
        SwitchBranchRequest {
            expected_draft_revision: revision,
            ..switch(BranchTarget::Draft, branch, confirmed)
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
            workspace_choice: None,
            launch_workspace: None,
            worktrees_unavailable: None,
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
    async fn remote_workspace_and_checkout_switch_claim_exclude_each_other() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = repository(dir.path());
        let engine = Engine::open(workspace.clone(), Arc::new(Peer), dir.path().join("store"));
        let session = start(&engine, "open", "finish");
        wait_status(&engine, &session, false).await;
        draft_at(&engine, &workspace);
        let (_, terminal) = engine.reserve_remote_workspace(&session).unwrap();
        let request = draft_switch(&engine, "feature", true);
        assert!(matches!(
            engine.switch_branch(request),
            Ok(BranchSwitchOutcome::Refused { message }) if message.contains("remote")
        ));
        assert_eq!(head(&workspace), "main");
        drop(terminal);
        let weak = Arc::downgrade(&engine.0);
        on_stage(&engine, move |stage| {
            if stage == "claimed" {
                let engine = Engine(weak.upgrade().unwrap());
                assert!(engine.reserve_remote_workspace(&session).is_err());
                assert!(!engine.reserve_idle_shutdown());
            }
        });
        assert!(matches!(
            engine.switch_branch(draft_switch(&engine, "feature", true)),
            Ok(BranchSwitchOutcome::Switched { .. })
        ));
        assert_eq!(head(&workspace), "feature");
        engine.shutdown().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn switching_drains_existing_workers_and_refuses_new_reads_in_the_checkout() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = repository(dir.path());
        let engine = Engine::open(workspace.clone(), Arc::new(Peer), dir.path().join("store"));
        draft_at(&engine, &workspace);
        let read = engine
            .begin_workspace_read(workspace.join("nested").to_str().unwrap())
            .unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        on_stage(&engine, move |stage| {
            if stage == "claimed" || stage == "rechecked" {
                tx.send(stage.to_owned()).unwrap();
            }
        });
        let worker = engine.clone();
        let request = draft_switch(&engine, "feature", false);
        let switch = tokio::task::spawn_blocking(move || worker.switch_branch(request));
        assert_eq!(rx.recv_timeout(Duration::from_secs(10)).unwrap(), "claimed");
        assert!(engine.read_branches(BranchTarget::Draft).is_err());
        let _other = engine
            .begin_workspace_read(dir.path().join("other").to_str().unwrap())
            .unwrap();
        assert!(rx.recv_timeout(Duration::from_millis(500)).is_err());
        assert_eq!(head(&workspace), "main");
        drop(read);
        assert!(matches!(
            switch.await.unwrap(),
            Ok(BranchSwitchOutcome::Switched { .. })
        ));
        assert_eq!(head(&workspace), "feature");
        assert!(engine.read_branches(BranchTarget::Draft).is_ok());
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
                    stopping_turn_id: None,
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
    async fn session_checkouts_follow_the_workspace_head_and_leave_out_archived_sessions() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = repository(dir.path());
        let engine = Engine::open(workspace.clone(), Arc::new(Peer), dir.path().join("store"));
        let first = start(&engine, "start-first", "finish");
        wait_status(&engine, &first, false).await;
        let second = start(&engine, "start-second", "finish");
        wait_status(&engine, &second, false).await;

        // Two Sessions in one workspace read its checkout once.
        let entries = engine.read_session_checkouts().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].workspace, workspace.to_string_lossy());
        assert_eq!(entries[0].checkout.label, "main");
        assert!(!entries[0].checkout.is_worktree);

        // A switch made outside the app shows on the next read.
        git(&workspace, &["checkout", "-q", "feature"]);
        assert_eq!(
            engine.read_session_checkouts().unwrap()[0].checkout.label,
            "feature"
        );

        for (index, id) in [first, second].into_iter().enumerate() {
            let receipt = engine.dispatch(Command::ArchiveSession {
                command_id: format!("archive-{index}"),
                session_id: id,
            });
            assert!(receipt.accepted, "{receipt:?}");
        }
        assert_eq!(engine.read_session_checkouts().unwrap(), vec![]);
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
                workspace_choice: None,
                launch_workspace: None,
                worktrees_unavailable: None,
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
                create: true,
                ..draft_switch(&engine, "feat/draft", false)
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

    fn draft_revision(engine: &Engine) -> String {
        engine
            .0
            .state
            .lock()
            .unwrap()
            .draft
            .as_ref()
            .unwrap()
            .work_mode_revision
            .clone()
    }

    #[tokio::test]
    async fn a_draft_switch_chosen_in_one_project_never_switches_another() {
        let dir = tempfile::tempdir().unwrap();
        let [first, second] = ["a", "b"].map(|project| {
            let parent = dir.path().join(project);
            std::fs::create_dir(&parent).unwrap();
            repository(&parent)
        });
        let engine = Engine::open(first.clone(), Arc::new(Peer), dir.path().join("store"));
        draft_at(&engine, &first);
        let chosen_in_first = draft_switch(&engine, "feature", true);
        // The user moves New session to the other project before confirming.
        draft_at(&engine, &second);
        engine
            .0
            .state
            .lock()
            .unwrap()
            .draft
            .as_mut()
            .unwrap()
            .work_mode_revision = "other revision".into();

        assert_eq!(
            engine.switch_branch(chosen_in_first.clone()),
            Ok(BranchSwitchOutcome::Refused {
                message: DRAFT_CHANGED.into()
            })
        );
        assert_eq!(
            engine.switch_branch(SwitchBranchRequest {
                confirmed: false,
                ..chosen_in_first
            }),
            Ok(BranchSwitchOutcome::Refused {
                message: DRAFT_CHANGED.into()
            })
        );
        assert_eq!(head(&second), "main");
        assert_eq!(head(&first), "main");
        assert!(engine.0.state.lock().unwrap().branch_switches.is_empty());
        assert!(matches!(
            engine.switch_branch(draft_switch(&engine, "feature", true)),
            Ok(BranchSwitchOutcome::Switched { .. })
        ));
        assert_eq!(head(&second), "feature");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_draft_that_moves_on_while_the_checkout_is_claimed_switches_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = repository(dir.path());
        let engine = Engine::open(workspace.clone(), Arc::new(Peer), dir.path().join("store"));
        draft_at(&engine, &workspace);
        let request = draft_switch(&engine, "feature", true);
        {
            let engine_in_hook = engine.clone();
            on_stage(&engine, move |stage| {
                if stage == "claimed" {
                    // The user moves New session on after the claim, before Git runs.
                    engine_in_hook
                        .0
                        .state
                        .lock()
                        .unwrap()
                        .draft
                        .as_mut()
                        .unwrap()
                        .work_mode_revision = "moved on".into();
                }
            });
        }

        assert_eq!(
            engine.switch_branch(request),
            Ok(BranchSwitchOutcome::Refused {
                message: DRAFT_CHANGED.into()
            })
        );
        assert_eq!(head(&workspace), "main");
        assert!(engine.0.state.lock().unwrap().branch_switches.is_empty());
    }

    #[tokio::test]
    async fn a_session_switch_moves_the_draft_bound_to_the_same_worktree() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = repository(dir.path());
        let sub = workspace.join("sub");
        std::fs::create_dir(&sub).unwrap();
        let engine = Engine::open(workspace.clone(), Arc::new(Peer), dir.path().join("store"));
        let session = start(&engine, "start", "finish");
        wait_status(&engine, &session, false).await;
        // New session is configured for a folder inside the same worktree.
        draft_at(&engine, &sub);
        let revision = draft_revision(&engine);
        let mut updates = engine.0.updates.subscribe();

        assert!(matches!(
            engine.switch_branch(switch(
                BranchTarget::Session {
                    session_id: session
                },
                "feature",
                false
            )),
            Ok(BranchSwitchOutcome::Switched { .. })
        ));
        let draft = engine.0.state.lock().unwrap().draft.clone().unwrap();
        assert_eq!(
            draft.checkout.as_ref().map(|c| c.label.as_str()),
            Some("feature")
        );
        assert_eq!(
            draft.work_mode_revision, revision,
            "the draft target is unchanged"
        );
        let published =
            std::iter::from_fn(|| updates.try_recv().ok()).find_map(|event| match event.update {
                EngineUpdate::DraftChanged { draft: Some(draft) } => draft.checkout,
                _ => None,
            });
        assert_eq!(published.map(|c| c.label), Some("feature".into()));
    }

    #[tokio::test]
    async fn a_switch_names_every_session_in_its_worktree_and_no_other() {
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
        let at_root = start(&engine, "start-root", "finish");
        draft_at(&engine, &sub);
        let in_sub = start(&engine, "start-sub", "finish");
        draft_at(&engine, &nested);
        let in_nested = start(&engine, "start-nested", "finish");
        for id in [&at_root, &in_sub, &in_nested] {
            wait_status(&engine, id, false).await;
        }
        let mut updates = engine.0.updates.subscribe();

        assert!(matches!(
            engine.switch_branch(switch(
                BranchTarget::Session {
                    session_id: at_root.clone()
                },
                "feature",
                false
            )),
            Ok(BranchSwitchOutcome::Switched { .. })
        ));
        let switched =
            std::iter::from_fn(|| updates.try_recv().ok()).find_map(|event| match event.update {
                EngineUpdate::CheckoutSwitched { session_ids } => Some(session_ids),
                _ => None,
            });
        let mut switched = switched.expect("the switch names its Sessions");
        switched.sort();
        let mut expected = vec![at_root, in_sub];
        expected.sort();
        assert_eq!(switched, expected);
        assert_eq!(head(&nested), "nested");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_draft_that_moves_on_during_the_last_probe_switches_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = repository(dir.path());
        let engine = Engine::open(workspace.clone(), Arc::new(Peer), dir.path().join("store"));
        draft_at(&engine, &workspace);
        let request = draft_switch(&engine, "feature", true);
        {
            let engine_in_hook = engine.clone();
            on_stage(&engine, move |stage| {
                if stage == "rechecked" {
                    // The user moves New session on while the branch probe runs.
                    engine_in_hook
                        .0
                        .state
                        .lock()
                        .unwrap()
                        .draft
                        .as_mut()
                        .unwrap()
                        .work_mode_revision = "moved on".into();
                }
            });
        }

        assert_eq!(
            engine.switch_branch(request),
            Ok(BranchSwitchOutcome::Refused {
                message: DRAFT_CHANGED.into()
            })
        );
        assert_eq!(head(&workspace), "main");
        assert!(engine.0.state.lock().unwrap().branch_switches.is_empty());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_interrupted_checkout_refreshes_its_views_and_holds_queued_work() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = repository(dir.path());
        // `feature` adds a file whose smudge filter hangs past the limit.
        git(
            &workspace,
            &[
                "config",
                "filter.slow.smudge",
                if cfg!(windows) {
                    "sleep 3; cat"
                } else {
                    "sleep 30; cat"
                },
            ],
        );
        git(&workspace, &["config", "filter.slow.clean", "cat"]);
        git(&workspace, &["checkout", "-q", "feature"]);
        std::fs::write(workspace.join(".gitattributes"), "big.txt filter=slow\n").unwrap();
        std::fs::write(workspace.join("big.txt"), "feature\n").unwrap();
        git(&workspace, &["add", "-A"]);
        git(&workspace, &["commit", "-qm", "feature"]);
        git(&workspace, &["checkout", "-q", "main"]);
        let engine = Engine::open(workspace.clone(), Arc::new(Peer), dir.path().join("store"));
        *engine.0.branch_checkout_limits.lock().unwrap() =
            Some((Duration::from_secs(1), Duration::from_secs(5)));
        let own = start(&engine, "start-own", "finish");
        let queued = start(&engine, "start-queued", "finish");
        wait_status(&engine, &own, false).await;
        wait_status(&engine, &queued, false).await;
        {
            let (engine_in_hook, queued) = (engine.clone(), queued.clone());
            on_stage(&engine, move |stage| {
                if stage != "rechecked" {
                    return;
                }
                let engine = &engine_in_hook;
                let selection = engine.0.state.lock().unwrap().sessions[&queued]
                    .summary
                    .latest_model_selection
                    .clone();
                let receipt = engine.dispatch(Command::QueueMessage {
                    stopping_turn_id: None,
                    command_id: "queue-during-switch".into(),
                    session_id: queued.clone(),
                    text: "finish".into(),
                    model_selection: selection,
                });
                assert!(receipt.accepted, "{receipt:?}");
            });
        }
        let mut updates = engine.0.updates.subscribe();

        let started = std::time::Instant::now();
        let outcome = engine.switch_branch(switch(
            BranchTarget::Session {
                session_id: own.clone(),
            },
            "feature",
            false,
        ));
        assert!(started.elapsed() < Duration::from_secs(10));
        assert!(
            matches!(outcome, Ok(BranchSwitchOutcome::Interrupted { .. })),
            "{outcome:?}"
        );
        #[cfg(windows)]
        {
            // No graceful stop signal for console-less Git. Wait for the
            // writer to finish naturally before admitting another read.
            assert!(engine.read_workspace_changes(&own).is_err());
            timeout(Duration::from_secs(10), async {
                while !engine.0.state.lock().unwrap().branch_switches.is_empty() {
                    sleep(Duration::from_millis(25)).await;
                }
            })
            .await
            .unwrap();
            assert_eq!(head(&workspace), "feature");
            assert!(engine.read_workspace_changes(&own).is_ok());
        }
        let mut refreshed =
            std::iter::from_fn(|| updates.try_recv().ok()).find_map(|event| match event.update {
                EngineUpdate::CheckoutSwitched { session_ids } => Some(session_ids),
                _ => None,
            });
        if let Some(ids) = refreshed.as_mut() {
            ids.sort();
        }
        let mut both = vec![own.clone(), queued.clone()];
        both.sort();
        assert_eq!(refreshed, Some(both), "Files and Changes are refreshed");

        // The queued message waits for the user, also once every kick has run.
        settle_queue_kicks(&engine);
        sleep(Duration::from_millis(200)).await;
        let state = engine.0.state.lock().unwrap();
        assert!(state.branch_switches.is_empty());
        let session = &state.sessions[&queued];
        assert!(!session.summary.latest_turn_status.is_active());
        assert_eq!(session.summary.queue.entries.len(), 1);
        assert!(session.summary.queue.paused);
        assert_eq!(
            session.summary.queue.pause_reason.as_deref(),
            Some(INTERRUPTED)
        );
    }
}
