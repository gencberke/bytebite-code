//! Compare each event with the projection immediately preceding it. The
//! borrowed facts expire before apply; only batch facts survive the event.
use super::*;
use crate::activity::state::{BackgroundWork, SessionState, is_working_state, session_state};
use crate::activity::{age_with_deadline, local_day_start_ms};
use std::collections::HashSet;

/// What a view may have to draw again after an event. A kind that is not told
/// apart here reaches the whole window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Reach<'a> {
    #[default]
    Window,
    /// Text in a transcript, which follows its own arrivals.
    Text,
    /// The history or control of one Session.
    Session(&'a str),
    /// The list line of a Session at work: its preview, its age, the day of
    /// its activity, or its place.
    Line {
        preview: bool,
        age: bool,
        day: bool,
        place: bool,
    },
    /// The resource sample that open readouts show.
    Readout,
}

/// A wait in the conversation and the activity preview have narrower
/// redraw paths. Every other fact can move a row, a mark or a control.
fn only_line_or_wait_moved(old: &SessionSummary, next: &SessionSummary) -> bool {
    let SessionSummary {
        last_activity_at_ms: _,
        latest_turn_preview: _,
        subagent_wait: _,
        remote_fork,
        side_chat_parent_id,
        side_chat_expires_at_ms,
        fork,
        fork_markers,
        earlier_fork_point,
        external_origin,
        provider_config_home,
        next_model_selection,
        steerable_turn_id,
        steering_unavailable,
        latest_steer,
        next_work_modes,
        queue,
        project_id,
        pinned,
        unread,
        id,
        title,
        workspace,
        provider,
        provider_instance,
        provider_conversation_reference,
        created_at_ms,
        continuation_unavailable_reason,
        prompt_unsent,
        latest_turn_status,
        latest_turn_started_at_ms,
        latest_turn_compaction,
        latest_model_selection,
        pending_requests,
        pending_questions,
        archive,
        restored_at_ms,
        limit,
        worktree,
        created_by_session_id,
        delegated_by,
        child_requests,
        archive_wait,
        running_delegated_tasks,
    } = next;
    *latest_turn_status == old.latest_turn_status
        && *id == old.id
        && *title == old.title
        && *unread == old.unread
        && *pinned == old.pinned
        && *pending_requests == old.pending_requests
        && *pending_questions == old.pending_questions
        && *running_delegated_tasks == old.running_delegated_tasks
        && *steerable_turn_id == old.steerable_turn_id
        && *steering_unavailable == old.steering_unavailable
        && *latest_steer == old.latest_steer
        && *latest_turn_started_at_ms == old.latest_turn_started_at_ms
        && *latest_turn_compaction == old.latest_turn_compaction
        && *latest_model_selection == old.latest_model_selection
        && *next_model_selection == old.next_model_selection
        && *next_work_modes == old.next_work_modes
        && *provider_conversation_reference == old.provider_conversation_reference
        && *continuation_unavailable_reason == old.continuation_unavailable_reason
        && *prompt_unsent == old.prompt_unsent
        && *queue == old.queue
        && *child_requests == old.child_requests
        && *archive_wait == old.archive_wait
        && *archive == old.archive
        && *project_id == old.project_id
        && *workspace == old.workspace
        && *worktree == old.worktree
        && *limit == old.limit
        && *provider == old.provider
        && *provider_instance == old.provider_instance
        && *provider_config_home == old.provider_config_home
        && *created_at_ms == old.created_at_ms
        && *restored_at_ms == old.restored_at_ms
        && *created_by_session_id == old.created_by_session_id
        && *delegated_by == old.delegated_by
        && *side_chat_parent_id == old.side_chat_parent_id
        && *side_chat_expires_at_ms == old.side_chat_expires_at_ms
        && *remote_fork == old.remote_fork
        && *fork == old.fork
        && *fork_markers == old.fork_markers
        && *earlier_fork_point == old.earlier_fork_point
        && *external_origin == old.external_origin
}

/// Whether the mark of this Session stays as it is when its activity goes on.
/// Background work can outlive the Turn. A finished Session's news mark fades
/// some time after its last activity.
fn goes_on(session: &SessionSummary, background: BackgroundWork) -> bool {
    session.latest_turn_status.is_active()
        || !matches!(
            session_state(session, background),
            SessionState::Done | SessionState::Failed | SessionState::Idle
        )
}

/// Whether a later activity time can move the row of such a Session.
/// Activity orders running work by the start of its Turn and the other rows by
/// this time.
fn placed_by_activity(session: &SessionSummary, background: BackgroundWork) -> bool {
    session.latest_turn_started_at_ms.is_none()
        || !is_working_state(session_state(session, background))
}

