//! A Session's live resources: its provider runtime, steer and answer permits,
//! title job and restart offer. One owner per Session, so stopping a Session's
//! live work happens in one place.
use super::restart_continuation::Offer;
use super::{Runtime, RuntimeTurn, State};
use bytebite_code_provider::{ResponsePermit, SteerPermit};
use std::collections::HashMap;
use tokio::task::JoinHandle;

#[derive(Default)]
pub(super) struct SessionLive {
    pub(super) runtime: Option<Runtime>,
    pub(super) steer_permit: Option<SteerPermit>,
    pub(super) response_permits: HashMap<String, ResponsePermit>,
    pub(super) title_job: Option<JoinHandle<()>>,
    pub(super) restart_offer: Option<Offer>,
    /// An agent's extension change that waits for the user.
    pub(super) extension_proposal: Option<bytebite_code_contracts::ExtensionProposal>,
    /// The automatic claim of this Session's limit arm (GEN-72).
    pub(super) limit_wake: Option<super::session_wake::Wake>,
    /// The compaction due before this Session's prompt cache expires (GEN-73).
    pub(super) compaction_wake: Option<super::session_wake::Wake>,
    /// The provider's own subagents this runtime reported, by the adapter's child reference.
    pub(super) subagents: HashMap<String, super::subagents::LiveChild>,
    /// Orders the index's changes to `subagents`, to forget the oldest settled children first.
    pub(super) subagent_clock: u64,
    /// The working Turn that refused a pushed delivery (GEN-69): no other
    /// push is offered to it.
    pub(super) refused_push_turn: Option<String>,
    /// The newest two Turns opened directly by another Session's agent.
    /// These markers do not keep the Session's live resources open.
    pub(super) agent_message_starts: [Option<super::agent_messages::AgentMessageStart>; 2],
}

impl SessionLive {
    /// Revoke every provider write this Session has admitted: its answer
    /// permits and its steer permit. Called before Stop or app close is
    /// recorded, so no write begins after it; a write already under way
    /// still finishes and its result stays uncertain.
    pub(super) fn revoke_writes(&self) {
        for permit in self.response_permits.values() {
            permit.revoke();
        }
        if let Some(permit) = &self.steer_permit {
            permit.revoke_before_submit();
        }
    }

    fn is_empty(&self) -> bool {
        self.runtime.is_none()
            && self.steer_permit.is_none()
            && self.response_permits.is_empty()
            && self.title_job.is_none()
            && self.restart_offer.is_none()
            && self.extension_proposal.is_none()
            && self.limit_wake.is_none()
            && self.compaction_wake.is_none()
            && self.subagents.is_empty()
    }

    /// Stop this Session's live work: abort its title job, revoke its answer
    /// permits and its steer permit, ask its runtime to shut down and drop its
    /// restart offer. The runtime stays registered until its task ends. Returns
    /// the aborted title job, which the caller still awaits.
    pub(super) fn stop(&mut self) -> Option<JoinHandle<()>> {
        let title_job = self.title_job.take();
        if let Some(job) = &title_job {
            job.abort();
        }
        self.revoke_writes();
        if let Some(runtime) = &mut self.runtime {
            runtime.request_close();
        }
        self.restart_offer = None;
        self.extension_proposal = None;
        self.limit_wake = None;
        self.compaction_wake = None;
        title_job
    }
}

impl State {
    pub(super) fn live(&self, session_id: &str) -> Option<&SessionLive> {
        self.live.get(session_id)
    }

    pub(super) fn live_mut(&mut self, session_id: &str) -> &mut SessionLive {
        self.live.entry(session_id.to_owned()).or_default()
    }

    /// Change one Session's live resources, then forget the Session once it
    /// holds none.
    pub(super) fn update_live<T>(
        &mut self,
        session_id: &str,
        change: impl FnOnce(&mut SessionLive) -> T,
    ) -> Option<T> {
        let live = self.live.get_mut(session_id)?;
        let result = change(live);
        if live.is_empty() {
            self.live.remove(session_id);
        }
        Some(result)
    }

    pub(super) fn runtime(&self, session_id: &str) -> Option<&Runtime> {
        self.live(session_id)?.runtime.as_ref()
    }

    pub(super) fn runtime_mut(&mut self, session_id: &str) -> Option<&mut Runtime> {
        self.live.get_mut(session_id)?.runtime.as_mut()
    }

    pub(super) fn runtime_turn(&self, session_id: &str) -> Option<&RuntimeTurn> {
        self.runtime(session_id)?.turn.as_ref()
    }

    pub(super) fn runtime_turn_mut(&mut self, session_id: &str) -> Option<&mut RuntimeTurn> {
        self.runtime_mut(session_id)?.turn.as_mut()
    }

    pub(super) fn has_runtime(&self, session_id: &str) -> bool {
        self.runtime(session_id).is_some()
    }

    pub(super) fn insert_runtime(
        &mut self,
        session_id: String,
        runtime: Runtime,
    ) -> Option<Runtime> {
        self.live
            .entry(session_id)
            .or_default()
            .runtime
            .replace(runtime)
    }

    pub(super) fn take_runtime(&mut self, session_id: &str) -> Option<Runtime> {
        self.update_live(session_id, |live| live.runtime.take())
            .flatten()
    }

    pub(super) fn runtimes(&self) -> impl Iterator<Item = (&String, &Runtime)> {
        self.live
            .iter()
            .filter_map(|(id, live)| live.runtime.as_ref().map(|runtime| (id, runtime)))
    }

    /// Move every runtime out, as shutdown does before awaiting them.
    pub(super) fn take_runtimes(&mut self) -> HashMap<String, Runtime> {
        let ids: Vec<_> = self.runtimes().map(|(id, _)| id.clone()).collect();
        ids.into_iter()
            .filter_map(|id| self.take_runtime(&id).map(|runtime| (id, runtime)))
            .collect()
    }

    pub(super) fn restart_offer(&self, session_id: &str) -> Option<&Offer> {
        self.live(session_id)?.restart_offer.as_ref()
    }

    pub(super) fn restart_offer_mut(&mut self, session_id: &str) -> Option<&mut Offer> {
        self.live.get_mut(session_id)?.restart_offer.as_mut()
    }

    pub(super) fn take_restart_offer(&mut self, session_id: &str) -> Option<Offer> {
        self.update_live(session_id, |live| live.restart_offer.take())
            .flatten()
    }

    pub(super) fn restart_offer_sessions(&self) -> Vec<String> {
        self.live
            .iter()
            .filter(|(_, live)| live.restart_offer.is_some())
            .map(|(id, _)| id.clone())
            .collect()
    }

    pub(super) fn clear_restart_offers(&mut self) {
        for id in self.restart_offer_sessions() {
            self.take_restart_offer(&id);
        }
    }

    /// Stop every Session's live work, in each Session's own order.
    pub(super) fn stop_sessions_live_work(&mut self) {
        let ids: Vec<_> = self.live.keys().cloned().collect();
        for id in ids {
            if let Some(job) = self.update_live(&id, SessionLive::stop).flatten() {
                self.retain_finished_title_job(job);
            }
        }
    }
}
