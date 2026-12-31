//! Choices for work an engine restart or a usage limit interrupted. The window
//! alert and the conversation can show the same offer, so both share one hold.
use crate::connection::Model;
use bytebite_code_contracts::{
    Command, CommandReceipt, RestartContinuation, SessionLimit, TurnStatus,
};
use std::collections::HashMap;

#[derive(Clone, PartialEq)]
pub enum Offer {
    Restart(RestartContinuation),
    Limit(SessionLimit, f64),
}

#[derive(Clone, PartialEq)]
pub struct Target {
    pub epoch: String,
    pub session: String,
    pub offer: Offer,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Choice {
    Resume,
    Schedule,
    Cancel,
}

impl Target {
    pub fn current(&self, model: &Model) -> bool {
        let snapshot = &model.snapshot;
        if self.epoch != snapshot.epoch
            || snapshot.runtime_recovery_error.is_some()
            || snapshot.storage.as_ref().is_some_and(|s| s.error.is_some())
        {
            return false;
        }
        let Some(row) = model.session(&self.session).filter(|r| r.archive.is_none()) else {
            return false;
        };
        match &self.offer {
            Offer::Restart(offer) => {
                row.latest_turn_status == TurnStatus::Interrupted
                    && offer.session_id == self.session
                    && snapshot.restart_continuations.contains(offer)
            }
            Offer::Limit(limit, _) => {
                row.latest_turn_status == TurnStatus::Failed && row.limit.as_deref() == Some(limit)
            }
        }
    }

    pub fn permits(&self, choice: Choice, now: i64) -> bool {
        match (&self.offer, choice) {
            (Offer::Restart(r), Choice::Resume) => {
                r.can_continue && r.auto_continue_at.is_none_or(|at| at > now as f64)
            }
            (Offer::Restart(r), Choice::Cancel) => r.auto_continue_at.is_some(),
            (Offer::Restart(_), Choice::Schedule) => false,
            (Offer::Limit(_, _), Choice::Resume) => true,
            (Offer::Limit(l, _), Choice::Cancel) => l.auto_resume_at_ms.is_some(),
            (Offer::Limit(l, settled), Choice::Schedule) => {
                l.auto_resume_at_ms.is_none()
                    && l.resets_at_ms
                        .is_some_and(|at| at > *settled && at > now as f64)
            }
        }
    }

    pub fn command(&self, current: &Target, choice: Choice, now: i64) -> Option<Command> {
        if self != current || !self.permits(choice, now) {
            return None;
        }
        let session_id = self.session.clone();
        let command_id = uuid::Uuid::new_v4().to_string();
        Some(match (&self.offer, choice) {
            (Offer::Restart(r), Choice::Resume) => Command::ContinueInterruptedTurn {
                command_id,
                session_id,
                turn_id: r.turn_id.clone(),
            },
            (Offer::Restart(r), Choice::Cancel) => Command::CancelRestartContinuation {
                command_id,
                session_id,
                turn_id: r.turn_id.clone(),
            },
            (Offer::Restart(_), Choice::Schedule) => return None,
            (Offer::Limit(l, _), Choice::Resume) => Command::ResumeLimitedTurn {
                command_id,
                session_id,
                turn_id: l.turn_id.clone(),
            },
            (Offer::Limit(l, _), _) => Command::SetLimitAutoResume {
                command_id,
                session_id,
                turn_id: l.turn_id.clone(),
                enabled: choice == Choice::Schedule,
            },
        })
    }
}

#[derive(Default)]
pub struct Restarts {
    pending: HashMap<String, Target>,
}

impl Restarts {
    pub fn busy(&self, target: &Target) -> bool {
        self.pending.values().any(|p| p == target)
    }

    pub fn begin(&mut self, token: String, target: Target) {
        self.pending.insert(token, target);
    }

    pub fn retain_current(&mut self, model: &Model) {
        self.pending.retain(|_, target| target.current(model));
    }

