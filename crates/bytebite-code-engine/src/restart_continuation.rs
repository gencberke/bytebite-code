use super::admission::AdmissionPath;
use super::command_decision::{AfterCommit, Decision, Refused};
use super::continuation::FollowUp;
use super::provider_registry::ProviderRegistry;
use super::session_state::SessionState;
use super::{Engine, State, id, now};
use bytebite_code_contracts::{
    Command, CommandReceipt, EngineEvent, EngineUpdate, EntityUpdate, RestartContinuation,
    TurnStatus,
};
use std::sync::Arc;
use tokio::task::JoinHandle;

pub(super) const SETTING: &str = "general.autoContinue";
const DELAY: std::time::Duration = std::time::Duration::from_secs(10);
const WINDOW_MS: f64 = 5.0 * 60_000.0;
const MAX_ATTEMPTS: usize = 3;
const PROMPT: &str = "Continue the interrupted work. An action in the previous Turn may already have taken effect or may still be running. Before repeating anything that changes state, verify it did not take effect and is no longer running. If you cannot verify that, report the uncertainty and do not repeat the action.";

struct Countdown {
    ticket: String,
    at: f64,
    task: JoinHandle<()>,
}

impl Drop for Countdown {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub(super) struct Attempt<'a> {
    pub command_id: &'a str,
    pub session_id: &'a str,
    pub turn_id: &'a str,
    pub ticket: Option<&'a str>,
    pub prepared: bool,
}

pub(super) struct Offer {
    turn_id: String,
    chain: Vec<f64>,
    countdown: Option<Countdown>,
    attempt: Option<String>,
    skip_automatic: bool,
    reason: String,
}

impl Offer {
    pub(super) fn new(turn_id: String, chain: Vec<f64>) -> Self {
        Self {
            turn_id,
            chain,
            countdown: None,
            attempt: None,
            skip_automatic: false,
            reason: "The previous turn was interrupted. Its work may have taken effect.".into(),
        }
    }

    /// An automatic continuation is counting down or being prepared.
    pub(super) fn armed(&self) -> bool {
        self.countdown.is_some() || self.attempt.is_some()
    }

    fn recent_chain(&self, timestamp: f64) -> Vec<f64> {
        self.chain
            .iter()
            .copied()
            .filter(|at| timestamp - at <= WINDOW_MS)
            .collect()
    }

    fn view(&self, session_id: &str) -> RestartContinuation {
        RestartContinuation {
            session_id: session_id.into(),
            turn_id: self.turn_id.clone(),
            reason: self.reason.clone(),
            can_continue: self.attempt.is_none(),
            auto_continue_at: self.countdown.as_ref().map(|countdown| countdown.at),
        }
    }
}

impl State {
    pub(super) fn restart_view(&self, session_id: &str) -> Option<RestartContinuation> {
        if self.closing
            || !self.restart_ready
            || self.runtime_recovery_error.is_some()
            || Engine::storage_failed(self)
        {
            return None;
        }
        self.restart_offer(session_id)
            .map(|offer| offer.view(session_id))
    }

    pub(super) fn preparing_restart(&self, session_id: &str, command_id: &str) -> bool {
        self.restart_offer(session_id)
            .is_some_and(|offer| offer.attempt.as_deref() == Some(command_id))
    }

    pub(super) fn auto_continue(&self) -> bool {
        self.settings
            .get(SETTING)
            .and_then(|setting| setting.value.as_bool())
            == Some(true)
    }
}

impl Engine {
    /// Read under the engine lock, so it uses the in-memory adapter; the
    /// continuation's admission checks the saved binding's folders.
    fn restart_provider_matches(providers: &ProviderRegistry, session: &SessionState) -> bool {
        providers
            .adapter(&session.summary.provider_instance)
            .map(|provider| provider.descriptor())
            .is_some_and(|descriptor| {
                descriptor.name == session.summary.provider && descriptor.capabilities.continuation
            })
    }