/// Whether the age a line shows now reads differently.
fn age_moved(old_ms: f64, next_ms: f64) -> bool {
    let now = chrono::Utc::now().timestamp_millis();
    age_with_deadline(old_ms, now).0 != age_with_deadline(next_ms, now).0
}

/// Whether the activity is on another local day, which date filters compare.
fn day_moved(old_ms: f64, next_ms: f64) -> bool {
    old_ms != next_ms && local_day_start_ms(old_ms as i64) != local_day_start_ms(next_ms as i64)
}

#[derive(Default)]
pub struct Change<'a> {
    pub session: Option<&'a str>,
    pub active_summary: Option<&'a SessionSummary>,
    pub appeared: bool,
    pub restored: bool,
    pub moved: bool,
    pub settled: bool,
    pub archived: bool,
    pub removed: bool,
    pub setting: Option<&'a str>,
    pub provider_updates: bool,
    membership: bool,
    checkout_workspaces: Vec<String>,
    summaries: bool,
    reach: Reach<'a>,
    checkout_or_terminal_turn: bool,
    queue_inputs: bool,
    configuration: bool,
}

impl Model {
    fn background_work(&self, id: &str) -> BackgroundWork {
        BackgroundWork::for_session(&self.snapshot, id)
    }

    pub fn change<'a>(&self, event: &'a EngineEvent) -> Change<'a> {
        use EngineUpdate::*;
        let mut change = Change::default();
        change.session = match &event.update {
            SessionChanged { session } => {
                let previous = self.session(&session.id);
                let background = self.background_work(&session.id);
                // Every durable event of a Turn repeats the summary with a
                // later activity time.
                let local = previous.filter(|old| {
                    goes_on(old, background) && only_line_or_wait_moved(old, session)
                });
                if local.is_some_and(|old| {
                    old.subagent_wait != session.subagent_wait
                        && old.last_activity_at_ms == session.last_activity_at_ms
                        && old.latest_turn_preview == session.latest_turn_preview
                }) {
                    change.reach = Reach::Session(&session.id);
                } else if let Some(old) =
                    local.filter(|old| old.subagent_wait == session.subagent_wait)
                {
                    change.reach = Reach::Line {
                        preview: old.latest_turn_preview != session.latest_turn_preview,
                        age: age_moved(old.last_activity_at_ms, session.last_activity_at_ms),
                        day: day_moved(old.last_activity_at_ms, session.last_activity_at_ms),
                        place: old.last_activity_at_ms != session.last_activity_at_ms
                            && placed_by_activity(session, background),
                    };
                } else {
                    change.summaries = true;
                    change.queue_inputs = true;
                }
                change.moved = previous.is_some_and(|old| old.workspace != session.workspace);
                if session.archive.is_none() {
                    change.active_summary = Some(session);
                    change.appeared = previous.is_none();
                    change.restored = previous.is_some_and(|old| old.archive.is_some());
                    change.membership = change.restored
                        || previous.is_none_or(|old| {
                            old.provider_instance != session.provider_instance
                                || old.side_chat_parent_id.is_some()
                                    != session.side_chat_parent_id.is_some()
                        });
                    // Checkpoint and usage events may repeat the final status.
                    change.settled = previous.is_some_and(|old| old.latest_turn_status.is_active())
                        && !session.latest_turn_status.is_active();
                }
                Some(&session.id)
            }
            SessionPreviewChanged {
                session_id,
                preview,
                last_activity_at_ms,
            } => {
                let old = self.session(session_id);
                let moved = old.zip(last_activity_at_ms.as_ref());
                let background = self.background_work(session_id);
                if moved.is_some_and(|(old, _)| !goes_on(old, background)) {
                    change.summaries = true;
                } else {
                    change.reach = Reach::Line {
                        preview: old.is_none_or(|old| old.latest_turn_preview != *preview),
                        age: moved.is_some_and(|(old, at)| age_moved(old.last_activity_at_ms, *at)),
                        day: moved.is_some_and(|(old, at)| day_moved(old.last_activity_at_ms, *at)),
                        place: moved.is_some_and(|(old, _)| placed_by_activity(old, background)),
                    };
                }
                Some(session_id)
            }
            SessionArchived { session_id } => {
                change.archived = true;
                Some(session_id)
            }
            SessionRemoved { session_id } => {
                change.removed = true;
                Some(session_id)
            }
            TurnChanged { session_id, turn } => {
                change.checkout_or_terminal_turn = !turn.status.is_active();
                change.reach = Reach::Session(session_id);
                Some(session_id)
            }
            SessionControlChanged {
                session_id,
                has_background_tasks,
                has_background_agents,
                ..
            } => {
                let listed = self.background_work(session_id);
                if has_background_tasks
                    .is_some_and(|tasks| tasks != (listed != BackgroundWork::None))
                    || has_background_agents
                        .is_some_and(|agents| agents != (listed == BackgroundWork::Agent))
                {
                    change.summaries = true;
                } else {
                    change.reach = Reach::Session(session_id);
                }
                Some(session_id)
            }
            BackgroundTaskChanged { session_id, .. } | ItemChanged { session_id, .. } => {
                change.reach = Reach::Session(session_id);
                Some(session_id)
            }
            ContentAppended { session_id, .. } => {
                change.reach = Reach::Text;
                Some(session_id)
            }
            ResourceUsageChanged { .. } => {
                change.reach = Reach::Readout;
                None
            }
            RequestChanged { session_id, .. }
            | RestartContinuationChanged { session_id, .. }
            | ExtensionProposalChanged { session_id, .. } => Some(session_id),
            CheckoutSwitched { session_ids } => {
                change.configuration = true;
                change.checkout_or_terminal_turn = true;
                change.checkout_workspaces = session_ids
                    .iter()
                    .filter_map(|id| self.session(id).map(|s| s.workspace.clone()))
                    .collect();
                None
            }
            SettingChanged { setting } => {
                change.setting = Some(&setting.key);
                None
            }
            SettingRemoved { key } => {
                change.setting = Some(key);
                None
            }
            ProviderUpdatesChanged { .. } => {
                change.provider_updates = true;
                None
            }
            StorageChanged { .. } => {
                change.configuration = true;
                change.queue_inputs = true;
                None
            }
            RuntimeRecoveryChanged { .. } => {
                change.queue_inputs = true;
                None
            }
            ProjectChanged { .. } | ProjectRemoved { .. } => {
                change.summaries = true;
                // Extensions reads the files of every Project.
                change.configuration = true;
                None
            }
            DraftChanged { .. }
            | CommandCatalogChanged { .. }
            | CommandCatalogRemoved { .. }
            | ProviderCheckChanged { .. }
            | ProviderCheckRemoved { .. }
            | ProviderProfilesChanged { .. }
            | RemovedProvidersChanged { .. }
            | UsageLimitsChanged { .. }
            | UsageLimitsRemoved { .. } => {
                change.configuration = true;
                None
            }
            WorktreeRemoval { .. } => None,
        };
        change
    }
}