    // An acceptance can precede the engine update. Keep both surfaces locked
    // until the reviewed state changes. A refusal allows a fresh click.
    pub fn receipt(&mut self, token: &str, result: &Result<CommandReceipt, String>) {
        if !matches!(result, Ok(r) if r.accepted && r.command_id == token) {
            self.pending.remove(token);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn interrupted(at: Option<f64>) -> Target {
        Target {
            epoch: "epoch".into(),
            session: "session".into(),
            offer: Offer::Restart(RestartContinuation {
                session_id: "session".into(),
                turn_id: "turn".into(),
                reason: "Interrupted".into(),
                can_continue: true,
                auto_continue_at: at,
            }),
        }
    }

    #[test]
    fn only_an_explicit_choice_for_the_same_live_offer_can_resume_or_cancel() {
        let shown = interrupted(Some(10_000.));
        assert!(matches!(shown.command(&shown,Choice::Cancel,100),
            Some(Command::CancelRestartContinuation {session_id, turn_id, ..}) if session_id == "session" && turn_id == "turn"));
        assert!(matches!(
            shown.command(&shown, Choice::Resume, 100),
            Some(Command::ContinueInterruptedTurn { .. })
        ));
        assert!(shown.command(&shown, Choice::Resume, 10_000).is_none());
        let manual = interrupted(None);
        assert!(manual.command(&manual, Choice::Cancel, 100).is_none());
        assert!(matches!(
            manual.command(&manual, Choice::Resume, 10_000),
            Some(Command::ContinueInterruptedTurn { .. })
        ));
        let mut replaced = shown.clone();
        let Offer::Restart(r) = &mut replaced.offer else {
            unreachable!()
        };
        r.turn_id = "new".into();
        for current in [
            manual,
            replaced,
            interrupted(Some(20_000.)),
            Target {
                epoch: "other".into(),
                ..shown.clone()
            },
            Target {
                session: "other".into(),
                ..shown.clone()
            },
        ] {
            assert!(shown.command(&current, Choice::Resume, 100).is_none());
            assert!(shown.command(&current, Choice::Cancel, 100).is_none());
        }
        let mut preparing = shown.clone();
        let Offer::Restart(r) = &mut preparing.offer else {
            unreachable!()
        };
        r.can_continue = false;
        assert!(preparing.command(&preparing, Choice::Resume, 100).is_none());
        assert!(preparing.command(&preparing, Choice::Cancel, 100).is_some());
    }

    #[test]
    fn both_surfaces_wait_for_the_update_on_success_and_unlock_on_refusal() {
        let mut actions = Restarts::default();
        let shown = interrupted(Some(10_000.));
        let receipt = |accepted| {
            Ok(CommandReceipt {
                command_id: "cancel".into(),
                provider_profile_id: None,
                project_id: None,
                session_id: Some("session".into()),
                turn_id: Some("turn".into()),
                accepted,
                error: None,
                archive_blocker: None,
                refusal: None,
            })
        };
        actions.pending.insert("cancel".into(), shown.clone());
        actions.receipt("other", &Err("Offline".into()));
        assert!(actions.busy(&shown));
        actions.receipt("cancel", &receipt(false));
        assert!(!actions.busy(&shown));
        actions.pending.insert("cancel".into(), shown.clone());
        actions.receipt("cancel", &receipt(true));
        assert!(actions.busy(&shown));
        assert!(!actions.busy(&interrupted(None)));
    }

    #[test]
    fn resume_at_reset_never_sends_a_message_and_an_old_click_cannot_toggle_a_new_schedule() {
        let limited = |reset, armed| Target {
            epoch: "epoch".into(),
            session: "session".into(),
            offer: Offer::Limit(
                SessionLimit {
                    turn_id: "turn".into(),
                    resets_at_ms: reset,
                    auto_resume_at_ms: armed,
                    obstacle: None,
                },
                500.,
            ),
        };
        let waiting = limited(Some(2000.), None);
        let armed = limited(Some(2000.), Some(2000.));
        assert!(matches!(
            waiting.command(&waiting, Choice::Schedule, 1000),
            Some(Command::SetLimitAutoResume { enabled: true, .. })
        ));
        assert!(matches!(
            armed.command(&armed, Choice::Cancel, 1000),
            Some(Command::SetLimitAutoResume { enabled: false, .. })
        ));
        assert!(matches!(
            armed.command(&armed, Choice::Resume, 1000),
            Some(Command::ResumeLimitedTurn { .. })
        ));
        assert!(waiting.command(&armed, Choice::Resume, 1000).is_none());
        assert!(waiting.command(&waiting, Choice::Schedule, 2000).is_none());
        assert!(armed.command(&waiting, Choice::Cancel, 1000).is_none());
        for target in [armed, limited(None, None), limited(Some(499.), None)] {
            assert!(target.command(&target, Choice::Schedule, 100).is_none());
        }
    }
}
