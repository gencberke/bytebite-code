//! A fresh follow-up is a proposal. The journal can still replace a shortcut
//! with a receipt lookup, and the engine rechecks the live target on admission.
use super::{Draft, Mode, Model};
use bytebite_code_contracts::{
    AttachedMessageTarget, Command, InteractionMode, MessageAttachment, QueuedMessage,
    SessionSummary, SteerStatus, TurnOverview, TurnStatus,
};
use std::collections::HashMap;

/// Keep the display name and classification, never file contents or a path.
pub struct DraftFile {
    pub name: String,
    delivery: FileDelivery,
}

#[derive(PartialEq, Eq)]
enum FileDelivery {
    Image,
    Document,
    Unavailable,
}

impl DraftFile {
    pub fn prepared(file: MessageAttachment) -> (String, Self) {
        let delivery = if file.sends_as_image() {
            FileDelivery::Image
        } else {
            FileDelivery::Document
        };
        (
            file.id,
            Self {
                name: file.name,
                delivery,
            },
        )
    }

    pub fn unavailable(name: String) -> Self {
        Self {
            name,
            delivery: FileDelivery::Unavailable,
        }
    }
}

impl Model {
    fn steer_target<'a>(
        &self,
        session: &'a SessionSummary,
        turn: &TurnOverview,
        stopping: bool,
        mut images: impl Iterator<Item = bool>,
    ) -> Option<&'a str> {
        let target = session.steerable_turn_id.as_deref()?;
        let caps = &self.check(&session.provider_instance)?.capabilities;
        if stopping
            || !caps.steering
            || session.steering_unavailable == Some(true)
            || session.latest_turn_status != TurnStatus::Working
            || turn.status != TurnStatus::Working
            || turn.session_id != session.id
            || turn.id != target
            || turn.compaction.is_some()
            || turn
                .work_modes
                .as_ref()
                .is_some_and(|m| m.interaction_mode == InteractionMode::Plan)
            || session
                .latest_steer
                .as_ref()
                .is_some_and(|s| s.turn_id == target && s.status == SteerStatus::Submitting)
            || images.any(|image| !image || !caps.attachments || caps.image_steering != Some(true))
        {
            return None;
        }
        Some(target)
    }

    pub fn queued_steer_target<'a>(
        &self,
        session: &'a SessionSummary,
        turn: &TurnOverview,
        stopping: bool,
        message: &QueuedMessage,
    ) -> Option<&'a str> {
        self.steer_target(
            session,
            turn,
            stopping,
            message
                .attachments
                .iter()
                .flatten()
                .map(MessageAttachment::sends_as_image),
        )
    }

    /// Return the ordinary and modified actions together. A restored file
    /// whose metadata has not arrived yet cannot authorize image steering.
    pub fn follow_up_modes(
        &self,
        session: Option<&SessionSummary>,
        active: Option<&TurnOverview>,
        stopping: bool,
        draft: &Draft,
        files: &HashMap<String, DraftFile>,
    ) -> (Mode, Mode) {
        let Some(turn) = active else {
            let mode = if session.is_some_and(|s| !s.queue.entries.is_empty() || s.queue.paused) {
                Mode::Queue
            } else {
                Mode::Send
            };
            return (mode, mode);
        };
        let images = draft.attachment_ids.iter().map(|id| {
            files
                .get(id)
                .is_some_and(|file| file.delivery == FileDelivery::Image)
        });
        if session
            .and_then(|row| self.steer_target(row, turn, stopping, images))
            .is_none()
        {
            return (Mode::Queue, Mode::Queue);
        }
        if self
            .setting("general.followUpBehavior")
            .and_then(|s| s.as_str())
            == Some("steer")
        {
            (Mode::Steer, Mode::Queue)
        } else {
            (Mode::Queue, Mode::Steer)
        }
    }
}

/// A synchronous view of the destination shown when the user acted.
/// A missing Session must never fall through to starting a new one.
pub enum Destination<'a> {
    New,
    Session {
        summary: &'a SessionSummary,
        active: Option<&'a TurnOverview>,
        stopping_turn_id: Option<String>,
    },
}

