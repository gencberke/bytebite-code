//! Checkpoint windows are ordered under the engine lock. Git work runs on bounded workers.
use super::{Engine, Inner, State, history_canonical};
use bytebite_code_checkpoint::{
    CheckpointError, GitRepository, TurnCheckpoint, TurnCheckpointBudget, TurnCheckpointStore,
    compare_turn_checkpoints_with_budget,
};
use bytebite_code_contracts::{
    EntityUpdate, TurnChanges, TurnChangesKind, TurnChangesUnavailableReason as Reason,
};
use bytebite_code_provider::RuntimeGeneration;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Weak},
    time::{Duration, Instant},
};

const BEFORE_LIMIT: Duration = Duration::from_secs(2);
const AFTER_LIMIT: Duration = Duration::from_secs(8);

pub(super) fn unavailable(reason: Reason) -> TurnChanges {
    TurnChanges::Unavailable { reason }
}

pub(super) fn lost_boundary(changes: Option<TurnChanges>) -> Option<TurnChanges> {
    match changes {
        Some(TurnChanges::Ambiguous | TurnChanges::Measured { .. }) => changes,
        _ => Some(unavailable(Reason::LostBoundary)),
    }
}

#[derive(Default)]
pub(super) struct TurnChangesState {
    windows: HashMap<String, Window>,
    roots: HashMap<PathBuf, PathBuf>,
}

struct Window {
    session: String,
    workspace: PathBuf,
    root: Option<PathBuf>,
    discovering: bool,
    start: Instant,
    end: Option<Instant>,
    generation: RuntimeGeneration,
    terminal: bool,
    outcome: Option<TurnChanges>,
    before: Option<(GitRepository, TurnCheckpoint)>,
    attempt: Option<Attempt>,
}

struct Attempt {
    id: String,
    budget: TurnCheckpointBudget,
    wake_before: Option<Arc<tokio::sync::Notify>>,
}

impl Attempt {
    fn cancel(self) {
        self.budget.cancel();
        if let Some(wake) = self.wake_before {
            wake.notify_one();
        }
    }
}

impl Window {
    fn discard_capture(&mut self) {
        self.discovering = false;
        if let Some(attempt) = self.attempt.take() {
            attempt.cancel();
        }
        // Dropping an endpoint may remove scratch files. Keep cleanup off the lock.
        if let Some(before) = self.before.take() {
            tokio::task::spawn_blocking(move || drop(before));
        }
    }

    fn seal(&mut self) {
        self.end.get_or_insert_with(Instant::now);
    }

    fn invalidate(&mut self, outcome: TurnChanges) {
        self.outcome = Some(outcome);
        // Discovery still needs to identify aliases, even when measurement is lost.
        if !self.discovering {
            self.discard_capture();
        }
        if self.terminal {
            self.seal();
        }
    }
}

impl TurnChangesState {
    /// One continuous writer. Retain its overlap window through the new
    /// prompt, but never compare a baseline from before the previous one.
    pub(super) fn advance_steer(&mut self, previous: &str, next: &str) {
        if let Some(mut window) = self.windows.remove(previous) {
            window.discard_capture();
            if window.outcome != Some(TurnChanges::Ambiguous) {
                window.outcome = Some(unavailable(Reason::MissingBaseline));
            }
            self.windows.insert(next.into(), window);
        }
    }

    pub(super) fn bind_generation(&mut self, turn: &str, generation: RuntimeGeneration) {
        if let Some(window) = self.windows.get_mut(turn) {
            window.generation = generation;
        }
    }

    pub(super) fn interrupt_before(&mut self, turn: &str) {
        if let Some(window) = self.windows.get_mut(turn)
            && window
                .attempt
                .as_ref()
                .is_some_and(|attempt| attempt.wake_before.is_some())
        {
            window.discard_capture();
        }
    }

    pub(super) fn abandon_session_captures(&mut self, session: &str) {
        for window in self
            .windows
            .values_mut()
            .filter(|window| window.session == session)
        {
            window.discard_capture();
            if window.terminal {
                window.seal();
            }
        }
    }

