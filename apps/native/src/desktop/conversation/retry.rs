//! A manual retry owns its command and attachment copies for the life of
//! this pane. It never submits, settles, or subtracts from the composer.
use super::*;
use bytebite_code_contracts::ProviderUpdateState;
use bytebite_code_native_client::{
    connection::CommandOutcome,
    workspace_access::{
        LocalTarget,
        retry::{Resolution, Retry as Pending, Target},
    },
};
use gpui_component::WindowExt;

#[derive(Default)]
pub(super) struct State {
    pub(super) preparing: Option<sent::CopyJob>,
    accepted: Option<String>,
    pending: Option<Box<Pending>>,
}

impl State {
    pub(super) fn blocks_recall(&self, turn: &str) -> bool {
        self.preparing.is_some()
            || self.pending.as_ref().is_some_and(|p| p.turn() == turn)
            || self.accepted.as_deref() == Some(turn)
    }
}

impl Conversation {
    pub(in crate::desktop) fn retry_preparing(&self) -> bool {
        self.conversation.retry.preparing.is_some()
    }

    // Normal Send or a new Try again supersedes a previous uncertain try.
    // In-flight messages block both paths through tab.sending.
    pub(in crate::desktop) fn supersede_retry(&mut self) {
        self.conversation.retry.pending = None;
        self.conversation.retry.preparing = None;
    }

    pub(in crate::desktop) fn retry_receipt(
        &mut self,
        token: &str,
        outcome: Option<&CommandOutcome>,
    ) -> bool {
        let retry = &mut self.conversation.retry;
        let Some(pending) = retry.pending.as_mut().filter(|p| p.token() == token) else {
            return false;
        };
        self.sending = None;
        match outcome.map(|result| pending.confirm(result)) {
            Some(Resolution::Accepted) => {
                retry.accepted = Some(pending.turn().to_owned());
                self.fault = None;
            }
            Some(Resolution::Refused(error)) => self.fault = Some(error),
            Some(Resolution::Unconfirmed) | None => {
                self.fault =
                    Some("Delivery unconfirmed. Try again checks the earlier delivery.".into());
                return true;
            }
        }
        retry.pending = None;
        true
    }
    fn dispatch_retry(
        &mut self,
        mut pending: Box<Pending>,
        repeating: bool,
        window: &Window,
        cx: &mut ViewCx,
    ) {
        let sent = self.services.submissions.read(cx).retry(&mut pending);
        if !sent {
            self.services.notices.show(
                if repeating {
                    "The engine is busy or disconnected. Could not check delivery.".into()
                } else {
                    "The engine is busy or disconnected. Nothing was sent.".into()
                },
                cx,
            );
        }
        if sent {
            self.sending = Some(pending.token().to_owned());
            self.fault = None;
            if !repeating {
                self.jump_latest(window, cx);
            }
        }
        if sent || repeating {
            self.conversation.retry.pending = Some(pending);
        }
        self.changed(cx);
    }