impl Model {
    /// Construct only a fresh command. An earlier receipt keeps its original
    /// command and target even if the visible model or capabilities changed.
    pub fn propose_message(
        &self,
        command_id: String,
        draft: &Draft,
        mode: Mode,
        destination: Destination<'_>,
        files: &HashMap<String, DraftFile>,
    ) -> Result<Command, String> {
        let text = draft.outgoing_text();
        let attachment_ids = draft.attachment_ids.clone();
        let skills = (!draft.skills.is_empty()).then(|| draft.skills.clone());
        if text.trim().is_empty() && skills.is_none() && attachment_ids.is_empty() {
            return Err("Write a message before sending.".into());
        }
        let attachments = !attachment_ids.is_empty() || skills.is_some();
        let target = if let Destination::Session {
            summary,
            active,
            stopping_turn_id,
        } = destination
        {
            // A restored image can change Queue into Steer. Never start a
            // fresh Turn on a provisional shortcut. Receipt checks bypass this.
            if active.is_some() {
                for id in &attachment_ids {
                    let file = files
                        .get(id)
                        .ok_or("Wait for the attachments to finish loading.")?;
                    if file.delivery == FileDelivery::Unavailable {
                        return Err("Check the unavailable attachment before sending.".into());
                    }
                }
            }
            let session_id = summary.id.clone();
            if active.is_none() && summary.latest_turn_status.is_active()
                || active.is_some_and(|turn| turn.session_id != session_id)
            {
                return Err("The active turn is changing. Try again.".into());
            }
            if let Some(fork) = &summary.fork
                && summary.provider_conversation_reference.is_none()
                && self
                    .session(&fork.source_id)
                    .is_some_and(|source| source.latest_turn_status.is_active())
            {
                return Err(
                    "Wait for the source session to finish its turn before sending.".into(),
                );
            }
            if summary.fork.is_some()
                && summary.provider_conversation_reference.is_none()
                && (active.is_some() || !summary.queue.entries.is_empty() || summary.queue.paused)
            {
                return Err("Wait for the fork to connect before sending more work.".into());
            }
            let (primary, modified) = self.follow_up_modes(
                Some(summary),
                active,
                stopping_turn_id.is_some(),
                draft,
                files,
            );
            if (mode != primary && mode != modified)
                || stopping_turn_id
                    .as_ref()
                    .is_some_and(|stop| active.is_none_or(|turn| &turn.id != stop))
            {
                return Err("Delivery changed. Review the draft and try again.".into());
            }
            match mode {
                Mode::Steer => {
                    let expected_turn_id = active.ok_or("This turn has ended.")?.id.clone();
                    let expected_provider_instance = summary.provider_instance.clone();
                    if attachment_ids.is_empty() {
                        return Ok(Command::SteerTurn {
                            command_id,
                            session_id,
                            expected_turn_id,
                            expected_provider_instance,
                            text,
                            skills,
                        });
                    }
                    AttachedMessageTarget::Steer {
                        session_id,
                        expected_turn_id,
                        expected_provider_instance,
                    }
                }
                Mode::Queue => {
                    let model_selection = summary
                        .next_model_selection
                        .as_ref()
                        .unwrap_or(&summary.latest_model_selection)
                        .clone();
                    if !attachments {
                        return Ok(Command::QueueMessage {
                            command_id,
                            stopping_turn_id,
                            session_id,
                            text,
                            model_selection,
                        });
                    }
                    AttachedMessageTarget::Queue {
                        stopping_turn_id,
                        session_id,
                        model_selection,
                    }
                }
                Mode::Send => {
                    if !attachments {
                        return Ok(Command::SendMessage {
                            command_id,
                            session_id,
                            text,
                        });
                    }
                    AttachedMessageTarget::Session { session_id }
                }
            }
        } else {
            if mode != Mode::Send {
                return Err("Delivery changed. Review the draft and try again.".into());
            }
            let draft = self
                .snapshot
                .draft
                .as_ref()
                .ok_or("Choose a provider to start a session.")?;
            let expected_draft_revision = Some(draft.work_mode_revision.clone());
            if !attachments {
                return Ok(Command::StartSession {
                    command_id,
                    text,
                    expected_draft_revision,
                });
            }
            AttachedMessageTarget::Draft {
                expected_draft_revision,
            }
        };
        Ok(Command::SubmitAttachedMessage {
            command_id,
            target,
            text,
            attachment_ids,
            skills,
        })
    }
}