    pub(super) fn cancel_session(&mut self, session: &str) {
        self.windows.retain(|_, window| {
            if window.session == session {
                window.discard_capture();
                false
            } else {
                true
            }
        });
    }

    pub(super) fn forget_workspace(&mut self, workspace: &Path) {
        self.roots.remove(workspace);
    }

    pub(super) fn cancel_all(&mut self) {
        for window in self.windows.values_mut() {
            window.discard_capture();
        }
        self.windows.clear();
        self.roots.clear();
    }

    fn prune(&mut self, continuations: &[(PathBuf, Instant)]) {
        let mut horizons = HashMap::new();
        let mut discovering = None;
        for window in self.windows.values().filter(|window| window.end.is_none()) {
            advance_horizon(&mut horizons, &window.workspace, window.start);
            if let Some(root) = window.root.as_deref() {
                advance_horizon(&mut horizons, root, window.start);
            }
            if window.discovering {
                // A pending discovery can still identify another workspace's root.
                discovering = Some(
                    discovering.map_or(window.start, |start: Instant| start.min(window.start)),
                );
            }
        }
        for (workspace, since) in continuations {
            advance_horizon(&mut horizons, workspace, *since);
            if let Some(root) = self.roots.get(workspace) {
                advance_horizon(&mut horizons, root, *since);
            }
        }
        self.windows.retain(|_, window| {
            window.end.is_none_or(|end| {
                window.attempt.is_some()
                    || discovering.is_some_and(|start| start < end)
                    || horizons
                        .get(window.workspace.as_path())
                        .is_some_and(|start| *start < end)
                    || window
                        .root
                        .as_deref()
                        .and_then(|root| horizons.get(root))
                        .is_some_and(|start| *start < end)
            })
        });
    }
}

fn advance_horizon(horizons: &mut HashMap<PathBuf, Instant>, key: &Path, since: Instant) {
    horizons
        .entry(key.to_owned())
        .and_modify(|earliest| *earliest = (*earliest).min(since))
        .or_insert(since);
}

fn same_workspace(a: &Path, a_root: Option<&Path>, b: &Path, b_root: Option<&Path>) -> bool {
    if a == b || a_root.is_some_and(|root| root == b || Some(root) == b_root) || b_root == Some(a) {
        return true;
    }
    // Without a Git root (discovery pending, failed or non-Git) the shared tree
    // is unknown. Workspaces are canonical, so a folder containing or contained
    // by the other side's workspace or root can write into it.
    if a_root.is_some() && b_root.is_some() {
        return false;
    }
    let nested = |x: &Path, y: &Path| x.starts_with(y) || y.starts_with(x);
    [Some(a), a_root].into_iter().flatten().any(|x| {
        [Some(b), b_root]
            .into_iter()
            .flatten()
            .any(|y| nested(x, y))
    })
}

fn has_background_writer(state: &State, workspace: &Path, root: Option<&Path>) -> bool {
    state.runtimes().any(|(id, runtime)| {
        runtime
            .attachment
            .as_ref()
            .is_some_and(|attachment| attachment.live_tasks > 0)
            && state.sessions.get(id).is_some_and(|session| {
                let other = Path::new(&session.summary.workspace);
                same_workspace(
                    workspace,
                    root,
                    other,
                    state.turn_changes.roots.get(other).map(PathBuf::as_path),
                )
            })
    })
}

fn capture_reason(error: CheckpointError) -> Reason {
    match error {
        CheckpointError::Unsupported(_) => Reason::UnsupportedWorkspace,
        _ => Reason::CaptureFailed,
    }
}

/// Opens the store beside the history store. Without one every Turn keeps the
/// reason: a platform without Turn checkpoints is an unsupported workspace,
/// not a failed capture.
pub(super) fn open_checkpoint_store(
    directory: Option<&Path>,
) -> Result<TurnCheckpointStore, Reason> {
    TurnCheckpointStore::open(directory.ok_or(Reason::CaptureFailed)?).map_err(capture_reason)
}

