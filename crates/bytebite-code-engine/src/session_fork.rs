//! A fork owns no history until Send. The source owns the inherited rows.
use super::command_decision::{AfterCommit, Decision, Refused};
use super::{Engine, State, id, model_modes, now};
use bytebite_code_contracts::{
    EntityUpdate, ForkMarker, SessionFork, SessionWorktreeState, TurnStatus, WorktreeProvenance,
};
use bytebite_code_provider::{RuntimeGeneration, execution::NativeFork, protocol::ProviderEvent};
use std::sync::Arc;

impl State {
    /// The admitted Turn is still current under the publication lock. Keep
    /// its identity with the first binding even if a later writer sends next.
    pub(super) fn record_fork_bindings(
        &self,
        store: &super::history_store::HistoryStore,
        updates: &[EntityUpdate],
    ) -> Result<(), String> {
        for update in updates {
            if let EntityUpdate::SessionChanged { session } = update
                && session.fork.is_some()
                && session.provider_conversation_reference.is_some()
                && let Some(previous) = self.sessions.get(&session.id)
                && previous.summary.provider_conversation_reference.is_none()
            {
                let turn = previous
                    .detail
                    .turns
                    .last()
                    .ok_or("Missing fork opening.")?;
                store.save_fork_binding(&session.id, &turn.id)?;
            }
        }
        Ok(())
    }

    pub(super) fn fork_available(&self, source: &bytebite_code_contracts::SessionSummary) -> bool {
        source.provider_conversation_reference.is_some()
            && !self.deleting_sessions.contains(&source.id)
            && source
                .worktree
                .as_ref()
                .is_none_or(|w| w.state == SessionWorktreeState::Ready)
            && self
                .providers
                .descriptor(&source.provider_instance)
                .is_some_and(|p| p.capabilities.fork)
            && self.providers.adapter(&source.provider_instance).is_some()
    }

    pub(super) fn create_fork(
        &self,
        source_id: &str,
        turn_id: Option<&str>,
        keep_selection: bool,
    ) -> Result<Decision, Refused> {
        let unavailable = "This response cannot be forked.";
        let session = self.sessions.get(source_id).ok_or("Session not found")?;
        let source = &session.summary;
        let reference = source
            .provider_conversation_reference
            .as_ref()
            .ok_or(unavailable)?;
        if !self.fork_available(source) {
            return Err(unavailable.into());
        }
        let store = self.store.as_ref().ok_or("History is unavailable")?;
        let latest = store.latest_turn(source_id).map_err(|_| unavailable)?;
        let requested = turn_id.or_else(|| {
            (latest.status != TurnStatus::Completed)
                .then_some(source.earlier_fork_point.as_deref())
                .flatten()
        });
        let point = match requested {
            Some(id) if id != latest.id => {
                let earlier = store
                    .read_one_turn(source_id, id)
                    .map_err(|_| unavailable)?;
                if earlier.native_boundary.is_none() {
                    return Err(unavailable.into());
                }
                earlier
            }
            _ => latest.clone(),
        };
        if point.status != TurnStatus::Completed {
            return Err(unavailable.into());
        }
        let mut fork = source.clone();
        let created = now();
        fork.id = id();
        fork.title = format!("{} fork", source.title);
        fork.fork = Some(Box::new(SessionFork {
            source_id: source_id.into(),
            source_reference: reference.clone(),
            turn_id: point.id,
            position: point.position,
            boundary: point.native_boundary,
        }));
        fork.fork_markers = None;
        fork.earlier_fork_point = None;
        fork.provider_conversation_reference = None;
        fork.external_origin = None;
        fork.created_by_session_id = None;
        fork.delegated_by = None;
        fork.child_requests = None;
        fork.running_delegated_tasks = None;
        fork.subagent_wait = None;
        fork.archive = None;
        fork.archive_wait = None;
        fork.restored_at_ms = None;
        fork.limit = None;
        fork.pinned = false;
        fork.unread = false;
        fork.pending_questions = 0;
        fork.pending_requests = 0;
        fork.queue = Default::default();
        let selection = model_modes::next_session(self, source);
        if selection != fork.latest_model_selection || fork.next_model_selection.is_some() {
            fork.next_model_selection = Some(selection);
        }
        fork.latest_steer = None;
        fork.steerable_turn_id = None;
        fork.steering_unavailable = None;
        fork.continuation_unavailable_reason = None;
        // The list uses the idle status, control.latestTurn remains absent.
        fork.latest_turn_status = TurnStatus::Completed;
        fork.latest_turn_preview = None;
        fork.latest_turn_compaction = None;
        fork.latest_turn_started_at_ms = None;
        fork.created_at_ms = created;
        fork.last_activity_at_ms = created;
        if let Some(binding) = &mut fork.worktree {
            binding.provenance = WorktreeProvenance::Reused;
        }
        let fork_id = fork.id.clone();
        let mut marked = source.clone();
        marked
            .fork_markers
            .get_or_insert_default()
            .push(ForkMarker {
                fork_id: fork_id.clone(),
                after_position: latest.position,
            });
        let changes = vec![
            EntityUpdate::SessionChanged { session: marked },
            EntityUpdate::SessionChanged { session: fork },
        ];
        Ok(Decision {
            session_id: Some(fork_id.clone()),
            changes,
            after: AfterCommit {
                selection: (!keep_selection).then_some(Some(fork_id)),
                ..Default::default()
            },
            ..Default::default()
        })
    }