/// The views a batch of events can change.
#[derive(Default)]
pub struct Drawn {
    pub window: bool,
    pub readout: bool,
    pub sessions: HashSet<String>,
    /// List lines of Sessions at work.
    pub previews: HashSet<String>,
    pub ages: bool,
    /// Its activity is on another day, so a date filter can list it now.
    pub days: bool,
    /// Such a line can have another place in Activity.
    pub places: bool,
    /// Some line fact moved, even one no list shows.
    pub lines: bool,
}

#[derive(Default)]
pub struct Changes {
    pub drawn: Drawn,
    pub workspaces: HashSet<String>,
    pub checkout_or_terminal_turn: bool,
    pub summaries: bool,
    pub archive: bool,
    pub membership: bool,
    pub queue_inputs: bool,
    pub configuration: bool,
}

impl Changes {
    pub fn record(&mut self, change: Change<'_>) {
        match change.reach {
            Reach::Window => self.drawn.window = true,
            Reach::Text => {}
            Reach::Session(id) => {
                if !self.drawn.sessions.contains(id) {
                    self.drawn.sessions.insert(id.to_owned());
                }
            }
            Reach::Line {
                preview,
                age,
                day,
                place,
            } => {
                self.drawn.lines = true;
                self.drawn.places |= place;
                if preview
                    && let Some(id) = change.session
                    && !self.drawn.previews.contains(id)
                {
                    self.drawn.previews.insert(id.to_owned());
                }
                self.drawn.ages |= age;
                self.drawn.days |= day;
            }
            Reach::Readout => self.drawn.readout = true,
        }
        if change.settled
            && let Some(session) = change.active_summary
        {
            self.workspaces.insert(session.workspace.clone());
        }
        self.workspaces.extend(change.checkout_workspaces);
        self.checkout_or_terminal_turn |= change.checkout_or_terminal_turn;
        self.membership |= change.membership || change.archived || change.removed;
        self.archive |= change.appeared || change.archived || change.removed;
        self.queue_inputs |= change.queue_inputs;
        self.summaries |=
            change.summaries || change.archived || change.removed || change.setting.is_some();
        self.configuration |= change.configuration
            || change.moved
            || change.setting.is_some()
            || change.provider_updates;
    }
}

#[cfg(test)]
mod tests;