impl Engine {
    pub(super) fn register_turn_changes(
        &self,
        state: &mut State,
        session: &str,
        turn: &str,
        generation: RuntimeGeneration,
        workspace: PathBuf,
        autonomous_start: Option<Instant>,
    ) {
        let root = state.turn_changes.roots.get(&workspace).cloned();
        let background = has_background_writer(state, &workspace, root.as_deref());
        let outcome = if background {
            Some(unavailable(Reason::BackgroundWork))
        } else {
            autonomous_start.map(|_| unavailable(Reason::MissingBaseline))
        };
        state.turn_changes.windows.insert(
            turn.into(),
            Window {
                session: session.into(),
                root,
                discovering: autonomous_start.is_none(),
                workspace,
                start: autonomous_start.unwrap_or_else(Instant::now),
                end: None,
                generation,
                terminal: false,
                outcome: outcome.clone(),
                before: None,
                attempt: None,
            },
        );
        self.detect_turn_overlap(state, turn);
        if autonomous_start.is_some()
            && let Some(outcome) = outcome
            && state.turn_changes.windows[turn].outcome != Some(TurnChanges::Ambiguous)
        {
            self.save_turn_changes(state, session, turn, outcome);
        }
    }

    pub(super) fn note_leading_continuation(
        &self,
        state: &mut State,
        session: &str,
        turn: &str,
        observed_at: Instant,
    ) {
        let Some(window) = state.turn_changes.windows.get_mut(turn) else {
            return;
        };
        window.start = window.start.min(observed_at);
        if window.outcome.is_none() {
            window.invalidate(unavailable(Reason::MissingBaseline));
        }
        self.detect_turn_overlap(state, turn);
        if state.turn_changes.windows[turn].outcome == Some(unavailable(Reason::MissingBaseline)) {
            self.save_turn_changes(state, session, turn, unavailable(Reason::MissingBaseline));
        }
    }

    fn detect_turn_overlap(&self, state: &mut State, turn: &str) {
        let current = &state.turn_changes.windows[turn];
        let mut overlap: Vec<_> = state
            .turn_changes
            .windows
            .iter()
            .filter(|(id, window)| {
                id.as_str() != turn
                    && same_workspace(
                        &window.workspace,
                        window.root.as_deref(),
                        &current.workspace,
                        current.root.as_deref(),
                    )
                    && window.end.is_none_or(|end| end > current.start)
                    && current.end.is_none_or(|end| end > window.start)
            })
            .map(|(id, _)| id.clone())
            .collect();
        if overlap.is_empty() {
            return;
        }
        overlap.push(turn.into());
        let mut updates = Vec::new();
        for id in overlap {
            let window = state
                .turn_changes
                .windows
                .get_mut(&id)
                .expect("registered window");
            if window.outcome != Some(TurnChanges::Ambiguous) {
                window.invalidate(TurnChanges::Ambiguous);
                updates.push((window.session.clone(), id));
            }
        }
        let mut changes = Vec::new();
        for (session, turn) in updates {
            match turn_update(state, &session, &turn, TurnChanges::Ambiguous) {
                Ok(Some(update)) => changes.push(update),
                Ok(None) => {}
                Err(error) => return self.fail_storage_read(state, &error),
            }
        }
        if !changes.is_empty() {
            self.transition(state, changes, None, true);
        }
    }

