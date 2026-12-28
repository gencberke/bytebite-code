//! A manual retry owns its command and attachment copies for the life of
//! this pane. It never submits, settles, or subtracts from the composer.
use super::*;
use bytebite_code_contracts::{
    MessageAttachment, ProviderUpdateState, RequestStatus, SessionControl, TurnOrigin,
};
use bytebite_code_engine::{Engine, LocalTarget};
use gpui_component::WindowExt;

#[derive(Default)]
pub(super) struct State {
    preparing: Option<String>,
    accepted: Option<String>,
    pending: Option<Box<Pending>>,
}

#[derive(Clone, PartialEq)]
struct Target {
    epoch: String,
    provider: String,
    workspace: String,
    observed: LocalTarget,
    modes: WorkModes,
    message: HistoryItem,
}

impl Target {
    fn from_control(control: &SessionControl) -> Option<Self> {
        let turn = control.latest_turn.as_ref()?;
        let message = turn.user_message.as_ref()?;
        let row = &control.summary;
        let modes = row.next_work_modes.as_ref().or(turn.work_modes.as_ref())?;
        if turn.status != TurnStatus::Failed
            || turn.error.is_none()
            || turn.limit.is_some()
            || turn.origin != TurnOrigin::User
            || turn.compaction.is_some()
            || control.runtime_present
            || turn.text_only_retry == Some(false)
            || turn.session_id != control.session_id
            || message.session_id != turn.session_id
            || message.turn_id != turn.id
            || message.kind != ItemKind::UserMessage
            || !message.completed
            || message.sender_session_id.is_some()
            || message.child_request.is_some()
            || message.child_item_id.is_some()
            || message.attachments.as_ref().is_some_and(|a| a.len() > 100)
            || control
                .pending_requests
                .iter()
                .any(|r| r.status == RequestStatus::Pending)
            || control.restart_continuation.is_some()
            || control.waiting_for_background_tasks == Some(true)
        {
            return None;
        }
        let target = Self {
            epoch: control.epoch.clone(),
            provider: control.summary.provider_instance.clone(),
            workspace: control.summary.workspace.clone(),
            observed: LocalTarget::message(&control.epoch, row, Some(turn))?,
            modes: modes.clone(),
            message: message.clone(),
        };
        target.matches(&control.summary).then_some(target)
    }

    fn matches(&self, row: &SessionSummary) -> bool {
        row.id == self.message.session_id
            && row.provider_instance == self.provider
            && row.workspace == self.workspace
            && self.message.skills.iter().flatten().all(|skill| {
                skill.workspace == row.workspace && skill.provider_instance == row.provider_instance
            })
            && row.latest_turn_status == TurnStatus::Failed
            && row.limit.is_none()
            && row.archive.is_none()
            && row.side_chat_parent_id.is_none()
            && row.continuation_unavailable_reason.is_none()
            && row.pending_requests == 0
            && row.queue.entries.is_empty()
            && !row.queue.paused
    }

    fn prepare(&self, engine: Engine) -> Result<Prepared, String> {
        let message = &self.message;
        let text = if message.text.complete {
            message.text.clone()
        } else {
            History::expand(&engine, &self.epoch, &message.session_id, &message.text)?
        };
        if !text.complete || text.preview.len().to_string() != text.byte_length {
            return Err("The original message could not be read in full.".into());
        }
        let mut prepared = Prepared {
            engine,
            session: message.session_id.clone(),
            text: text.preview,
            files: vec![],
        };
        for file in message.attachments.iter().flatten() {
            let copy = prepared.engine.prepare_saved_attachment(
                &message.session_id,
                &message.id,
                &file.id,
            )?;
            prepared.files.push(copy);
        }
        // A new Turn, mode or queue can arrive while attachment copies are made.
        let current = prepared
            .engine
            .read_session_control(&message.session_id)
            .map_err(|e| e.message)?;
        if Self::from_control(&current).as_ref() != Some(self) {
            return Err("This session changed. Review the latest turn before sending.".into());
        }
        Ok(prepared)
    }
}