    pub(super) fn validate_fork(&self, fork: &SessionFork, instance: &str) -> Result<(), String> {
        let source = self
            .sessions
            .get(&fork.source_id)
            .filter(|_| !self.deleting_sessions.contains(&fork.source_id))
            .ok_or("The Session this fork came from was deleted.")?;
        let summary = &source.summary;
        if summary.provider_instance != instance
            || summary.provider_conversation_reference.as_ref() != Some(&fork.source_reference)
        {
            return Err("The source conversation changed.".into());
        }
        if summary.latest_turn_status.is_active() {
            return Err(format!(
                "Wait for {} to finish its Turn, then send.",
                summary.title
            ));
        }
        if fork.boundary.is_none() && source.next_turn != u64::from(fork.position) + 1 {
            return Err(format!(
                "{} has moved on since this fork. Fork again from the reply you want.",
                summary.title
            ));
        }
        Ok(())
    }
}

impl Engine {
    pub(super) fn fork_launch(
        &self,
        lineage: &SessionFork,
        session: String,
        turn: String,
        generation: RuntimeGeneration,
    ) -> NativeFork {
        let weak = Arc::downgrade(&self.0);
        let lineage = lineage.clone();
        NativeFork {
            source: lineage.source_reference.clone(),
            boundary: lineage.boundary.clone(),
            bind: Box::new(move |reference| {
                if reference.is_empty() || reference == lineage.source_reference {
                    return Err("The provider did not create a separate conversation.".into());
                }
                let bind = || {
                    let engine = Engine(weak.upgrade().ok_or("Engine unavailable")?);
                    {
                        let state = engine.0.lock_state()?;
                        let instance = &state
                            .sessions
                            .get(&session)
                            .ok_or("Session not found")?
                            .summary
                            .provider_instance;
                        // The head can move during the RPC. Never send to a copy of a later turn.
                        if lineage.boundary.is_none() {
                            state.validate_fork(&lineage, instance)?;
                        }
                        if state.sessions.values().any(|s| {
                            s.summary.provider_instance == *instance
                                && s.summary.provider_conversation_reference.as_deref()
                                    == Some(reference)
                        }) {
                            return Err("The provider returned an existing conversation.".into());
                        }
                    }
                    engine.ingest_for_runtime(
                        &session,
                        &turn,
                        Some(generation),
                        ProviderEvent::ConversationConfirmed {
                            reference: reference.into(),
                        },
                    );
                    let state = engine.0.lock_state()?;
                    if Engine::storage_failed(&state)
                        || state
                            .sessions
                            .get(&session)
                            .and_then(|s| s.summary.provider_conversation_reference.as_deref())
                            != Some(reference)
                    {
                        return Err("Could not save the fork conversation.".into());
                    }
                    Ok(())
                };
                // Binding must commit before the adapter may send a prompt.
                // Let Tokio replace this worker while SQLite waits for a lock.
                if tokio::runtime::Handle::try_current().is_ok_and(|handle| {
                    handle.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread
                }) {
                    tokio::task::block_in_place(bind)
                } else {
                    bind()
                }
            }),
        }
    }
}