    pub(super) async fn capture_turn_before(
        weak: &Weak<Inner>,
        session: &str,
        turn: &str,
        generation: RuntimeGeneration,
    ) {
        let Some(engine) = weak.upgrade().map(Self) else {
            return;
        };
        let store = engine.0.turn_checkpoint_store.clone();
        let deadline = tokio::time::Instant::now() + BEFORE_LIMIT;
        let budget = TurnCheckpointBudget::new(Instant::now() + BEFORE_LIMIT);
        let wake = Arc::new(tokio::sync::Notify::new());
        let (workspace, attempt, store) = {
            let Ok(mut state) = engine.0.lock_state() else {
                return;
            };
            if state.closing
                || state.runtime(session).is_none_or(|runtime| {
                    runtime.generation != generation
                        || runtime
                            .turn
                            .as_ref()
                            .is_none_or(|current| current.id != turn)
                })
            {
                return;
            }
            let stopping = state
                .sessions
                .get(session)
                .and_then(|session| session.detail.turns.last())
                .is_some_and(|turn| turn.status == bytebite_code_contracts::TurnStatus::Stopping);
            let Some(window) = state.turn_changes.windows.get_mut(turn) else {
                return;
            };
            if window.session != session || window.terminal {
                return;
            }
            // A queued follow-up can reuse its predecessor's generation.
            window.generation = generation;
            // With the measurement already lost, only the root is wanted, to
            // tell which windows share a worktree. When it is known too, there
            // is no Git to wait for.
            if stopping || (window.outcome.is_some() && window.root.is_some()) {
                window.discovering = false;
                return;
            }
            let store = match store {
                Ok(store) => store,
                Err(reason) => {
                    window.discovering = false;
                    window.outcome.get_or_insert_with(|| unavailable(reason));
                    return;
                }
            };
            let attempt = super::id();
            window.attempt = Some(Attempt {
                id: attempt.clone(),
                budget: budget.clone(),
                wake_before: Some(wake.clone()),
            });
            (window.workspace.clone(), attempt, store)
        };
        drop(engine);
        let worker_budget = budget.clone();
        let worker_scope = (weak.clone(), turn.to_owned(), attempt.clone());
        let mut worker = tokio::task::spawn_blocking(move || {
            let (weak, turn, attempt) = worker_scope;
            // Waited for before the read is registered, which a branch switch
            // waits for, and kept from discovery to the end of the capture.
            let _worker = worker_budget.prompt_worker().map_err(capture_reason)?;
            let _read = weak
                .upgrade()
                .map(Self)
                .ok_or(Reason::CaptureFailed)?
                .begin_workspace_read(workspace.to_str().ok_or(Reason::CaptureFailed)?)
                .map_err(|_| Reason::BranchSwitch)?;
            let repo = GitRepository::discover_for_turn(&workspace, &worker_budget)
                .map_err(capture_reason)?
                .ok_or(Reason::NonGit)?;
            {
                let engine = weak.upgrade().map(Self).ok_or(Reason::CaptureFailed)?;
                let mut state = engine.0.lock_state().map_err(|_| Reason::CaptureFailed)?;
                if state.closing {
                    return Err(Reason::CaptureFailed);
                }
                let window = state
                    .turn_changes
                    .windows
                    .get_mut(&turn)
                    .filter(|window| before_attempt(window, generation, &attempt))
                    .ok_or(Reason::CaptureFailed)?;
                let root = repo.root();
                window.root = Some(root.to_owned());
                window.discovering = false;
                state
                    .turn_changes
                    .roots
                    .insert(workspace.clone(), root.to_owned());

                // Publish the physical identity before capture, which can fail or time out.
                let mut confirmed = vec![turn.clone()];
                for (id, window) in &mut state.turn_changes.windows {
                    if window.workspace == workspace && window.root.is_none() {
                        window.root = Some(root.to_owned());
                        confirmed.push(id.clone());
                    }
                }
                for id in confirmed {
                    engine.detect_turn_overlap(&mut state, &id);
                }
                if has_background_writer(&state, &workspace, Some(root)) {
                    let window = state
                        .turn_changes
                        .windows
                        .get_mut(&turn)
                        .expect("registered window");
                    if window.outcome != Some(TurnChanges::Ambiguous) {
                        window.invalidate(unavailable(Reason::BackgroundWork));
                    }
                }
                if state.turn_changes.windows[&turn].outcome.is_some() {
                    return Err(Reason::CaptureFailed);
                }
            }
            let checkpoint = store
                .capture(&repo, &worker_budget)
                .map_err(capture_reason)?;
            Ok((repo, checkpoint))
        });
        let result = tokio::select! {
            biased;
            _ = wake.notified() => {
                worker.abort();
                return;
            }
            result = tokio::time::timeout_at(deadline, &mut worker) => match result {
                Ok(Ok(result)) => result,
                _ => {
                    budget.cancel();
                    worker.abort();
                    Err(Reason::CaptureFailed)
                }
            }
        };
        let Some(engine) = weak.upgrade().map(Self) else {
            return;
        };
        let Ok(mut state) = engine.0.lock_state() else {
            return;
        };
        let Some(window) = state.turn_changes.windows.get_mut(turn) else {
            drop(state);
            return;
        };
        if !before_attempt(window, generation, &attempt) {
            drop(state);
            return;
        }
        window.attempt = None;
        window.discovering = false;
        if window.outcome.is_none() {
            match result {
                Ok((repo, checkpoint)) => window.before = Some((repo, checkpoint)),
                Err(reason) => window.outcome = Some(unavailable(reason)),
            }
        }
        drop(state);
    }

