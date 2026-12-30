//! Save the exact operation before dispatch. A lost receipt never turns into
//! an implicit replay and a late receipt may only change its originating tab.
use super::*;
use bytebite_code_native_client::workspace_access::LocalTarget;
mod attachments;
pub(super) use attachments::receipt_hints;
pub(super) mod stop;

const SAVE_FAILURE: &str = "Could not save draft changes. ";

/// A completed debounce timer does not imply a successful write.
#[derive(Default)]
pub(super) enum DraftSave {
    #[default]
    Saved,
    Scheduled {
        _timer: Task<()>,
    },
    Failed,
}

impl DraftSave {
    pub(super) fn pending(&self) -> bool {
        !matches!(self, Self::Saved)
    }
}

pub(super) use edits::Mode;

/// Only a proven acceptance can replace editor text. Leave the original
/// send pending until its marked input has committed or been cancelled.
pub(super) struct Deferred {
    outcome: crate::connection::CommandOutcome,
    blocked: TabId,
    _events: gpui::Subscription,
    _changed: gpui::Subscription,
    _released: gpui::Subscription,
}

pub(super) fn follow_up(
    command_id: String,
    session_id: String,
    text: String,
    attachment_ids: Vec<String>,
    skills: Option<Vec<bytebite_code_contracts::SkillSelection>>,
) -> Command {
    if attachment_ids.is_empty() && skills.is_none() {
        Command::SendMessage {
            command_id,
            session_id,
            text,
        }
    } else {
        Command::SubmitAttachedMessage {
            command_id,
            target: AttachedMessageTarget::Session { session_id },
            text,
            attachment_ids,
            skills,
        }
    }
}

