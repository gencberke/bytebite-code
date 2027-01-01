//! Where a new Session works in a Git project (GEN-74,
//! `docs/specs/session-worktrees.md`): the draft's workspace choice, a new
//! worktree made on first Send before the provider starts, restart cleanup of
//! a launch Git did not finish, and the worktree removal choice on deletion.
//!
//! Git runs outside the engine lock. A new worktree's Session, Turn and
//! message are saved first with the binding `provisioning`; the Turn's provider
//! start waits here, parked with its admission, until Git has made the
//! worktree and the binding is saved `ready`.
use super::command_decision::{Decision, Refused};
use super::{
    Effect, Engine, PreparedVersion, State, folder_reads::FolderReads, id, now, profile_copy,
};
use bytebite_code_checkpoint::worktrees::{
    self, CreateFailure, Discard, LinkedWorktree, NewWorktree, RepositoryLocation,
};
use bytebite_code_contracts::{
    EngineUpdate, EntityUpdate, SessionDeletionPreview, SessionSummary, SessionWorktree,
    SessionWorktreeState, TurnStatus, WorkspaceChoice, WorktreeDeletionPreview, WorktreeEntry,
    WorktreeList, WorktreeProvenance, WorktreeRemovalOutcome, path_spelling,
};
use bytebite_code_provider::{RuntimeLaunch, TurnRequest};
use std::{
    ops::DerefMut,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::sync::watch;

const UNAVAILABLE: &str = "Worktrees need a Git project and the app's data folder.";
const SHARED: &str = "Another session uses this worktree, so it was kept.";
const OTHER_APP: &str = "the other ByteBite Code app";
/// Startup cleanup of a launch cut off by restart owns the Session until it
/// has said what it left, so nothing that could drop that word or race its
/// Git runs meanwhile.
/// A worktree a launch is still making, or made only in part, is that
/// Session's alone: its cleanup removes it.
const UNFINISHED: &str = "Another session has not finished creating this worktree.";
pub(super) const CLEANING_UP_WORKTREE: &str =
    "This session is still cleaning up its worktree. Try again in a moment.";
/// A removal waits for reads in the worktree to end; one that outlives the
/// wait keeps the worktree (on Windows an open handle would make Git's
/// removal fail part way, leaving some files deleted and the rest kept).
const STILL_READ: &str = "The worktree is still being read, so it was kept.";

/// What the draft's choice resolved to, read before the engine lock.
#[derive(Clone, Debug)]
pub(super) enum LaunchCheckout {
    Existing {
        worktree: LinkedWorktree,
        repository: RepositoryLocation,
        session_workspace: PathBuf,
    },
    New {
        repository: RepositoryLocation,
        base: String,
        base_commit: String,
        prefix_is_branch: bool,
        /// Name tokens whose branch Git does not have and whose folder is
        /// absent.
        free_tokens: Vec<String>,
    },
}

/// Resolves a workspace choice made in `folder`. Blocking: never under the lock.
pub(super) fn resolve_launch(
    folder: &Path,
    choice: &WorkspaceChoice,
    worktree_root: Option<&Path>,
) -> Result<Option<LaunchCheckout>, String> {
    match choice {
        WorkspaceChoice::Checkout => Ok(None),
        WorkspaceChoice::ExistingWorktree { path } => {
            let listing = worktrees::list_worktrees(folder)?;
            // Registered in this repository, its own top folder, and no link.
            let worktree = worktrees::verify_listed(&listing, Path::new(path))?;
            // `join("")` would add a trailing separator, a different workspace path.
            let session_workspace = if listing.repository.subfolder.as_os_str().is_empty() {
                worktree.path.clone()
            } else {
                worktree.path.join(&listing.repository.subfolder)
            };
            if path_spelling::canonical(&session_workspace).ok().as_ref()
                != Some(&session_workspace)
                || !session_workspace.is_dir()
            {
                return Err(format!(
                    "Worktree folder is unavailable: {}",
                    session_workspace.display()
                ));
            }
            Ok(Some(LaunchCheckout::Existing {
                worktree,
                repository: listing.repository,
                session_workspace,
            }))
        }
        WorkspaceChoice::NewWorktree { base } => {
            let repository = worktrees::locate(folder)?;
            let base_commit = worktrees::resolve_base(&repository, base)?;
            // One listing of the names a new branch could collide with, not a
            // Git call per candidate; a folder left on disk is skipped here
            // too, so the lock never waits on the disk.
            let taken = worktrees::worktree_branch_names(&repository.common_dir)?;
            let prefix_is_branch = taken.contains(worktrees::WORKTREE_BRANCH_PREFIX);
            let free_tokens = (0..8)
                .map(|_| id().replace('-', "").chars().take(8).collect::<String>())
                .filter(|token| {
                    let branch = worktrees::worktree_branch_name(token, prefix_is_branch);
                    !taken.contains(&branch)
                        && worktree_root.is_none_or(|root| {
                            let folder = worktrees::worktree_folder(root, &repository, &branch);
                            std::fs::symlink_metadata(folder).is_err()
                        })
                })
                .collect();
            Ok(Some(LaunchCheckout::New {
                repository,
                base: base.clone(),
                base_commit,
                prefix_is_branch,
                free_tokens,
            }))
        }
    }
}

/// Whether a launch resolved before the provider check still holds after it:
/// the base still names the same commit, or the existing worktree is still a
/// registered, plain folder of the repository. Cheaper than resolving again.
/// Blocking: never under the lock.
pub(super) fn still_resolves(launch: &LaunchCheckout) -> bool {
    match launch {
        LaunchCheckout::New {
            repository,
            base,
            base_commit,
            ..
        } => worktrees::resolve_base(repository, base).as_ref() == Ok(base_commit),
        LaunchCheckout::Existing {
            worktree,
            repository,
            session_workspace,
        } => {
            worktrees::verify_worktree(&repository.common_dir, &worktree.path).is_ok()
                && path_spelling::canonical(session_workspace).ok().as_ref()
                    == Some(session_workspace)
                && session_workspace.is_dir()
        }
    }
}

/// A new worktree a launch is making, and the provider start that waits for it.
pub(super) struct WorktreeLaunch {
    turn_id: String,
    stop: Arc<AtomicBool>,
    repository: RepositoryLocation,
    plan: NewWorktree,
    parked: Option<ParkedStart>,
    /// Turns true when the launch's thread has ended, Git and cleanup included.
    ended: watch::Receiver<bool>,
}

impl WorktreeLaunch {
    /// Asks Git to stop; the returned receiver turns true once the launch's
    /// thread has ended, so shutdown can wait for Git to exit.
    pub(super) fn stop_git(&self) -> watch::Receiver<bool> {
        self.stop.store(true, Ordering::Release);
        self.ended.clone()
    }
}

/// Marks a launch's thread ended however it returns.
struct LaunchEnded(watch::Sender<bool>);

impl Drop for LaunchEnded {
    fn drop(&mut self) {
        self.0.send_replace(true);
    }
}

struct ParkedStart {
    launch: Box<RuntimeLaunch>,
    request: TurnRequest,
    prepared: PreparedVersion,
    /// The provider profile's launch changed while Git ran, so this start,
    /// prepared for the old one, must not run.
    profile_changed: bool,
}

impl State {
    /// Whether a Turn of this provider kind waits for its new worktree before
    /// its provider starts. An update waits for it as for any Turn not yet
    /// started, so it never launches on a provider being replaced.
    pub(super) fn parked_launch_of_kind(&self, kind: &str) -> bool {
        self.worktree_launches.iter().any(|(session_id, launch)| {
            launch.parked.is_some()
                && self
                    .sessions
                    .get(session_id)
                    .is_some_and(|session| session.summary.provider == kind)
        })
    }

    /// A profile change reaches a Turn parked for its worktree as it reaches
    /// one waiting for its runtime: it fails instead of starting.
    pub(super) fn invalidate_parked_launches(&mut self, matches: impl Fn(&str) -> bool) {
        for parked in self
            .worktree_launches
            .values_mut()
            .filter_map(|launch| launch.parked.as_mut())
        {
            if matches(&parked.launch.provider_instance) {
                parked.profile_changed = true;
            }
        }
    }
}

/// A reserved new worktree, decided under the lock with the command.
pub(super) struct ProvisionPlan {
    session_id: String,
    repository: RepositoryLocation,
    plan: NewWorktree,
}

/// Where a first message or a retry works.
pub(super) struct LaunchTarget {
    /// The Session's workspace: the project folder, or inside the worktree.
    pub session_workspace: String,
    /// Where the provider check runs before the worktree exists.
    pub admission_workspace: String,
    pub binding: Option<SessionWorktree>,
    pub provision: Option<ProvisionPlan>,
}

fn folder_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// Other Sessions working in this worktree: bound to it or with a folder in it.
/// In a copy used beside its original, a worktree that is not under `root`, the
/// copy's own folder, may be at work in the other app.
fn sharing(state: &State, own: &str, path: &str, root: Option<&Path>) -> Vec<String> {
    let other_app = (state
        .settings
        .contains_key(profile_copy::BESIDE_SETTING_KEY)
        && !root.is_some_and(|root| Path::new(path).starts_with(root)))
    .then(|| OTHER_APP.to_owned());
    state
        .order
        .iter()
        .filter(|id| id.as_str() != own)
        .filter_map(|id| state.sessions.get(id))
        .filter(|session| {
            session
                .summary
                .worktree
                .as_ref()
                .is_some_and(|worktree| worktree.path == path)
                || Path::new(&session.summary.workspace).starts_with(path)
        })
        .map(|session| session.summary.title.clone())
        .chain(other_app)
        .collect()
}

impl Engine {
    /// Where the draft's first message works. `folder` is the draft's folder,
    /// already validated; `session_id` names the Session to be.
    pub(super) fn launch_target(
        &self,
        state: &State,
        reads: &FolderReads,
        folder: &str,
        session_id: &str,
    ) -> Result<LaunchTarget, String> {
        let choice = state
            .draft
            .as_ref()
            .and_then(|draft| draft.workspace_choice.clone())
            .unwrap_or(WorkspaceChoice::Checkout);
        let plain = LaunchTarget {
            session_workspace: folder.into(),
            admission_workspace: folder.into(),
            binding: None,
            provision: None,
        };
        if choice == WorkspaceChoice::Checkout {
            return Ok(plain);
        }
        let draft_folder = state
            .draft
            .as_ref()
            .map(|draft| PathBuf::from(&draft.workspace))
            .unwrap_or_default();
        match reads.launch_checkout(&draft_folder, &choice)? {
            None => Ok(plain),
            Some(LaunchCheckout::Existing {
                worktree,
                repository,
                session_workspace,
            }) => {
                if state.unfinished_worktree(&worktree.path) {
                    return Err(UNFINISHED.into());
                }
                let workspace = session_workspace.to_string_lossy().into_owned();
                state.admit_during_branch_switch(&workspace)?;
                Ok(LaunchTarget {
                    admission_workspace: workspace.clone(),
                    session_workspace: workspace,
                    binding: Some(SessionWorktree {
                        name: folder_name(&worktree.path),
                        path: worktree.path.to_string_lossy().into_owned(),
                        common_dir: repository.common_dir.to_string_lossy().into_owned(),
                        subfolder: repository.subfolder.to_string_lossy().into_owned(),
                        checkout_folder: folder.into(),
                        provenance: WorktreeProvenance::Reused,
                        state: SessionWorktreeState::Ready,
                    }),
                    provision: None,
                })
            }
            Some(LaunchCheckout::New {
                repository,
                base,
                base_commit,
                prefix_is_branch,
                free_tokens,
            }) => {
                let (binding, provision) = self.reserve(
                    state,
                    session_id,
                    folder,
                    repository,
                    base,
                    base_commit,
                    prefix_is_branch,
                    &free_tokens,
                )?;
                Ok(LaunchTarget {
                    session_workspace: Self::bound_workspace(&binding),
                    admission_workspace: folder.into(),
                    binding: Some(binding),
                    provision: Some(provision),
                })
            }
        }
    }

    /// A new worktree that was not created is made again on the next Send
    /// (owner review pending, open question 2), with new names.
    pub(super) fn retry_target(
        &self,
        state: &State,
        reads: &FolderReads,
        summary: &SessionSummary,
    ) -> Result<Option<LaunchTarget>, String> {
        let Some((binding, base)) = Self::not_created(summary) else {
            return Ok(None);
        };
        let choice = WorkspaceChoice::NewWorktree { base };
        let Some(LaunchCheckout::New {
            repository,
            base,
            base_commit,
            prefix_is_branch,
            free_tokens,
        }) = reads.launch_checkout(Path::new(&binding.checkout_folder), &choice)?
        else {
            return Err(UNAVAILABLE.into());
        };
        let (binding, provision) = self.reserve(
            state,
            &summary.id,
            &binding.checkout_folder,
            repository,
            base,
            base_commit,
            prefix_is_branch,
            &free_tokens,
        )?;
        Ok(Some(LaunchTarget {
            session_workspace: Self::bound_workspace(&binding),
            admission_workspace: summary
                .worktree
                .as_ref()
                .map(|worktree| worktree.checkout_folder.clone())
                .unwrap_or_default(),
            binding: Some(binding),
            provision: Some(provision),
        }))
    }

    /// The binding and base of a Session whose new worktree was not created.
    pub(super) fn not_created(summary: &SessionSummary) -> Option<(&SessionWorktree, String)> {
        let binding = summary.worktree.as_ref()?;
        match (&binding.state, &binding.provenance) {
            (SessionWorktreeState::NotCreated, WorktreeProvenance::Created { base, .. }) => {
                Some((binding, base.clone()))
            }
            _ => None,
        }
    }

    fn bound_workspace(binding: &SessionWorktree) -> String {
        let path = Path::new(&binding.path);
        if binding.subfolder.is_empty() {
            binding.path.clone()
        } else {
            path.join(&binding.subfolder).to_string_lossy().into_owned()
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn reserve(
        &self,
        state: &State,
        session_id: &str,
        checkout_folder: &str,
        repository: RepositoryLocation,
        base: String,
        base_commit: String,
        prefix_is_branch: bool,
        free_tokens: &[String],
    ) -> Result<(SessionWorktree, ProvisionPlan), String> {
        let root = self.0.worktree_root.as_deref().ok_or(UNAVAILABLE)?;
        let taken = |branch: &str, folder: &Path| {
            state
                .worktree_launches
                .values()
                .any(|launch| launch.plan.branch == branch || launch.plan.folder == folder)
                || state.sessions.values().any(|session| {
                    session.summary.worktree.as_ref().is_some_and(|worktree| {
                        Path::new(&worktree.path) == folder
                            || matches!(&worktree.provenance,
                            WorktreeProvenance::Created { branch: used, .. } if used == branch)
                    })
                })
        };
        // Tokens free in Git and on disk when read; a folder that appeared
        // since makes `create_worktree` refuse before Git runs.
        let (branch, folder) = free_tokens
            .iter()
            .map(|token| {
                let branch = worktrees::worktree_branch_name(token, prefix_is_branch);
                let folder = worktrees::worktree_folder(root, &repository, &branch);
                (branch, folder)
            })
            .find(|(branch, folder)| !taken(branch, folder))
            .ok_or("Could not find a free name for the worktree. Try again.")?;
        let binding = SessionWorktree {
            name: folder_name(&folder),
            path: folder.to_string_lossy().into_owned(),
            common_dir: repository.common_dir.to_string_lossy().into_owned(),
            subfolder: repository.subfolder.to_string_lossy().into_owned(),
            checkout_folder: checkout_folder.into(),
            provenance: WorktreeProvenance::Created {
                base,
                base_commit: base_commit.clone(),
                branch: branch.clone(),
            },
            state: SessionWorktreeState::Provisioning,
        };
        let plan = ProvisionPlan {
            session_id: session_id.into(),
            repository,
            plan: NewWorktree {
                branch,
                folder,
                base_commit,
            },
        };
        Ok((binding, plan))
    }

    /// After the command committed: make the worktree, then start the parked
    /// Turn. Without an admission to park, the binding cannot become ready.
    pub(super) fn begin_worktree_launch(
        &self,
        state: &mut State,
        plan: ProvisionPlan,
        effect: Effect,
        prepared: Option<PreparedVersion>,
    ) {
        let (
            Effect::Start {
                session_id,
                turn_id,
                launch,
                request,
            },
            Some(prepared),
        ) = (effect, prepared)
        else {
            self.worktree_not_created(state, &plan.session_id, None, None);
            return;
        };
        let stop = Arc::new(AtomicBool::new(false));
        let (ended, ended_receiver) = watch::channel(false);
        state.worktree_launches.insert(
            session_id.clone(),
            WorktreeLaunch {
                turn_id: turn_id.clone(),
                stop: stop.clone(),
                repository: plan.repository.clone(),
                plan: plan.plan.clone(),
                parked: Some(ParkedStart {
                    launch,
                    request,
                    prepared,
                    profile_changed: false,
                }),
                ended: ended_receiver,
            },
        );
        let engine = Arc::downgrade(&self.0);
        // The provider start after Git runs on the engine's async runtime.
        let runtime = tokio::runtime::Handle::try_current().ok();
        let spawned = std::thread::Builder::new()
            .name("worktree-launch".into())
            .spawn(move || {
                let _ended = LaunchEnded(ended);
                let result = worktrees::create_worktree(&plan.repository, &plan.plan, &stop)
                    .and_then(|()| {
                        let subfolder = &plan.repository.subfolder;
                        let workspace = plan.plan.folder.join(subfolder);
                        if subfolder.as_os_str().is_empty() || workspace.is_dir() {
                            Ok(())
                        } else {
                            Err(CreateFailure {
                                message: format!("The base has no folder {}.", subfolder.display()),
                                branch_created: true,
                                git_running: false,
                            })
                        }
                    });
                let _runtime = runtime.as_ref().map(tokio::runtime::Handle::enter);
                if let Some(inner) = engine.upgrade() {
                    Engine(inner).finish_worktree_launch(&session_id, &turn_id, result);
                }
            });
        if let Err(error) = spawned {
            let launch = state.worktree_launches.remove(&plan.session_id);
            drop(launch);
            super::wake_launch_waiters(&self.0);
            self.worktree_not_created(
                state,
                &plan.session_id,
                Some(format!("Could not start Git: {error}")),
                None,
            );
        }
    }

    /// A launch accepted without a provider start: the worktree is not made.
    pub(super) fn abandon_worktree_launch(&self, state: &mut State, plan: ProvisionPlan) {
        self.worktree_not_created(state, &plan.session_id, None, None);
    }

    /// Stop asks a running `git worktree add` to stop; the Turn settles once Git exits.
    pub(super) fn stop_worktree_launch(state: &State, session_id: &str) {
        if let Some(launch) = state.worktree_launches.get(session_id) {
            launch.stop.store(true, Ordering::Release);
        }
    }

    fn finish_worktree_launch(
        &self,
        session_id: &str,
        turn_id: &str,
        result: Result<(), CreateFailure>,
    ) {
        let Ok(mut state) = self.0.lock_state() else {
            return;
        };
        let Some(mut launch) = state
            .worktree_launches
            .remove(session_id)
            .filter(|launch| launch.turn_id == turn_id)
        else {
            return;
        };
        super::wake_launch_waiters(&self.0);
        // Quit only waits for Git to stop; what it left is startup recovery's
        // to clean up, so no removal runs while the app closes.
        if state.closing {
            return;
        }
        let working = state
            .sessions
            .get(session_id)
            .and_then(|session| session.detail.turns.last())
            .is_some_and(|turn| turn.id == turn_id && turn.status == TurnStatus::Working);
        if result.is_ok()
            && working
            && let Some(session) = state.sessions.get(session_id)
        {
            let mut summary = session.summary.clone();
            if let Some(binding) = summary.worktree.as_mut() {
                binding.state = SessionWorktreeState::Ready;
            }
            let workspace = PathBuf::from(&summary.workspace);
            if !self.transition(
                &mut state,
                vec![EntityUpdate::SessionChanged { session: summary }],
                None,
                true,
            ) {
                // The binding was never saved ready: clean up as on failure.
                let left = self.discard_launch(state, &launch, true);
                if let Ok(mut state) = self.0.lock_state()
                    && !state.closing
                {
                    self.worktree_not_created(
                        &mut state,
                        session_id,
                        Some("The session could not be saved.".into()),
                        left,
                    );
                }
                return;
            }
            let ParkedStart {
                mut launch,
                request,
                prepared,
                profile_changed,
            } = launch.parked.take().expect("a launch parks its start");
            if profile_changed {
                if let Some(session) = state.sessions.get(session_id) {
                    let summary = session.summary.clone();
                    self.settle_unstarted_turn(&mut state, session_id, summary, |_| {
                        (
                            Some(super::provider_runtime::PROFILE_CHANGED_WHILE_WAITING.into()),
                            None,
                        )
                    });
                }
                return;
            }
            launch.workspace = workspace;
            self.admit_runtime_turn(
                &mut state,
                session_id.into(),
                turn_id.into(),
                launch,
                request,
                prepared,
            );
            return;
        }
        // Whatever Git got to, only what this launch created is removed; while
        // Git may still write, nothing is, and the folder is named instead.
        let (error, branch_created, running) = match result {
            Ok(()) => (None, true, false),
            Err(failure) => (
                Some(failure.message),
                failure.branch_created,
                failure.git_running,
            ),
        };
        let left = if running {
            drop(state);
            Some(format!(
                "{} may remain; it was left as it is.",
                launch.plan.folder.display()
            ))
        } else {
            self.discard_launch(state, &launch, branch_created)
        };
        let Ok(mut state) = self.0.lock_state() else {
            return;
        };
        if state.closing {
            return;
        }
        self.worktree_not_created(&mut state, session_id, error, left);
    }

    /// Removes what a stopped or failed launch made, with its folder claimed
    /// as a removal so no work or read starts in it, and once the reads
    /// already in it have ended. Takes the state lock and releases it while
    /// Git runs; says what was left.
    fn discard_launch(
        &self,
        mut state: impl DerefMut<Target = State>,
        launch: &WorktreeLaunch,
        branch_created: bool,
    ) -> Option<String> {
        let folder = &launch.plan.folder;
        state.removing_worktrees.push(folder.clone());
        drop(state);
        let left = if self.0.workspace_readers.drain(folder).is_err() {
            Some(format!(
                "{} was left as it is: it was still being read.",
                folder.display()
            ))
        } else {
            match worktrees::discard_created_worktree(
                &launch.repository.common_dir,
                &launch.plan,
                branch_created,
            ) {
                Discard::Cleaned => None,
                Discard::Left(reason) => Some(reason),
            }
        };
        if let Ok(mut state) = self.0.lock_state() {
            state.release_removal(folder);
        }
        left
    }

    /// Settles a launch whose worktree was not made: a stopped Turn as
    /// interrupted, otherwise as failed with Git's reason. The binding becomes
    /// `notCreated`, so the next Send makes it again.
    fn worktree_not_created(
        &self,
        state: &mut State,
        session_id: &str,
        error: Option<String>,
        left: Option<String>,
    ) {
        let Some(session) = state.sessions.get(session_id) else {
            return;
        };
        let mut summary = session.summary.clone();
        if let Some(binding) = summary.worktree.as_mut() {
            binding.state = SessionWorktreeState::NotCreated;
        }
        // The next Send starts a new provider conversation in a new worktree.
        summary.continuation_unavailable_reason = None;
        self.settle_unstarted_turn(state, session_id, summary, |stopped| {
            // A plain sentence for the notice; Git's own words go behind its Details.
            let reason = (!stopped).then(|| {
                if error.is_none() {
                    "The worktree could not be created: Git did not finish."
                } else {
                    "The worktree could not be created."
                }
            });
            let message = match (reason, left) {
                (Some(reason), Some(left)) => Some(format!("{reason} {left}")),
                (reason, left) => reason.map(str::to_owned).or(left),
            };
            let detail = error
                .filter(|_| !stopped)
                .and_then(|error| git_detail(&error));
            (message, detail)
        });
    }

    /// Saves `summary` and settles the Session's active Turn, whose provider
    /// never started: a stopped one as interrupted, otherwise as failed.
    /// `failure` gives the Turn's error and its details, knowing whether the
    /// Turn was stopped.
    fn settle_unstarted_turn(
        &self,
        state: &mut State,
        session_id: &str,
        mut summary: SessionSummary,
        failure: impl FnOnce(bool) -> (Option<String>, Option<String>),
    ) {
        let Some(session) = state.sessions.get(session_id) else {
            return;
        };
        let mut changes = Vec::new();
        if let Some(mut turn) = session
            .detail
            .turns
            .last()
            .filter(|turn| turn.status.is_active())
            .cloned()
        {
            let timestamp = now();
            let stopped = turn.status == TurnStatus::Stopping;
            turn.status = if stopped {
                TurnStatus::Interrupted
            } else {
                TurnStatus::Failed
            };
            (turn.error, turn.failure_detail) = failure(stopped);
            turn.settled_at_ms = Some(timestamp);
            summary.latest_turn_status = turn.status;
            summary.last_activity_at_ms = timestamp;
            summary.queue = bytebite_code_queue::hold_waiting(
                &summary.queue,
                "The previous turn did not complete normally",
            );
            if state.selected_session.as_deref() != Some(session_id) {
                summary.unread = true;
            }
            changes.push(EntityUpdate::TurnChanged {
                session_id: session_id.into(),
                turn,
            });
        }
        changes.insert(0, EntityUpdate::SessionChanged { session: summary });
        self.transition(state, changes, None, true);
        self.publish_control(state, session_id.into(), false);
    }

    /// Startup: a launch the app stopped during is treated as stopped (open
    /// question 4). Its worktree and branch go only when they are exactly what
    /// it reserved; anything else is left and named in the interrupted Turn.
    pub(super) fn reconcile_worktree_launches(&self) {
        let Ok(mut state) = self.0.lock_state() else {
            return;
        };
        let pending: Vec<(String, SessionWorktree)> = state
            .sessions
            .values()
            .filter_map(|session| {
                let binding = session.summary.worktree.as_ref()?;
                (binding.state == SessionWorktreeState::Provisioning)
                    .then(|| (session.summary.id.clone(), (**binding).clone()))
            })
            .collect();
        if pending.is_empty() {
            return;
        }
        // Claimed before the engine takes any command: a message sent while
        // Git cleans up is refused with that reason, not a misleading one.
        state
            .recovering_worktrees
            .extend(pending.iter().map(|(session_id, _)| session_id.clone()));
        // Nothing starts in a folder cleanup may remove.
        let claimed: Vec<_> = pending
            .iter()
            .map(|(_, binding)| PathBuf::from(&binding.path))
            .collect();
        state.removing_worktrees.extend(claimed.iter().cloned());
        let engine = Arc::downgrade(&self.0);
        let readers = self.0.workspace_readers.clone();
        let spawned = std::thread::Builder::new()
            .name("worktree-recovery".into())
            .spawn(move || {
                for (session_id, binding) in pending {
                    // A read that began before the claim ends first: Git
                    // never removes a folder something still has open.
                    let left = if readers.drain(Path::new(&binding.path)).is_err() {
                        Some(format!(
                            "{} was left as it is: it was still being read.",
                            binding.path
                        ))
                    } else {
                        match Self::discard_binding(&binding) {
                            Some(Discard::Left(reason)) => Some(reason),
                            _ => None,
                        }
                    };
                    let Some(inner) = engine.upgrade() else {
                        return;
                    };
                    let engine = Engine(inner);
                    let Ok(mut state) = engine.0.lock_state() else {
                        return;
                    };
                    state.recovering_worktrees.remove(&session_id);
                    state.release_removal(Path::new(&binding.path));
                    if state.closing {
                        return;
                    }
                    let Some(session) = state.sessions.get(&session_id) else {
                        continue;
                    };
                    let mut summary = session.summary.clone();
                    if let Some(worktree) = summary.worktree.as_mut() {
                        worktree.state = SessionWorktreeState::NotCreated;
                    }
                    // As after any launch that made no worktree: the next Send
                    // starts a new provider conversation in a new worktree, so
                    // nothing tells the composer the Session cannot go on.
                    summary.continuation_unavailable_reason = None;
                    // At startup the latest Turn is not loaded yet; read it from the store.
                    let latest = session.detail.turns.last().cloned().or_else(|| {
                        state.store.as_ref().and_then(|store| {
                            super::history_canonical::action_turn(
                                &store.connection,
                                &session.summary,
                            )
                            .ok()
                        })
                    });
                    let mut changes = vec![EntityUpdate::SessionChanged { session: summary }];
                    if let Some(left) = left
                        && let Some(mut turn) = latest
                    {
                        turn.error = Some(match turn.error.take() {
                            Some(error) => format!("{error} {left}"),
                            None => left,
                        });
                        changes.push(EntityUpdate::TurnChanged {
                            session_id: session_id.clone(),
                            turn,
                        });
                    }
                    engine.transition(&mut state, changes, None, true);
                }
            });
        if spawned.is_err() {
            state.recovering_worktrees.clear();
            for path in claimed {
                state.release_removal(&path);
            }
        }
    }

    fn discard_binding(binding: &SessionWorktree) -> Option<Discard> {
        let WorktreeProvenance::Created {
            branch,
            base_commit,
            ..
        } = &binding.provenance
        else {
            return None;
        };
        // The recorded repository is asked directly, so a Project folder gone
        // too still finds the launch's branch.
        let common_dir = match worktrees::confirm_common_dir(Path::new(&binding.common_dir)) {
            Ok(common_dir) => common_dir,
            // Without the repository nothing is removed; a folder left is named.
            Err(error) => {
                return std::fs::symlink_metadata(&binding.path).is_ok().then(|| {
                    Discard::Left(format!("{} was left as it is: {error}", binding.path))
                });
            }
        };
        // The branch was free in Git when it was reserved, so a branch of
        // this name still at the base commit is the launch's own. Files
        // written in the folder since Quit keep it.
        Some(worktrees::discard_leftover_worktree(
            &common_dir,
            &NewWorktree {
                branch: branch.clone(),
                folder: PathBuf::from(&binding.path),
                base_commit: base_commit.clone(),
            },
        ))
    }

    /// The draft repository's linked worktrees for the workspace picker.
    pub fn read_worktrees(&self) -> Result<WorktreeList, String> {
        let folder = {
            let state = self.0.lock_state()?;
            state
                .draft
                .as_ref()
                .map(|draft| draft.workspace.clone())
                .unwrap_or_default()
        };
        if folder.is_empty() {
            return Ok(WorktreeList {
                worktrees: Vec::new(),
                checkout_branch: None,
                unavailable: Some(super::branches::NO_WORKSPACE.into()),
            });
        }
        let list = match worktrees::list_worktrees(Path::new(&folder)) {
            Ok(listing) => WorktreeList {
                worktrees: listing
                    .worktrees
                    .into_iter()
                    .filter(|worktree| !worktree.missing)
                    .map(|worktree| WorktreeEntry {
                        name: folder_name(&worktree.path),
                        path: worktree.path.to_string_lossy().into_owned(),
                        branch: worktree.branch,
                        commit: worktree.head.chars().take(7).collect(),
                        locked: worktree.locked,
                    })
                    .collect(),
                checkout_branch: listing.checkout_branch,
                unavailable: None,
            },
            Err(reason) => WorktreeList {
                worktrees: Vec::new(),
                checkout_branch: None,
                unavailable: Some(reason),
            },
        };
        let state = self.0.lock_state()?;
        if state.draft.as_ref().map(|draft| draft.workspace.as_str()) != Some(folder.as_str()) {
            return Err("New session changed while its worktrees were read. Try again.".into());
        }
        let mut list = list;
        list.worktrees
            .retain(|worktree| !state.unfinished_worktree(Path::new(&worktree.path)));
        Ok(list)
    }

    /// Records the draft's workspace choice; an existing worktree must be one
    /// of this repository's (read before the lock).
    pub(super) fn choose_draft_workspace(
        &self,
        state: &State,
        reads: &FolderReads,
        choice: WorkspaceChoice,
        expected_draft_revision: &str,
    ) -> Result<Decision, Refused> {
        let mut draft = state.draft.clone().ok_or("New session has no draft")?;
        if draft.work_mode_revision != expected_draft_revision {
            return Err(
                "New session changed before the workspace was chosen. Choose it again.".into(),
            );
        }
        if choice != WorkspaceChoice::Checkout
            && let Some(reason) = &draft.worktrees_unavailable
        {
            return Err(reason.clone().into());
        }
        let project_checkout = || reads.checkout(&draft.workspace);
        match &choice {
            WorkspaceChoice::Checkout => {
                draft.workspace_choice = None;
                draft.launch_workspace = None;
                draft.checkout = project_checkout().or(draft.checkout.take());
            }
            WorkspaceChoice::NewWorktree { base } => {
                if draft.checkout.is_none() || base.is_empty() || self.0.worktree_root.is_none() {
                    return Err(UNAVAILABLE.into());
                }
                draft.workspace_choice = Some(choice.clone());
                draft.launch_workspace = None;
            }
            WorkspaceChoice::ExistingWorktree { .. } => {
                match reads.launch_checkout(Path::new(&draft.workspace), &choice)? {
                    Some(LaunchCheckout::Existing { worktree, .. })
                        if state.unfinished_worktree(&worktree.path) =>
                    {
                        return Err(UNFINISHED.into());
                    }
                    Some(LaunchCheckout::Existing {
                        session_workspace, ..
                    }) => {
                        draft.launch_workspace =
                            Some(session_workspace.to_string_lossy().into_owned());
                    }
                    _ => return Err(UNAVAILABLE.into()),
                }
                // The draft's checkout stays the project's: Current checkout's
                // branches belong to it, not to the chosen worktree.
                draft.workspace_choice = Some(choice.clone());
            }
        }
        draft.work_mode_revision = id();
        Ok(Decision {
            changes: vec![EntityUpdate::DraftChanged { draft: Some(draft) }],
            ..Default::default()
        })
    }

    /// What deleting a Session would affect beyond its history.
    pub fn preview_session_deletion(
        &self,
        session_id: String,
    ) -> Result<SessionDeletionPreview, String> {
        let (binding, shared_with) = {
            let state = self.0.lock_state()?;
            let session = state.sessions.get(&session_id).ok_or("Session not found")?;
            let binding = session.summary.worktree.as_deref().cloned();
            let shared = binding
                .as_ref()
                .map(|binding| {
                    let root = self.0.worktree_root.as_deref();
                    sharing(&state, &session_id, &binding.path, root)
                })
                .unwrap_or_default();
            (binding, shared)
        };
        let Some(binding) = binding.filter(|binding| {
            binding.state == SessionWorktreeState::Ready
                || matches!(binding.provenance, WorktreeProvenance::Reused)
        }) else {
            return Ok(SessionDeletionPreview {
                session_id,
                worktree: None,
            });
        };
        let path = PathBuf::from(&binding.path);
        let mut preview = WorktreeDeletionPreview {
            path: binding.path.clone(),
            name: binding.name.clone(),
            branch: None,
            shared_with,
            changed: 0,
            untracked: 0,
            locked: false,
            missing: false,
            unreadable: None,
        };
        let common_dir = Path::new(&binding.common_dir);
        match worktrees::verify_worktree(common_dir, &path) {
            Ok(worktree) => {
                preview.branch = worktree.branch;
                preview.locked = worktree.locked;
                if preview.shared_with.is_empty() {
                    match worktrees::worktree_dirt(&path) {
                        Ok(dirt) => {
                            preview.changed = dirt.changed;
                            preview.untracked = dirt.untracked;
                        }
                        Err(reason) => preview.unreadable = Some(reason),
                    }
                }
            }
            // Removal can only prune a folder that is gone while Git still
            // registers it. A folder no longer registered, or replaced (by a
            // link or anything else), is never removed, so none is offered.
            Err(_) => {
                // Asked of the repository itself: the Session's checkout
                // folder may be gone too.
                let gone = std::fs::symlink_metadata(&path)
                    .is_err()
                    .then(|| worktrees::registered_worktree(common_dir, &path).ok())
                    .flatten()
                    .flatten();
                let Some(gone) = gone else {
                    return Ok(SessionDeletionPreview {
                        session_id,
                        worktree: None,
                    });
                };
                preview.missing = true;
                preview.branch = gone.branch;
                preview.locked = gone.locked;
            }
        }
        Ok(SessionDeletionPreview {
            session_id,
            worktree: Some(preview),
        })
    }

    /// After a deletion committed with removal chosen: remove the worktree
    /// unless another Session or a branch switch uses it now.
    pub(super) fn remove_deleted_worktree(
        &self,
        state: &mut State,
        session_id: &str,
        binding: SessionWorktree,
    ) {
        let outcome = |removed: bool, message: Option<String>| WorktreeRemovalOutcome {
            session_id: session_id.into(),
            name: binding.name.clone(),
            path: binding.path.clone(),
            removed,
            message,
        };
        if binding.state == SessionWorktreeState::Provisioning
            || (binding.state == SessionWorktreeState::NotCreated
                && matches!(binding.provenance, WorktreeProvenance::Created { .. }))
        {
            return;
        }
        let root = self.0.worktree_root.as_deref();
        if !sharing(state, session_id, &binding.path, root).is_empty() {
            self.publish_projection(
                state,
                EngineUpdate::WorktreeRemoval {
                    outcome: outcome(false, Some(SHARED.into())),
                },
            );
            return;
        }
        if state.branch_switches.iter().any(|root| {
            Path::new(&binding.path).starts_with(root) || root.starts_with(&binding.path)
        }) {
            self.publish_projection(
                state,
                EngineUpdate::WorktreeRemoval {
                    outcome: outcome(
                        false,
                        Some("A branch switch is changing this worktree, so it was kept.".into()),
                    ),
                },
            );
            return;
        }
        let engine = Arc::downgrade(&self.0);
        let readers = self.0.workspace_readers.clone();
        let session_id = session_id.to_string();
        let claimed = PathBuf::from(&binding.path);
        let release = claimed.clone();
        // From here no work or read starts in the worktree, nor a read of a
        // folder holding it; one begun before is waited for below.
        state.removing_worktrees.push(claimed.clone());
        let spawned = std::thread::Builder::new()
            .name("worktree-removal".into())
            .spawn(move || {
                let result = match readers.drain(&claimed) {
                    Ok(()) => worktrees::remove_worktree(
                        Path::new(&binding.common_dir),
                        Path::new(&binding.path),
                    )
                    .map(drop),
                    Err(_) => Err(STILL_READ.to_owned()),
                };
                let Some(inner) = engine.upgrade() else {
                    return;
                };
                let engine = Engine(inner);
                let Ok(mut state) = engine.0.lock_state() else {
                    return;
                };
                state.release_removal(&claimed);
                let outcome = WorktreeRemovalOutcome {
                    session_id,
                    name: binding.name.clone(),
                    path: binding.path.clone(),
                    removed: result.is_ok(),
                    message: result.err(),
                };
                engine.publish_projection(&mut state, EngineUpdate::WorktreeRemoval { outcome });
            });
        if spawned.is_err() {
            state.release_removal(&release);
        }
    }
}

impl State {
    /// Ends one removal claim on `path`; another claim on it stays.
    fn release_removal(&mut self, path: &Path) {
        if let Some(index) = self.removing_worktrees.iter().position(|held| held == path) {
            self.removing_worktrees.remove(index);
        }
    }

    /// Whether `path` is the folder of a worktree a launch is making, or of
    /// a binding not ready yet, which only that launch's cleanup may touch.
    fn unfinished_worktree(&self, path: &Path) -> bool {
        self.worktree_launches
            .values()
            .any(|launch| launch.plan.folder == path)
            || self.sessions.values().any(|session| {
                session.summary.worktree.as_ref().is_some_and(|worktree| {
                    worktree.state != SessionWorktreeState::Ready
                        && Path::new(&worktree.path) == path
                })
            })
    }

    /// The folder whose checkout the draft's branch label and picker act on:
    /// the project's, whatever worktree is chosen (the menu's branch list
    /// belongs to Current checkout).
    pub(super) fn draft_checkout_folder(&self) -> Option<String> {
        self.draft.as_ref().map(|draft| draft.workspace.clone())
    }
}

/// Git's message as a Turn's failure detail: on one line and within the detail's size limit.
fn git_detail(error: &str) -> Option<String> {
    let line = error
        .split(char::is_control)
        .filter(|part| !part.trim().is_empty())
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(" ");
    let mut end = line
        .len()
        .min(bytebite_code_provider::protocol::MAX_FAILURE_DETAIL_BYTES);
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    let detail = line[..end].trim_end();
    (!detail.is_empty()).then(|| detail.to_owned())
}

#[cfg(test)]
mod removal_tests {
    use super::*;
    use async_trait::async_trait;
    use bytebite_code_provider::{
        Provider, ProviderDescriptor, ProviderRuntime, protocol::ProviderEvent,
    };
    use tokio::time::{Duration, sleep, timeout};

    /// Runs no Turn: removal needs none.
    struct IdlePeer;

    #[async_trait]
    impl Provider for IdlePeer {
        fn for_turn(&self) -> Arc<dyn Provider> {
            Arc::new(Self)
        }

        fn descriptor(&self) -> ProviderDescriptor {
            ProviderDescriptor {
                name: "Peer".into(),
                requires_setup: true,
                runtime_mode: "test".into(),
                capabilities: Default::default(),
            }
        }

        async fn open_runtime(
            &self,
            _: RuntimeLaunch,
            _: &tokio::sync::mpsc::UnboundedSender<ProviderEvent>,
        ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
            Err("no Turn runs here".into())
        }
    }

    fn git(directory: &Path, args: &[&str]) {
        let status = std::process::Command::new("git")
            .current_dir(directory)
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
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }

    /// On Windows a read's open handle makes Git's removal fail part way, so
    /// a removal waits for reads already in the worktree, and no new one, in
    /// it or in a folder holding it, starts until the removal has reported.
    #[tokio::test]
    async fn a_removal_waits_for_reads_in_the_worktree_and_admits_none_meanwhile() {
        let directory = tempfile::tempdir().unwrap();
        let root = path_spelling::canonical(directory.path()).unwrap();
        let repo = root.join("ledger");
        std::fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "--quiet", "--initial-branch=main"]);
        std::fs::write(repo.join("file.txt"), "base\n").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "--quiet", "-m", "base"]);
        let linked = root.join("ledger-side");
        git(
            &repo,
            &[
                "worktree",
                "add",
                "--quiet",
                "-b",
                "side",
                linked.to_str().unwrap(),
            ],
        );
        let repository = worktrees::locate(&repo).unwrap();
        let engine = Engine::open(repo.clone(), Arc::new(IdlePeer), root.join("store"));
        let mut events = engine.subscribe().events;
        let inside = linked.to_string_lossy().into_owned();
        let read = engine.begin_workspace_read(&inside).unwrap();
        let binding = SessionWorktree {
            name: folder_name(&linked),
            path: inside.clone(),
            common_dir: repository.common_dir.to_string_lossy().into_owned(),
            subfolder: String::new(),
            checkout_folder: repo.to_string_lossy().into_owned(),
            provenance: WorktreeProvenance::Reused,
            state: SessionWorktreeState::Ready,
        };
        {
            let mut state = engine.0.lock_state().unwrap();
            engine.remove_deleted_worktree(&mut state, "deleted", binding);
        }
        for refused in [linked.join("sub"), root.clone()] {
            assert_eq!(
                engine
                    .begin_workspace_read(&refused.to_string_lossy())
                    .err()
                    .as_deref(),
                Some(crate::branches::REMOVING_WORKTREE),
                "{}",
                refused.display()
            );
        }
        // A folder beside the worktree is read as before.
        drop(
            engine
                .begin_workspace_read(&repo.to_string_lossy())
                .unwrap(),
        );
        sleep(Duration::from_millis(500)).await;
        assert!(
            linked.join("file.txt").exists(),
            "Git waits for the read in the worktree"
        );
        drop(read);
        let outcome = timeout(Duration::from_secs(10), async {
            loop {
                if let Ok(event) = events.recv().await
                    && let EngineUpdate::WorktreeRemoval { outcome } = event.update
                {
                    return outcome;
                }
            }
        })
        .await
        .unwrap();
        assert!(outcome.removed, "{outcome:?}");
        assert!(!linked.exists());
        engine.begin_workspace_read(&inside).unwrap();
        engine.shutdown().await;
    }
}