    pub(super) fn turn_changes_at_terminal(
        state: &State,
        session: &str,
        turn: &str,
        confirmed: bool,
    ) -> Option<TurnChanges> {
        let window = state.turn_changes.windows.get(turn)?;
        if window.outcome == Some(TurnChanges::Ambiguous) {
            return window.outcome.clone();
        }
        if !confirmed {
            return Some(unavailable(Reason::LostBoundary));
        }
        if state
            .runtime(session)
            .and_then(|runtime| runtime.attachment.as_ref())
            .is_some_and(|attachment| attachment.live_tasks > 0)
        {
            return Some(unavailable(Reason::BackgroundWork));
        }
        window.outcome.clone().or_else(|| {
            Some(if window.before.is_some() {
                TurnChanges::Pending
            } else {
                unavailable(Reason::MissingBaseline)
            })
        })
    }

    pub(super) fn finish_turn_changes(&self, state: &mut State, turn: &str, confirmed: bool) {
        let pending = state
            .turn_changes
            .windows
            .get(turn)
            .and_then(|window| state.sessions.get(&window.session))
            .and_then(|session| session.detail.turns.last())
            .is_some_and(|turn| turn.changes == Some(TurnChanges::Pending));
        let Some(window) = state.turn_changes.windows.get_mut(turn) else {
            return;
        };
        window.terminal = confirmed;
        if !confirmed {
            window.discard_capture();
            return;
        }
        if !pending {
            window.discard_capture();
            window.seal();
            return;
        }
        let store = self
            .0
            .turn_checkpoint_store
            .clone()
            .expect("a baseline requires a checkpoint store");
        let (repo, before) = window
            .before
            .take()
            .expect("pending capture has a baseline");
        let deadline = tokio::time::Instant::now() + AFTER_LIMIT;
        let budget = TurnCheckpointBudget::new(Instant::now() + AFTER_LIMIT);
        let attempt = super::id();
        window.attempt = Some(Attempt {
            id: attempt.clone(),
            budget: budget.clone(),
            wake_before: None,
        });
        let session = window.session.clone();
        let generation = window.generation;
        let weak = Arc::downgrade(&self.0);
        let turn = turn.to_owned();
        tokio::spawn(async move {
            let worker_budget = budget.clone();
            let worker_scope = (weak.clone(), session.clone(), turn.clone(), attempt.clone());
            let mut worker = tokio::task::spawn_blocking(move || {
                let (weak, session, turn, attempt) = worker_scope;
                // One place for both steps: a finished capture is not lost
                // because other Turns took the places before its comparison.
                let _worker = worker_budget.worker().map_err(capture_reason)?;
                let _read = weak
                    .upgrade()
                    .map(Self)
                    .ok_or(Reason::CaptureFailed)?
                    .begin_workspace_read(repo.workspace().to_str().ok_or(Reason::CaptureFailed)?)
                    .map_err(|_| Reason::BranchSwitch)?;
                let after = store
                    .capture_after(&before, &repo, &worker_budget)
                    .map_err(capture_reason);
                {
                    let engine = weak.upgrade().map(Self).ok_or(Reason::CaptureFailed)?;
                    let mut state = engine.0.lock_state().map_err(|_| Reason::CaptureFailed)?;
                    let window = current_attempt(&mut state, &session, &turn, generation, &attempt)
                        .ok_or(Reason::CaptureFailed)?;
                    window.seal();
                }
                let after = after?;
                compare_turn_checkpoints_with_budget(&repo, &before, &after, &worker_budget)
                    .map_err(capture_reason)
            });
            let outcome = match tokio::time::timeout_at(deadline, &mut worker).await {
                Ok(Ok(outcome)) => outcome,
                _ => {
                    budget.cancel();
                    worker.abort();
                    Err(Reason::CaptureFailed)
                }
            };
            let outcome = match outcome {
                Ok(summary) => TurnChanges::Measured {
                    file_count: summary.file_count,
                    additions: summary.additions,
                    deletions: summary.deletions,
                    kind: summary.kind.map(|kind| match kind {
                        bytebite_code_checkpoint::TurnChangesKind::Added => TurnChangesKind::Added,
                        bytebite_code_checkpoint::TurnChangesKind::Deleted => {
                            TurnChangesKind::Deleted
                        }
                        bytebite_code_checkpoint::TurnChangesKind::Edited => {
                            TurnChangesKind::Edited
                        }
                    }),
                    single_path: summary.single_path,
                    files: summary
                        .files
                        .into_iter()
                        .map(|file| bytebite_code_contracts::TurnFile {
                            path: file.path,
                            size: file.size,
                        })
                        .collect(),
                },
                Err(reason) => unavailable(reason),
            };
            let Some(engine) = weak.upgrade().map(Self) else {
                return;
            };
            let Ok(mut state) = engine.0.lock_state() else {
                return;
            };
            let Some(window) = current_attempt(&mut state, &session, &turn, generation, &attempt)
            else {
                return;
            };
            window.seal();
            window.attempt = None;
            engine.save_turn_changes(&mut state, &session, &turn, outcome);
            Self::prune_turn_changes(&mut state);
        });
    }