    fn retry_target(&self, cx: &App) -> Option<Target> {
        let row = self.summary(cx)?;
        let state = self.state(cx);
        let model = self.services.model.read(cx);
        let snapshot = &model.snapshot;
        let submissions = self.services.submissions.read(cx);
        if !submissions.online
            || submissions.closing()
            || state.covered()
            || state.attachment
            || state.popover.is_some()
            || state.checkout
            || model.storage_unavailable()
            || snapshot.runtime_recovery_error.is_some()
            || self.is_side(cx)
            || !self.active_conversation(cx)
            || self.pages.read(cx).is_expanded()
            || self.archive.is_some()
            || self.opening.is_some()
            || self.sending.is_some()
            || self.uncertain
            || self.recalling()
            || self.pending_branch.is_some()
            || self.intake.busy()
            || self.conversation.queue.busy()
            || self.conversation.passage.is_some()
            || self.input.read(cx).is_composing()
            || self.media.read(cx).gallery_open()
            || submissions.configuration.blocked(Some(&row.id)).is_some()
            || snapshot.provider_updates.entries.iter().any(|e| {
                e.provider_instance == row.provider_instance
                    && e.state == ProviderUpdateState::Updating
            })
        {
            return None;
        }
        let control = &self.history.as_ref()?.control;
        let target = Target::from_control(control)?;
        (target.epoch == snapshot.epoch
            && target.matches(row)
            && LocalTarget::message(&target.epoch, row, control.latest_turn.as_ref()).as_ref()
                == Some(&target.observed)
            && self.work_modes(cx).as_ref() == Some(&target.modes)
            && self.conversation.retry.accepted.as_ref() != Some(&target.message.turn_id))
        .then_some(target)
    }
    pub(super) fn try_again(&self, turn: &TurnOverview, cx: &ViewCx) -> Option<Stateful<Div>> {
        let key = self.key;
        if turn.status != TurnStatus::Failed || self.conversation.retry.preparing.is_some() {
            return None;
        }
        if self.is_side(cx) {
            let p = transcript(Palette::current(cx));
            return Some(notices::outlined(self.side_try_again(turn, p, cx)?, p));
        }
        let target = self.retry_target(cx)?;
        if target.message.turn_id != turn.id
            || target.message.session_id != turn.session_id
            || !turn.user_message.as_ref().is_some_and(|item| {
                item.id == target.message.id
                    && item.turn_id == target.message.turn_id
                    && item.session_id == target.message.session_id
                    && item.text.text_ref == target.message.text.text_ref
                    && item.attachments == target.message.attachments
                    && item.skills == target.message.skills
            })
        {
            return None;
        }
        let generation = self.generation;
        let p = transcript(Palette::current(cx));
        let button = button(
            format!("retry-turn-{key}-{}", turn.id),
            "Try again",
            p,
            cx,
            move |this, w, cx| this.retry_message(generation, &target, w, cx),
        );
        let button = notices::outlined(button, p);
        #[cfg(feature = "driver")]
        let button = button
            .relative()
            .child(crate::desktop::acceptance::retry_target(key));
        Some(button)
    }
    fn retry_message(
        &mut self,
        generation: u64,
        target: &Target,
        window: &mut Window,
        cx: &mut ViewCx,
    ) {
        if self.retry_target(cx).as_ref() != Some(target)
            || window.has_active_dialog(cx)
            || self.generation != generation
            || self.retry_preparing()
        {
            return;
        }
        if self.saving.pending() && !self.persist(cx) {
            self.changed(cx);
            return;
        }
        let previous = self.conversation.retry.pending.take();
        if let Some(pending) = previous.filter(|p| p.turn() == target.message.turn_id) {
            self.dispatch_retry(pending, true, window, cx);
            return;
        }
        let engine = self.workspace.clone();
        let target = Arc::new(target.clone());
        let source = target.clone();
        let job = sent::CopyJob::start(
            window,
            cx,
            move |cancelled| source.prepare(engine, cancelled),
            move |this: &mut Self, result, w, cx| {
                this.conversation.retry.preparing = None;
                this.changed(cx);
                if this.generation != generation
                    || this.session.as_ref() != Some(&target.message.session_id)
                    || this.services.model.read(cx).snapshot.epoch != target.epoch
                {
                    return;
                }
                if this.retry_target(cx).as_ref() != Some(target.as_ref())
                    || w.has_active_dialog(cx)
                {
                    let latest = this
                        .history
                        .as_ref()
                        .and_then(|h| h.control.latest_turn.as_ref());
                    if latest.is_some_and(|turn| {
                        turn.id == target.message.turn_id && turn.status == TurnStatus::Failed
                    }) {
                        this.fault.get_or_insert_with(|| {
                            "Message not sent. Review the conversation and try again.".into()
                        });
                    }
                    return;
                }
                match result {
                    Ok(prepared) => this.dispatch_retry(Box::new(prepared), false, w, cx),
                    Err(error) => this.fault = Some(error),
                }
            },
        );
        self.conversation.retry.preparing = Some(job);
        self.changed(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::SessionControl;
    use serde_json::json;

    fn failed() -> SessionControl {
        let text = json!({"preview":"hello","complete":true,"byteLength":"5","textRef":{"id":"msg","revision":"3"}});
        serde_json::from_value(json!({
            "epoch":"current","sequence":13,"sessionId":"s","runtimePresent":false,"pendingRequests":[],
            "summary":{
                "id":"s","title":"Current","workspace":"workspace","provider":"test","providerInstance":"test",
                "createdAtMs":0,"lastActivityAtMs":0,"latestTurnStatus":"failed",
                "latestModelSelection":{"provider":"test","model":"test"},"pendingRequests":0
            },
            "latestTurn":{
                "id":"failed","sessionId":"s","position":1,"origin":"user","status":"failed",
                "startedAtMs":1,"modelProvider":text,"modelId":text,"runtimeMode":text,"error":text,
                "workModes":{"runtimeMode":"read-only","interactionMode":"default"},
                "itemCount":1,"requestCount":0,"noticeCount":0,"planCount":0,
                "hasUnfinishedContent":false,"hasUnfinishedMessageContent":false,
                "userMessage":{"id":"m","sessionId":"s","turnId":"failed","kind":"userMessage",
                    "position":0,"createdAtMs":1,"completed":true,"text":text,
                    "attachments":[{"id":"saved","name":"original","kind":"text","mimeType":"text/plain","sizeBytes":1}]}
            }
        })).unwrap()
    }

    #[::core::prelude::v1::test]
    fn retry_uses_the_current_next_message_settings_and_refuses_a_late_change() {
        let mut control = failed();
        let original = Target::from_control(&control).unwrap();
        control.summary.next_work_modes = Some(WorkModes {
            runtime_mode: "full-access".into(),
            ..original.modes.clone()
        });
        let mut next = control.summary.latest_model_selection.clone();
        next.model = "another-model".into();
        control.summary.next_model_selection = Some(next);
        let reviewed = Target::from_control(&control).unwrap();
        assert_eq!(reviewed.modes.runtime_mode, "full-access");
        assert_ne!(reviewed.observed, original.observed);
        control.summary.next_model_selection = None;
        let changed = Target::from_control(&control).unwrap();
        assert_ne!(reviewed.observed, changed.observed);
        assert_eq!(reviewed.message, changed.message);
    }

    #[::core::prelude::v1::test]
    fn only_the_same_failed_user_message_with_the_same_authority_can_be_retried() {
        let control = failed();
        let target = Target::from_control(&control).unwrap();
        assert_eq!(target.message.attachments.as_ref().unwrap()[0].id, "saved");
        for case in 0..10 {
            let mut changed = control.clone();
            let turn = changed.latest_turn.as_mut().unwrap();
            match case {
                0 => changed.summary.queue.paused = true,
                1 => changed.summary.pending_requests = 1,
                2 => turn.status = TurnStatus::Interrupted,
                3 => turn.user_message.as_mut().unwrap().turn_id = "previous".into(),
                4 => changed.epoch = "new".into(),
                5 => {
                    changed.summary.next_work_modes = Some(WorkModes {
                        runtime_mode: "full-access".into(),
                        ..target.modes.clone()
                    })
                }
                6 => turn.user_message.as_mut().unwrap().attachments = None,
                7 => changed.summary.id = "other".into(),
                8 => turn.user_message.as_mut().unwrap().text.text_ref.revision = "4".into(),
                _ => changed.summary.provider_instance = "other".into(),
            }
            assert!(Target::from_control(&changed).as_ref() != Some(&target));
        }
    }
}
