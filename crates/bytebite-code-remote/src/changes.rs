//! Coalesce invalidations per Session. The index contains no event payloads.
//! Losing history makes the next reader request the full sanitized projection.
use bytebite_code_contracts::{EngineUpdate, ProviderUpdateState, ProviderUpdates};
use std::collections::{HashMap, HashSet};

/// The host publishes a SessionChanged before its first Turn. Track only
/// temporary IDs so streaming text cannot wake devices or send a push for a
/// local Side chat. Re-seed from the same subscription after a missed event.
pub(super) struct LocalChats(HashSet<String>);

impl LocalChats {
    pub fn from_sessions(sessions: Vec<bytebite_code_contracts::SessionSummary>) -> Self {
        Self(
            sessions
                .into_iter()
                .filter(|s| s.side_chat_parent_id.is_some())
                .map(|s| s.id)
                .collect(),
        )
    }

    pub fn observe(&mut self, update: &EngineUpdate) -> bool {
        use EngineUpdate::*;
        match update {
            SessionChanged { session } if session.side_chat_parent_id.is_some() => {
                if !self.0.contains(&session.id) {
                    self.0.insert(session.id.clone());
                }
                true
            }
            SessionRemoved { session_id } => self.0.remove(session_id),
            SessionArchived { session_id }
            | SessionPreviewChanged { session_id, .. }
            | TurnChanged { session_id, .. }
            | ItemChanged { session_id, .. }
            | RequestChanged { session_id, .. }
            | BackgroundTaskChanged { session_id, .. }
            | ContentAppended { session_id, .. }
            | RestartContinuationChanged { session_id, .. }
            | SessionControlChanged { session_id, .. } => self.0.contains(session_id),
            _ => false,
        }
    }
}

#[derive(Default)]
pub(super) struct Changes {
    pub revision: u64,
    floor: u64,
    latest: HashMap<String, u64>,
    updating: HashSet<String>,
}

impl Changes {
    fn observe_installers(&mut self, updates: &ProviderUpdates) -> bool {
        // An installer changes send admission, its progress and logs do not.
        let active = || {
            updates
                .entries
                .iter()
                .filter(|entry| entry.state == ProviderUpdateState::Updating)
        };
        if active().count() == self.updating.len()
            && active().all(|entry| self.updating.contains(&entry.provider_instance))
        {
            return false;
        }
        self.updating = active()
            .map(|entry| entry.provider_instance.clone())
            .collect();
        true
    }

    pub fn resync(&mut self, updates: &ProviderUpdates) {
        self.observe_installers(updates);
        self.reset();
    }

    fn reset(&mut self) {
        self.revision += 1;
        self.floor = self.revision;
        self.latest.clear();
    }

    pub fn session(&mut self, id: &str) {
        if self.latest.len() >= 128 && !self.latest.contains_key(id) {
            self.reset();
        }
        self.revision += 1;
        if let Some(v) = self.latest.get_mut(id) {
            *v = self.revision;
        } else {
            self.latest.insert(id.to_owned(), self.revision);
        }
    }

    pub fn observe(&mut self, update: &EngineUpdate) -> bool {
        use EngineUpdate::*;
        match update {
            SessionChanged { session } => self.session(&session.id),
            SessionRemoved { session_id }
            | SessionArchived { session_id }
            | SessionPreviewChanged { session_id, .. }
            | TurnChanged { session_id, .. }
            | ItemChanged { session_id, .. }
            | RequestChanged { session_id, .. }
            | BackgroundTaskChanged { session_id, .. }
            | ContentAppended { session_id, .. }
            | RestartContinuationChanged { session_id, .. }
            | SessionControlChanged { session_id, .. } => self.session(session_id),
            // Provider checks change the catalog revision used by remote sends.
            ProviderUpdatesChanged { updates } if !self.observe_installers(updates) => {
                return false;
            }
            // None of these fields are in the remote projection. In
            // particular a resource monitor must not wake idle phones.
            UsageLimitsChanged { .. }
            | UsageLimitsRemoved { .. }
            | CommandCatalogChanged { .. }
            | CommandCatalogRemoved { .. }
            // The phone cannot review a change to this computer's files.
            | ExtensionProposalChanged { .. }
            | SettingChanged { .. }
            | SettingRemoved { .. }
            | DraftChanged { .. }
            | ResourceUsageChanged { .. } => return false,
            _ => self.reset(),
        }
        true
    }

    pub fn since(&self, revision: u64) -> Option<Vec<String>> {
        if !(self.floor..=self.revision).contains(&revision) {
            return None;
        }
        let mut names = Vec::new();
        for (id, last) in &self.latest {
            if *last > revision {
                if names.len() == 32 {
                    return None;
                }
                names.push(id.clone());
            }
        }
        Some(names)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_catalog_or_admission_change_refreshes_remote_sends_but_install_output_does_not() {
        use bytebite_code_contracts::{
            ProviderUpdate, ProviderUpdateState as State, ProviderUpdates,
        };
        let event = |state, output: &str| EngineUpdate::ProviderUpdatesChanged {
            updates: ProviderUpdates {
                checks_enabled: true,
                check_state: None,
                manual_commands: vec![],
                entries: vec![ProviderUpdate {
                    provider_instance: "codex".into(),
                    state,
                    latest_version: "2".into(),
                    current_version: None,
                    output: Some(output.into()),
                    manual_command: None,
                    fallback_command: None,
                }],
            },
        };
        let mut changes = Changes::default();
        assert!(!changes.observe(&event(State::Available, "")));
        assert!(changes.observe(&event(State::Updating, "starting")));
        assert!(changes.since(0).is_none());
        let paused = changes.revision;
        assert!(!changes.observe(&event(State::Updating, "downloading")));
        assert_eq!(changes.revision, paused);
        assert!(changes.observe(&event(State::Updated, "done")));
        assert!(changes.since(paused).is_none());
        let ready = changes.revision;
        assert!(changes.observe(&EngineUpdate::ProviderCheckRemoved {
            provider_instance: "codex".into(),
        }));
        assert!(changes.since(ready).is_none());
    }

    #[test]
    fn token_bursts_coalesce_and_lost_history_forces_a_complete_refresh() {
        let mut changes = Changes::default();
        for _ in 0..20_000 {
            changes.session("streaming");
        }
        assert_eq!(changes.since(0).unwrap(), ["streaming"]);
        let previous = changes.revision;
        assert!(!changes.observe(&EngineUpdate::DraftChanged { draft: None }));
        assert_eq!(changes.since(previous).unwrap().len(), 0);
        changes.observe(&EngineUpdate::SessionRemoved {
            session_id: "removed".into(),
        });
        assert_eq!(changes.since(previous).unwrap(), ["removed"]);
        changes.reset();
        assert!(changes.since(previous).is_none());
        let from = changes.revision;
        for i in 0..33 {
            changes.session(&i.to_string());
        }
        assert!(changes.since(from).is_none());
        let stale = changes.revision;
        for i in 33..180 {
            changes.session(&i.to_string());
        }
        assert!(changes.since(stale).is_none());
        assert!(changes.since(changes.revision + 1).is_none());
        assert!(changes.latest.len() <= 128);
    }
}
