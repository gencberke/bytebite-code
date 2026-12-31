//! Compare each event with the projection immediately preceding it. The
//! borrowed facts expire before apply; only batch facts survive the event.
use super::*;
use std::collections::HashSet;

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
    checkout_or_terminal_turn: bool,
    queue_inputs: bool,
    configuration: bool,
}

impl Model {
    pub fn change<'a>(&self, event: &'a EngineEvent) -> Change<'a> {
        use EngineUpdate::*;
        let mut change = Change::default();
        change.session = match &event.update {
            SessionChanged { session } => {
                change.summaries = true;
                change.queue_inputs = true;
                let previous = self.session(&session.id);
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
                Some(session_id)
            }
            SessionControlChanged { session_id, .. } => {
                change.summaries = true;
                Some(session_id)
            }
            BackgroundTaskChanged { session_id, .. }
            | ItemChanged { session_id, .. }
            | RequestChanged { session_id, .. }
            | ContentAppended { session_id, .. }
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
            _ => None,
        };
        change
    }
}

#[derive(Default)]
pub struct Changes {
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