    pub(super) fn close_unconfirmed_change_windows(
        state: &mut State,
        session: &str,
        generation: RuntimeGeneration,
        waiting: Option<&str>,
    ) {
        for (turn, window) in &mut state.turn_changes.windows {
            if window.session == session
                && window.generation == generation
                && !window.terminal
                && Some(turn.as_str()) != waiting
            {
                window.seal();
            }
        }
    }

    pub(super) fn prune_turn_changes(state: &mut State) {
        let continuations: Vec<_> = state
            .runtimes()
            .filter_map(|(id, runtime)| {
                let since = runtime.attachment.as_ref()?.continuation_since?;
                let session = state.sessions.get(id)?;
                Some((PathBuf::from(&session.summary.workspace), since))
            })
            .collect();
        state.turn_changes.prune(&continuations);
    }

    pub(super) fn background_writer_observed(
        &self,
        state: &mut State,
        session: &str,
        origin: &str,
    ) {
        let Some(session) = state.sessions.get(session) else {
            return;
        };
        let workspace = Path::new(&session.summary.workspace);
        let root = state
            .turn_changes
            .roots
            .get(workspace)
            .map(PathBuf::as_path);
        let mut pending = Vec::new();
        for (turn, window) in &mut state.turn_changes.windows {
            if window.end.is_none()
                && same_workspace(workspace, root, &window.workspace, window.root.as_deref())
                && (turn != origin || window.terminal)
                && window.outcome != Some(TurnChanges::Ambiguous)
            {
                window.invalidate(unavailable(Reason::BackgroundWork));
                if window.terminal {
                    pending.push((window.session.clone(), turn.clone()));
                }
            }
        }
        for (session, turn) in pending {
            self.save_turn_changes(state, &session, &turn, unavailable(Reason::BackgroundWork));
        }
        Self::prune_turn_changes(state);
    }