// Only a committed send transfers these handles to a history item. The
// engine's cleanup skips all handles already bound to messages or queues.
struct Prepared {
    engine: Engine,
    session: String,
    text: String,
    files: Vec<MessageAttachment>,
}

impl Drop for Prepared {
    fn drop(&mut self) {
        if self.files.is_empty() {
            return;
        }
        let engine = self.engine.clone();
        let session = self.session.clone();
        let files = std::mem::take(&mut self.files);
        let cleanup = move || {
            for file in files {
                let _ = engine.remove_draft_attachment(Some(&session), &file.id);
            }
        };
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn_blocking(cleanup);
        } else {
            cleanup();
        }
    }
}

// A lost reply never authorizes a fresh command. Only the same user action
// in the same pane can submit this exact command again, with its old guard.
struct Pending {
    turn: String,
    observed: LocalTarget,
    command: Command,
    copies: Prepared,
}

impl Pending {
    fn new(target: Target, mut copies: Prepared) -> Self {
        let skills = target.message.skills.filter(|skills| !skills.is_empty());
        let command = delivery::follow_up(
            id(),
            copies.session.clone(),
            std::mem::take(&mut copies.text),
            copies.files.iter().map(|file| file.id.clone()).collect(),
            skills,
        );
        Self {
            turn: target.message.turn_id,
            observed: target.observed,
            command,
            copies,
        }
    }
}

impl Tab {
    // Normal Send or a new Try again supersedes a previous uncertain try.
    // In-flight messages block both paths through tab.sending.
    pub(in crate::desktop) fn supersede_retry(&mut self) {
        self.conversation.retry.pending = None;
        self.conversation.retry.preparing = None;
    }

    pub(in crate::desktop) fn retry_receipt(
        &mut self,
        token: &str,
        result: &Result<CommandReceipt, String>,
    ) -> bool {
        let retry = &mut self.conversation.retry;
        let Some(pending) = retry.pending.as_mut().filter(|p| p.command.id() == token) else {
            return false;
        };
        self.sending = None;
        let Some(receipt) = result.as_ref().ok().filter(|r| {
            r.command_id == token
                && r.session_id
                    .as_ref()
                    .is_none_or(|id| id == &pending.copies.session)
                && (!r.accepted || r.session_id.is_some())
        }) else {
            self.fault = Some("Delivery unconfirmed. Try again repeats the same message.".into());
            return true;
        };
        if receipt.accepted {
            pending.copies.files.clear();
            retry.accepted = Some(std::mem::take(&mut pending.turn));
            self.fault = None;
        } else {
            self.fault = Some(
                receipt
                    .error
                    .clone()
                    .unwrap_or_else(|| "Your message was not accepted.".into()),
            );
        }
        retry.pending = None;
        true
    }
}

impl Desktop {
    fn dispatch_retry(&mut self, key: TabId, pending: Box<Pending>, repeating: bool, cx: &mut Cx) {
        let sent = self.send_observed(pending.command.clone(), Some(pending.observed.clone()), cx);
        let tab = self.tabs.get_mut(&key).unwrap();
        if sent {
            tab.sending = Some(pending.command.id().to_owned());
            tab.fault = None;
            tab.list.scroll_to_end();
        }
        if sent || repeating {
            tab.conversation.retry.pending = Some(pending);
        }
        cx.notify();
    }