    pub(super) fn start_restart_continuations(&self, state: &mut State) {
        if state.restart_ready {
            return;
        }
        state.restart_ready = true;
        for id in state.restart_offer_sessions() {
            if !state
                .sessions
                .get(&id)
                .is_some_and(|session| Self::restart_provider_matches(&state.providers, session))
            {
                state.take_restart_offer(&id);
            }
        }
        for session_id in state.restart_offer_sessions() {
            self.schedule_restart(state, &session_id);
        }
    }

    pub(super) fn restart_setting_changed(&self, state: &mut State) {
        if !state.restart_ready || state.closing || state.restart_offer_sessions().is_empty() {
            return;
        }
        for session_id in state.restart_offer_sessions() {
            if state.auto_continue() {
                self.schedule_restart(state, &session_id);
            } else if let Some(offer) = state.restart_offer_mut(&session_id)
                && offer.countdown.take().is_some()
            {
                offer.attempt = None;
                self.publish_restart(state, &session_id);
            }
        }
    }

    fn schedule_restart(&self, state: &mut State, session_id: &str) {
        let enabled = state.auto_continue()
            && state.sessions.get(session_id).is_none_or(|session| {
                !state.provider_is_updating(&session.summary.provider_instance)
            });
        if let Some(offer) = state.restart_offer_mut(session_id)
            && enabled
            && !offer.skip_automatic
            && offer.countdown.is_none()
            && offer.attempt.is_none()
            && offer.recent_chain(now()).len() < MAX_ATTEMPTS
        {
            let ticket = id();
            let token = ticket.clone();
            let turn_id = offer.turn_id.clone();
            let session = session_id.to_owned();
            let engine = Arc::downgrade(&self.0);
            let at = now() + DELAY.as_millis() as f64;
            let deadline = tokio::time::Instant::now() + DELAY;
            let task = tokio::spawn(async move {
                tokio::time::sleep_until(deadline).await;
                // Admission and provider I/O happen on the ordinary dispatch path.
                let _ = tokio::task::spawn_blocking(move || {
                    if let Some(inner) = engine.upgrade() {
                        Self(inner).dispatch_prepared(
                            Command::ContinueInterruptedTurn {
                                command_id: token.clone(),
                                session_id: session,
                                turn_id,
                            },
                            None,
                            None,
                            Some(token),
                        );
                    }
                })
                .await;
            });
            offer.countdown = Some(Countdown { ticket, at, task });
        }
        self.publish_restart(state, session_id);
    }

    fn publish_restart(&self, state: &mut State, session_id: &str) {
        let Some(sequence) = state.sequence.checked_add(1) else {
            Self::sequence_exhausted(state);
            return;
        };
        state.sequence = sequence;
        let _ = self.0.updates.send(EngineEvent {
            sequence,
            update: EngineUpdate::RestartContinuationChanged {
                session_id: session_id.into(),
                continuation: state.restart_view(session_id),
            },
        });
    }

    pub(super) fn disarm_restart(&self, state: &mut State, session_id: &str) {
        if let Some(offer) = state.restart_offer_mut(session_id) {
            offer.skip_automatic = true;
            if offer.countdown.take().is_some() || offer.attempt.is_some() {
                offer.attempt = None;
                self.publish_restart(state, session_id);
            }
        }
    }

    pub(super) fn remove_restart(&self, state: &mut State, session_id: &str) {
        if state.take_restart_offer(session_id).is_some() && state.restart_ready {
            self.publish_restart(state, session_id);
        }
    }

    pub(super) fn cancel_restart(
        &self,
        state: &State,
        session_id: String,
        turn_id: String,
    ) -> Result<Decision, Refused> {
        state
            .restart_offer(&session_id)
            .filter(|offer| offer.turn_id == turn_id && offer.countdown.is_some())
            .ok_or("No continuation is scheduled for this turn.")?;
        Ok(Decision {
            turn_id: Some(turn_id),
            after: AfterCommit {
                disarm_restart: Some(session_id),
                ..Default::default()
            },
            ..Default::default()
        })
    }