    /// A branch switch is about to change the checkout of the worktree at `root`. No
    /// window still open there can isolate its Turn's edits from the switch, whether
    /// its Turn still works or only its after snapshot is pending.
    pub(super) fn branch_switch_began(&self, state: &mut State, root: &Path) {
        let lost = unavailable(Reason::BranchSwitch);
        let mut pending = Vec::new();
        for (turn, window) in &mut state.turn_changes.windows {
            if window.end.is_none()
                && window.outcome.is_none()
                && same_workspace(root, Some(root), &window.workspace, window.root.as_deref())
            {
                window.invalidate(lost.clone());
                if window.terminal {
                    pending.push((window.session.clone(), turn.clone()));
                }
            }
        }
        for (session, turn) in pending {
            self.save_turn_changes(state, &session, &turn, lost.clone());
        }
        Self::prune_turn_changes(state);
    }

    fn save_turn_changes(
        &self,
        state: &mut State,
        session: &str,
        turn: &str,
        outcome: TurnChanges,
    ) {
        if state.closing || state.deleting_sessions.contains(session) || Self::storage_failed(state)
        {
            return;
        }
        match turn_update(state, session, turn, outcome) {
            Ok(Some(update)) => {
                self.transition(state, vec![update], None, true);
            }
            Ok(None) => {}
            Err(error) => self.fail_storage_read(state, &error),
        }
    }
}

fn before_attempt(window: &Window, generation: RuntimeGeneration, attempt: &str) -> bool {
    !window.terminal
        && window.generation == generation
        && window
            .attempt
            .as_ref()
            .is_some_and(|current| current.id == attempt)
}

fn current_attempt<'a>(
    state: &'a mut State,
    session: &str,
    turn: &str,
    generation: RuntimeGeneration,
    attempt: &str,
) -> Option<&'a mut Window> {
    if state.closing || state.deleting_sessions.contains(session) || Engine::storage_failed(state) {
        return None;
    }
    state.turn_changes.windows.get_mut(turn).filter(|window| {
        window.session == session
            && window.generation == generation
            && window.terminal
            && window
                .attempt
                .as_ref()
                .is_some_and(|current| current.id == attempt)
    })
}

fn turn_update(
    state: &State,
    session: &str,
    turn: &str,
    outcome: TurnChanges,
) -> Result<Option<EntityUpdate>, String> {
    let Some(session) = state.sessions.get(session) else {
        return Ok(None);
    };
    let mut saved = if let Some(live) = session.detail.turns.last().filter(|live| live.id == turn) {
        live.clone()
    } else {
        let store = state.store.as_ref().ok_or("History is unavailable")?;
        history_canonical::turn(&store.connection, turn)?
    };
    if matches!(saved.changes, Some(TurnChanges::Ambiguous))
        || saved.changes.as_ref() == Some(&outcome)
    {
        return Ok(None);
    }
    saved.changes = Some(outcome);
    Ok(Some(EntityUpdate::TurnChanged {
        session_id: session.summary.id.clone(),
        turn: saved,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settled_windows_expire_after_the_last_possible_continuation() {
        let mut state = TurnChangesState::default();
        let workspace = PathBuf::from("/workspace");
        let alias = PathBuf::from("/workspace-alias");
        state.roots.insert(alias.clone(), workspace.clone());
        let base = Instant::now();
        let generation = RuntimeGeneration::next();

        for position in 0..10 {
            let start = base + Duration::from_secs(position * 2);
            state.windows.insert(
                position.to_string(),
                Window {
                    session: "session".into(),
                    workspace: workspace.clone(),
                    root: Some(workspace.clone()),
                    discovering: false,
                    start,
                    end: Some(start + Duration::from_secs(1)),
                    generation,
                    terminal: true,
                    outcome: Some(unavailable(Reason::MissingBaseline)),
                    before: None,
                    attempt: None,
                },
            );
            state.prune(&[(alias.clone(), start)]);
            assert_eq!(state.windows.len(), 1);
            assert!(state.windows.contains_key(&position.to_string()));
        }

        // Once the last attachment closes, even its most recent interval can go.
        state.prune(&[]);
        assert!(state.windows.is_empty());
    }
}