    fn retry_target(&self, key: TabId, cx: &Cx) -> Option<Target> {
        let tab = self.tabs.get(&key)?;
        let row = self.summary(key)?;
        let snapshot = &self.model.snapshot;
        if !self.online
            || self.closing()
            || self.covered()
            || self.storage_unavailable()
            || snapshot.runtime_recovery_error.is_some()
            || self.is_side(key)
            || !self.active_conversation(key)
            || self.pages.is_expanded()
            || self.attachment_open()
            || self.popover.is_some()
            || self.checkout.is_some()
            || tab.archive.is_some()
            || tab.opening.is_some()
            || tab.sending.is_some()
            || tab.uncertain
            || tab.pending_branch.is_some()
            || tab.intake.busy()
            || tab.conversation.queue.busy()
            || tab.conversation.passage.is_some()
            || tab.input.read(cx).is_composing()
            || tab.media.read(cx).gallery_open()
            || self.configuration.blocked(Some(&row.id)).is_some()
            || snapshot.provider_updates.entries.iter().any(|e| {
                e.provider_instance == row.provider_instance
                    && e.state == ProviderUpdateState::Updating
            })
        {
            return None;
        }
        let control = &tab.history.as_ref()?.control;
        let target = Target::from_control(control)?;
        (target.epoch == snapshot.epoch
            && target.matches(row)
            && LocalTarget::message(&target.epoch, row, control.latest_turn.as_ref()).as_ref()
                == Some(&target.observed)
            && self.work_modes(key).as_ref() == Some(&target.modes)
            && tab.conversation.retry.accepted.as_ref() != Some(&target.message.turn_id))
        .then_some(target)
    }

    pub(super) fn try_again(
        &self,
        key: TabId,
        turn: &TurnOverview,
        cx: &Cx,
    ) -> Option<Stateful<Div>> {
        if turn.status != TurnStatus::Failed
            || self.tabs[&key].conversation.retry.preparing.is_some()
        {
            return None;
        }
        let target = self.retry_target(key, cx)?;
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
        let generation = self.tabs[&key].generation;
        let button = button(
            format!("retry-turn-{key}-{}", turn.id),
            "Try again",
            transcript(self.palette),
            cx,
            move |this, w, cx| this.retry_message(key, generation, &target, w, cx),
        )
        .self_start();
        #[cfg(feature = "driver")]
        let button = button
            .relative()
            .child(crate::desktop::acceptance::retry_target(key));
        Some(button)
    }

    fn retry_message(
        &mut self,
        key: TabId,
        generation: u64,
        target: &Target,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if self.retry_target(key, cx).as_ref() != Some(target)
            || window.has_active_dialog(cx)
            || self.tabs[&key].generation != generation
            || self.tabs[&key].conversation.retry.preparing.is_some()
        {
            return;
        }
        if self.tabs[&key].saving.is_some() && !self.persist(key) {
            cx.notify();
            return;
        }
        let previous = self
            .tabs
            .get_mut(&key)
            .unwrap()
            .conversation
            .retry
            .pending
            .take();
        if let Some(pending) = previous.filter(|p| p.turn == target.message.turn_id) {
            self.dispatch_retry(key, pending, true, cx);
            return;
        }
        let token = id();
        self.tabs
            .get_mut(&key)
            .unwrap()
            .conversation
            .retry
            .preparing = Some(token.clone());
        let engine = self.host.engine.clone();
        let target = target.clone();
        let job = tokio::task::spawn_blocking({
            let source = target.clone();
            move || source.prepare(engine)
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = job
                .await
                .map_err(|_| "Could not prepare the message.".to_string())
                .and_then(|value| value);
            let _ = this.update_in(cx, |this, w, cx| {
                let Some(tab) = this
                    .tabs
                    .get_mut(&key)
                    .filter(|tab| tab.conversation.retry.preparing.as_ref() == Some(&token))
                else {
                    return;
                };
                tab.conversation.retry.preparing = None;
                cx.notify();
                if tab.generation != generation
                    || this.retry_target(key, cx).as_ref() != Some(&target)
                    || w.has_active_dialog(cx)
                {
                    return;
                }
                match result {
                    Ok(prepared) => this.dispatch_retry(
                        key,
                        Box::new(Pending::new(target, prepared)),
                        false,
                        cx,
                    ),
                    Err(error) => this.tabs.get_mut(&key).unwrap().fault = Some(error),
                }
            });
        })
        .detach();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