    pub(super) fn prepare_restart(
        &self,
        state: &mut State,
        attempt: Attempt<'_>,
    ) -> Result<Decision, Refused> {
        let Attempt {
            command_id,
            session_id,
            turn_id,
            ticket,
            prepared,
        } = attempt;
        let candidate = state.restart_offer(session_id).filter(|offer| {
            offer.turn_id == turn_id
                && if prepared {
                    offer.attempt.as_deref() == Some(command_id)
                } else {
                    offer.attempt.is_none()
                }
        });
        let Some(offer) = candidate.filter(|_| {
            state.restart_view(session_id).is_some()
                && state.sessions.get(session_id).is_some_and(|session| {
                    Self::restart_provider_matches(&state.providers, session)
                        && session.detail.turns.last().is_some_and(|turn| {
                            turn.id == turn_id && turn.status == TurnStatus::Interrupted
                        })
                })
        }) else {
            return Err("Continuation is no longer available.".into());
        };
        let chain = if let Some(ticket) = ticket {
            let timestamp = now();
            let mut chain = offer.recent_chain(timestamp);
            if !state.auto_continue()
                || offer
                    .countdown
                    .as_ref()
                    .is_none_or(|timer| timer.ticket != ticket)
                || chain.len() >= MAX_ATTEMPTS
            {
                return Err("Automatic continuation is no longer scheduled.".into());
            }
            chain.push(timestamp);
            Some(chain)
        } else {
            None
        };

        let mut decision = self.send_follow_up(
            state,
            session_id.into(),
            PROMPT.into(),
            None,
            Vec::new(),
            FollowUp::UserMessage,
        )?;
        if prepared {
            for change in &mut decision.changes {
                if let EntityUpdate::TurnChanged { turn, .. } = change {
                    turn.automatic_restart_chain = chain;
                    break;
                }
            }
        } else {
            if let Some(offer) = state.restart_offer_mut(session_id) {
                offer.attempt = Some(command_id.into());
                if ticket.is_none() {
                    offer.countdown = None;
                    offer.skip_automatic = true;
                }
            }
            self.publish_restart(state, session_id);
        }
        decision.start = Some(AdmissionPath::RestartContinuation);
        Ok(decision)
    }

    pub(super) fn finish_restart(
        &self,
        state: &mut State,
        session_id: &str,
        receipt: &CommandReceipt,
        ticket: Option<&str>,
    ) {
        let updating = state
            .sessions
            .get(session_id)
            .is_some_and(|session| state.provider_is_updating(&session.summary.provider_instance));
        let Some(offer) = state.restart_offer_mut(session_id) else {
            return;
        };
        let owned = offer.attempt.as_deref() == Some(&receipt.command_id)
            || ticket.is_some_and(|ticket| {
                offer
                    .countdown
                    .as_ref()
                    .is_some_and(|timer| timer.ticket == ticket)
            });
        if receipt.accepted {
            self.remove_restart(state, session_id);
        } else if owned {
            offer.countdown = None;
            offer.attempt = None;
            if !updating {
                offer.skip_automatic = true;
                if let Some(error) = &receipt.error {
                    offer.reason = error.clone();
                }
            }
            self.publish_restart(state, session_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restart_chain_counts_only_attempts_in_the_last_five_minutes() {
        let timestamps = vec![1_000.0, 2_000.0, 3_000.0];
        let offer = Offer::new("turn".into(), timestamps.clone());
        assert_eq!(offer.recent_chain(301_000.0), timestamps);
        assert_eq!(offer.recent_chain(301_001.0), timestamps[1..]);
        assert!(offer.recent_chain(303_001.0).is_empty());
    }
}