impl Desktop {
    pub(super) fn schedule_save(&mut self, key: TabId, window: &mut Window, cx: &mut Cx) {
        let timer = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(110))
                .await;
            let _ = this.update_in(cx, |this, _, cx| {
                let warned = this
                    .notice
                    .as_deref()
                    .is_some_and(|s| s.starts_with(SAVE_FAILURE));
                if this.tabs.contains_key(&key) && (!this.persist(key) || warned) {
                    cx.notify();
                }
                if key == this.active
                    && this.tabs.get(&key).is_some_and(|tab| {
                        tab.session.is_none()
                            && tab.draft == Draft::default()
                            && !tab.saving.pending()
                    })
                {
                    this.sync_initial_provider(cx);
                }
            });
        });
        if let Some(tab) = self.tabs.get_mut(&key) {
            tab.saving = DraftSave::Scheduled { _timer: timer };
        }
    }

    pub(super) fn persist(&mut self, key: TabId) -> bool {
        if self.is_side(key) {
            return true;
        }
        let Some(tab) = self.tabs.get_mut(&key) else {
            return false;
        };
        if tab.archive.is_some() {
            return true;
        }
        // A controls-only tab has no edit to flush. In particular a late
        // first receipt must merge against the stored destination, not this
        // placeholder. The client also rejects writes through this handle.
        if !tab.editor.loaded() {
            return !tab.saving.pending() && tab.draft == Draft::default();
        }
        if let Err(error) = self.composers.edit(&tab.editor, &tab.draft) {
            tab.saving = DraftSave::Failed;
            self.notice = Some(format!("{SAVE_FAILURE}{error}"));
            return false;
        }
        tab.saving = DraftSave::Saved;
        if self
            .notice
            .as_deref()
            .is_some_and(|s| s.starts_with(SAVE_FAILURE))
            && !self.tabs.values().any(|tab| tab.saving.pending())
        {
            self.notice = None;
        }
        true
    }

    pub(super) fn flush_drafts(&mut self) -> bool {
        let mut saved = true;
        for key in self.layout.keys() {
            // Try every modified tab even if another write failed.
            if self.tabs.get(&key).is_some_and(|tab| tab.saving.pending()) {
                saved &= self.persist(key);
            }
        }
        saved
    }

    pub(super) fn mode(&self, key: TabId, alternate: bool) -> Mode {
        let tab = &self.tabs[&key];
        let Some(turn) = tab.active_turn() else {
            if self
                .summary(key)
                .is_some_and(|s| !s.queue.entries.is_empty() || s.queue.paused)
            {
                return Mode::Queue;
            }
            return Mode::Send;
        };
        let Some(summary) = self.summary(key) else {
            return Mode::Queue;
        };
        let steer = self.stops.stopping_turn_id(&summary.id, turn).is_none()
            && turn.status == TurnStatus::Working
            && summary.steerable_turn_id.as_deref() == Some(turn.id.as_str())
            && summary.steering_unavailable != Some(true)
            && self
                .model
                .check(&summary.provider_instance)
                .is_some_and(|check| {
                    check.capabilities.steering
                        && (tab.draft.attachment_ids.is_empty()
                            || check.capabilities.image_steering == Some(true))
                });
        let prefer_steer = self
            .model
            .setting("general.followUpBehavior")
            .and_then(|s| s.as_str())
            == Some("steer");
        if steer && (prefer_steer != alternate) {
            Mode::Steer
        } else {
            Mode::Queue
        }
    }

    pub(super) fn delivery_keys(&self, key: TabId) -> edits::Shortcuts {
        let tab = &self.tabs[&key];
        tab.receipts.shortcuts(
            &tab.draft,
            tab.latest_delivery_turn(),
            self.mode(key, false),
            self.mode(key, true),
        )
    }

    fn proposal(&self, key: TabId, mode: Mode) -> Result<Command, String> {
        let tab = &self.tabs[&key];
        let command_id = id();
        let text = tab.draft.outgoing_text();
        let attachment_ids = tab.draft.attachment_ids.clone();
        let skills = (!tab.draft.skills.is_empty()).then(|| tab.draft.skills.clone());
        if text.trim().is_empty() && skills.is_none() && attachment_ids.is_empty() {
            return Err("Write a message before sending.".into());
        }
        let attachments = !attachment_ids.is_empty() || skills.is_some();
        let target = if let Some(session_id) = tab.session.clone() {
            let Some(summary) = self.model.session(&session_id) else {
                return Err("This session is unavailable.".into());
            };
            if tab.opening.is_some() || tab.history.is_none() {
                return Err("Wait for the session to finish opening.".into());
            }
            if tab.active_turn().is_none() && summary.latest_turn_status.is_active() {
                return Err("The active turn is changing. Try again.".into());
            }
            if let Some(fork) = &summary.fork
                && summary.provider_conversation_reference.is_none()
                && self
                    .model
                    .session(&fork.source_id)
                    .is_some_and(|source| source.latest_turn_status.is_active())
            {
                return Err(
                    "Wait for the source session to finish its turn before sending.".into(),
                );
            }
            if summary.fork.is_some()
                && summary.provider_conversation_reference.is_none()
                && (tab.active_turn().is_some()
                    || !summary.queue.entries.is_empty()
                    || summary.queue.paused)
            {
                return Err("Wait for the fork to connect before sending more work.".into());
            }
            match mode {
                Mode::Steer => {
                    let expected_turn_id =
                        tab.active_turn().ok_or("This turn has ended.")?.id.clone();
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
                    let stopping_turn_id = tab
                        .active_turn()
                        .and_then(|turn| self.stops.stopping_turn_id(&session_id, turn));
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
                    return Ok(follow_up(
                        command_id,
                        session_id,
                        text,
                        attachment_ids,
                        skills,
                    ));
                }
            }
        } else {
            let draft = self
                .model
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

    pub(super) fn submit(&mut self, key: TabId, alternate: bool, window: &mut Window, cx: &mut Cx) {
        if !self.online
            || self.composer_read_only(key)
            || self.closing()
            || self.pages.is_expanded()
            || self.modal_blocks_input(window, cx)
            || self.attachment_open()
            || self.covered()
            || self.popover.is_some()
            || !self.visible_conversation(key)
            || !self.tabs.get(&key).is_some_and(|t| {
                t.archive.is_none() && t.sending.is_none() && !t.input.read(cx).is_composing()
            })
        {
            return;
        }
        if self
            .configuration
            .blocked(self.tabs[&key].session.as_deref())
            .is_some()
        {
            cx.notify();
            return;
        }
        // A failed-Turn retry may have a different payload from the Side
        // draft. Check the durable command, never submit the visible text.
        if self.is_side(key) && self.tabs[&key].uncertain {
            self.check_delivery(key, window, cx);
            return;
        }
        self.edit_in_place(key);
        if self.tabs[&key].intake.busy() {
            self.wait_for_intake(key, alternate, cx);
            return;
        }
        if !self.persist(key) {
            cx.notify();
            return;
        }
        let editor = self.tabs[&key].editor.clone();
        if self.tabs[&key].uncertain && self.tabs[&key].receipts.is_empty() {
            // A failed hint read must not offer a fresh action in place of a
            // receipt check. Refresh and let the user see the current choice.
            let tab = self.tabs.get_mut(&key).unwrap();
            tab.set_uncertain(self.composers.has_pending(&editor), &self.composers);
            tab.fault = Some("Check the previous delivery before sending.".into());
            cx.notify();
            return;
        }
        let (action, alternate) = self.delivery_keys(key).select(alternate);
        let retry = if self.tabs[&key].uncertain {
            match self.composers.earlier_message(
                &editor,
                action.mode,
                self.tabs[&key].latest_delivery_turn(),
            ) {
                Ok(retry) if retry.is_some() == action.checking => retry,
                Ok(_) => {
                    let tab = self.tabs.get_mut(&key).unwrap();
                    tab.set_uncertain(self.composers.has_pending(&editor), &self.composers);
                    tab.fault = Some("Delivery changed. Review the draft and try again.".into());
                    cx.notify();
                    return;
                }
                Err(error) => {
                    self.tabs.get_mut(&key).unwrap().fault = Some(error);
                    cx.notify();
                    return;
                }
            }
        } else {
            None
        };
        if self.block_side_send(key, cx) {
            return;
        }
        if self.tabs[&key].pending_branch.is_some() && retry.is_none() {
            if self.proposal(key, action.mode).is_err() {
                return;
            }
            self.branch(key, true, window, cx);
            return;
        }
        let result = (|| {
            let tab = &self.tabs[&key];
            let prior = retry.is_some();
            let command = match retry {
                Some(command) => command,
                None => self.proposal(key, action.mode)?,
            };
            if let Some(session) = tab.session.as_deref()
                && let Some(turn) = tab.active_turn()
                && let Some(stopping) = self.stops.stopping_turn_id(session, turn)
                && !stop::can_submit(&command, session, &stopping)
            {
                return Err("Wait for Stop to finish before retrying the earlier message.".into());
            }
            if prior {
                return self.composers.check_earlier(
                    &editor,
                    action.mode,
                    tab.latest_delivery_turn(),
                    command.id(),
                );
            }
            let observed = if let Some(session) = tab.session.as_deref() {
                let row = self
                    .model
                    .session(session)
                    .ok_or("This session is unavailable.")?;
                let control = tab
                    .control()
                    .filter(|c| c.epoch == self.model.snapshot.epoch && c.session_id == session)
                    .ok_or("Check the latest turn before sending.")?;
                Some(
                    LocalTarget::message(&control.epoch, row, control.latest_turn.as_ref())
                        .ok_or("The session changed. Review the latest turn before sending.")?,
                )
            } else {
                None
            };
            self.composers.send(
                &editor,
                &tab.draft,
                command,
                alternate,
                observed,
                tab.latest_delivery_turn(),
            )
        })();
        let tab = self.tabs.get_mut(&key).unwrap();
        match result {
            Ok(edits::Submitted { token, checking }) => {
                tab.supersede_retry();
                tab.checking_delivery = checking;
                tab.sending = Some(token);
                tab.fault = None;
                tab.list.scroll_to_end();
                self.focus_conversation(key, window, cx);
            }
            Err(error) => {
                tab.set_uncertain(self.composers.has_pending(&editor), &self.composers);
                tab.fault = Some(error);
            }
        }
        cx.notify();
    }

    pub(super) fn received(
        &mut self,
        token: &str,
        outcome: Result<crate::connection::CommandOutcome, String>,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        let through = outcome.as_ref().map_or(0, |r| r.through());
        // Acknowledgement can arrive ahead of the event stream. Expedite
        // the local subscription for an accepted Turn, never replay work.
        if !self.online
            && outcome.as_ref().is_ok_and(|r| {
                r.receipt().command_id == token
                    && r.receipt().accepted
                    && r.receipt().turn_id.is_some()
            })
        {
            self.reconnect(window, cx);
        }
        let result = outcome
            .as_ref()
            .map(|r| r.receipt().clone())
            .map_err(Clone::clone);
        self.task_stops
            .receipt(token, &result, through, self.model.snapshot.sequence);
        if self.initial_provider.declined_initial(token, &result) {
            self.configuration.cancel_initial(token);
            self.sync_configuration(cx);
            cx.notify();
            return;
        }
        self.sidebar_receipt(token, &result, through, cx);
        self.configuration.receipt(token, &result, through);
        self.sync_configuration(cx);
        self.selection_receipt(token, &result, window, cx);
        self.restarts.receipt(token, &result);
        self.inspector
            .update(cx, |view, cx| view.task_receipt(token, &result, window, cx));
        if let Some(other) = &self.other_panel {
            other
                .view
                .update(cx, |view, cx| view.task_receipt(token, &result, window, cx));
        }
        let waiting = (through > self.model.snapshot.sequence).then_some(through);
        use bytebite_code_native_client::dispatch::StatusReceipt;
        let status = self.status_requests.update(cx, |requests, cx| {
            let status = requests.receipt(token, &result, waiting);
            if status != StatusReceipt::Unrelated {
                cx.notify();
            }
            status
        });
        if status != StatusReceipt::Unrelated {
            if status == StatusReceipt::RetryNotice {
                self.usage_watch.updated.retry();
                self.sync_updated_notice(window, cx);
            }
            return;
        }
        use bytebite_code_native::archive::RestoreReceipt;
        match self
            .archive
            .update(cx, |archive, cx| archive.receipt(token, &result, cx))
        {
            RestoreReceipt::Handled => return,
            RestoreReceipt::Unshown(error) if self.settings || self.onboarding() => {
                self.preferences
                    .update(cx, |prefs, cx| prefs.show_archive_error(error, cx));
                return;
            }
            RestoreReceipt::Unshown(_) | RestoreReceipt::Forward => {}
        }
        if self.preferences.update(cx, |prefs, cx| {
            prefs.receipt(token, &result, waiting, self.model.settings.sequence, cx)
        }) {
            cx.notify();
            return;
        }
        if let Some(tab) = self
            .tabs
            .values_mut()
            .find(|t| t.archive_restore.as_deref() == Some(token))
        {
            tab.archive_restore = None;
            if !matches!(&result,Ok(receipt) if receipt.command_id==token && receipt.accepted) {
                tab.fault = Some(
                    result
                        .as_ref()
                        .ok()
                        .and_then(|r| r.error.clone())
                        .unwrap_or_else(|| {
                            "Could not confirm the restore. Check Archived sessions.".into()
                        }),
                );
            }
            cx.notify();
            return;
        }
        if self.stops.receipt(token, &result) {
            cx.notify();
        }
        if self.branch_receipt(token, &result, outcome.as_ref().ok(), window, cx) {
            return;
        }
        if self.queue_receipt(token, &result, window, cx) {
            return;
        }
        if self.sidebar_state.undo.receipt(token, &result) {
            self.settle_archive_undo(window, cx);
        }
        if self.session_action_receipt(token, &result, window, cx) {
            return;
        }
        if self.responses.receipt(token, &result) {
            cx.notify();
            return;
        }
        let key = self
            .tabs
            .iter()
            .find_map(|(&k, t)| (t.sending.as_deref() == Some(token)).then_some(k));
        let Some(key) = key else {
            match result {
                Err(error) => self.notice = Some(error),
                Ok(r) if !r.accepted => {
                    self.notice = Some(r.error.unwrap_or_else(|| "The action was declined.".into()))
                }
                Ok(_) => {}
            }
            cx.notify();
            return;
        };
        if self
            .tabs
            .get_mut(&key)
            .unwrap()
            .retry_receipt(token, outcome.as_ref().ok())
        {
            cx.notify();
            return;
        }
        match outcome {
            Ok(proof) if proof.awaiting_fork() => self.wait_for_fork(key, token, proof, window, cx),
            result => self.finish_delivery(key, token, result, window, cx),
        }
    }

    fn resume_delivery(&mut self, key: TabId, window: &mut Window, cx: &mut Cx) {
        let Some(pending) = self
            .tabs
            .get_mut(&key)
            .and_then(|t| t.deferred_delivery.take())
        else {
            return;
        };
        let token = pending.outcome.receipt().command_id.clone();
        self.finish_delivery(key, &token, Ok(pending.outcome), window, cx);
        for id in std::iter::once(key).chain((pending.blocked != key).then_some(pending.blocked)) {
            if self.tabs.get(&id).is_some_and(|tab| {
                tab.sending.is_none()
                    && !tab.uncertain
                    && tab.ordinary_session().is_some_and(|s| {
                        self.model.session(s).is_none() && self.composers.confirmed_archived(s)
                    })
            }) {
                self.retire_tab(id, window, cx);
            }
        }
        self.flush_selection(cx);
    }

    // Subscriptions exist only while a receipt waits. Cancellation may
    // notify without Change. Defer until any committed Change has reached
    // the draft, then resolve the destination again in case it moved.
    fn defer_delivery(
        &mut self,
        key: TabId,
        blocked: TabId,
        outcome: crate::connection::CommandOutcome,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        let input = &self.tabs[&blocked].input;
        let events = cx.subscribe_in(
            input,
            window,
            move |_, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change | InputEvent::Blur) {
                    cx.defer_in(window, move |this, w, cx| this.resume_delivery(key, w, cx));
                }
            },
        );
        let changed = cx.observe_in(input, window, move |_, input, window, cx| {
            if !input.read(cx).is_composing() {
                cx.defer_in(window, move |this, w, cx| this.resume_delivery(key, w, cx));
            }
        });
        let released = cx.observe_release_in(input, window, move |_, _, window, cx| {
            cx.defer_in(window, move |this, w, cx| this.resume_delivery(key, w, cx));
        });
        self.tabs.get_mut(&key).unwrap().deferred_delivery = Some(Box::new(Deferred {
            outcome,
            blocked,
            _events: events,
            _changed: changed,
            _released: released,
        }));
    }

    pub(super) fn finish_delivery(
        &mut self,
        key: TabId,
        token: &str,
        result: Result<crate::connection::CommandOutcome, String>,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(tab) = self
            .tabs
            .get(&key)
            .filter(|tab| tab.sending.as_deref() == Some(token))
        else {
            return;
        };
        let first = tab.session.is_none();
        let other = result
            .as_ref()
            .ok()
            .filter(|proof| first && proof.receipt().accepted)
            .and_then(|proof| proof.receipt().session_id.as_deref())
            .and_then(|id| {
                self.layout.keys().into_iter().find(|k| {
                    *k != key
                        && self
                            .tabs
                            .get(k)
                            .is_some_and(|tab| tab.session.as_deref() == Some(id))
                })
            });
        let result = match result {
            Ok(outcome) if outcome.receipt().accepted && outcome.receipt().command_id == token => {
                if let Some(blocked) = std::iter::once(key).chain(other).find(|id| {
                    self.tabs[id].input.read(cx).is_composing()
                        && (*id == key
                            || self.composers.first_destination_available(&outcome) == Ok(true))
                }) {
                    self.defer_delivery(key, blocked, outcome, window, cx);
                    return;
                }
                Ok(outcome)
            }
            other => other,
        };
        let tab = self.tabs.get_mut(&key).unwrap();
        tab.sending = None;
        tab.checking_delivery = false;
        let target = tab.editor.clone();
        // Flush edits made while the receipt was in flight before subtracting
        // the submitted text. Never install an acknowledgement for another id.
        let resolved = result.and_then(|outcome| {
            let receipt = outcome.receipt();
            if receipt.command_id != token
                || (first && receipt.accepted && receipt.session_id.is_none())
            {
                return Err("Could not verify the message receipt.".into());
            }
            if !self.persist(key) {
                return Err("Save the draft before retrying delivery.".into());
            }
            if let Some(other) = other
                && self.composers.first_destination_available(&outcome)?
                && !self.persist(other)
            {
                return Err("Could not save the destination draft.".into());
            }
            let delivery = self.composers.received(&target, outcome)?;
            Ok((delivery, other))
        });
        match resolved {
            Err(error) => {
                let tab = self.tabs.get_mut(&key).unwrap();
                tab.set_uncertain(true, &self.composers);
                tab.fault = Some(error);
            }
            Ok((delivery, other)) => {
                let edits::Delivered {
                    side_sent,
                    receipt,
                    next:
                        edits::Opened {
                            editor,
                            draft,
                            uncertain,
                        },
                    keep_editor,
                    unavailable,
                } = delivery;
                let dest = if keep_editor {
                    key
                } else {
                    other.unwrap_or(key)
                };
                let preserve_side =
                    side_sent.is_some_and(|sent| self.finish_side_request(dest, &receipt, sent));
                let tab = self.tabs.get_mut(&dest).unwrap();
                tab.editor = editor;
                tab.set_uncertain(uncertain, &self.composers);
                if receipt.accepted && preserve_side {
                    tab.fault = None;
                } else if receipt.accepted {
                    if tab.draft.text != draft.text {
                        tab.input.update(cx, |input, cx| {
                            input.set_value(navigation::editor_text(&draft.text), window, cx)
                        });
                    }
                    tab.draft = draft;
                    tab.file_names
                        .retain(|id, _| tab.draft.attachment_ids.contains(id));
                    tab.fault = None;
                    if first && !keep_editor {
                        if let Some(other) = other {
                            // The engine published this session before replying.
                            // It already has a tab: do not re-save that draft
                            // under the old new-session key on close.
                            self.forget_tab(key, Some(other), window, cx);
                        } else {
                            tab.session = receipt.session_id;
                            tab.input.update(cx, |input, cx| {
                                input.set_placeholder("Message ByteBite Code", window, cx)
                            });
                            self.load(key, None, window, cx);
                        }
                    }
                    if first {
                        if unavailable {
                            self.notice = Some("The earlier message was sent. Its session is no longer in the active list.".into());
                        } else if keep_editor {
                            self.notice = Some("The earlier message started a session. Your corrected draft is still here.".into());
                        }
                        self.session_started(cx);
                        self.sync_surface(window, cx);
                    }
                } else {
                    tab.fault = Some(
                        receipt
                            .error
                            .unwrap_or_else(|| "Your message was not accepted.".into()),
                    );
                }
            }
        }
        cx.notify();
    }

    pub(super) fn interrupt(&mut self, key: TabId, expected: &str, cx: &mut Cx) {
        self.request_interrupt(key, expected, cx);
    }

    pub(super) fn request_interrupt(
        &mut self,
        key: TabId,
        expected: &str,
        cx: &mut Cx,
    ) -> Option<String> {
        let tab = self.tabs.get(&key)?;
        let session_id = tab.session.clone()?;
        let turn = tab.active_turn().filter(|turn| turn.id == expected)?;
        let command_id = id();
        if !self.stops.begin(&session_id, turn, &command_id) {
            return None;
        }
        if !self.send(
            Command::Interrupt {
                command_id: command_id.clone(),
                session_id,
                turn_id: expected.into(),
            },
            cx,
        ) {
            self.stops.release(&command_id);
            return None;
        }
        let token = command_id.clone();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(stop::ACK_TIMEOUT).await;
            let _ = this.update(cx, |this, cx| {
                if this.stops.release(&token) {
                    cx.notify();
                }
            });
        })
        .detach();
        self.escape = None;
        cx.notify();
        Some(command_id)
    }
}
