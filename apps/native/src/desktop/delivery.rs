//! Save the exact operation before dispatch. A lost receipt never turns into
//! an implicit replay and a late receipt may only change its originating tab.
use super::*;
use bytebite_code_engine::LocalTarget;
mod attachments;
pub(super) use attachments::AttachmentCheck;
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Send,
    Queue,
    Steer,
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
        if let Err(error) = self.store.save(LOCAL, &tab.key(), &tab.draft) {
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
            if self.tabs[&key].saving.pending() {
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

    fn proposal(&self, key: TabId, alternate: bool) -> Result<Command, String> {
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
            if summary.fork.is_some()
                && summary.provider_conversation_reference.is_none()
                && (tab.active_turn().is_some()
                    || !summary.queue.entries.is_empty()
                    || summary.queue.paused)
            {
                return Err("Wait for the fork to connect before sending more work.".into());
            }
            match self.mode(key, alternate) {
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
            || !self
                .tabs
                .get(&key)
                .is_some_and(|t| t.archive.is_none() && t.sending.is_none())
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
        self.edit_in_place(key);
        if self.tabs[&key].intake.busy() {
            self.wait_for_intake(key, alternate, cx);
            return;
        }
        if !self.persist(key) {
            cx.notify();
            return;
        }
        let target = self.tabs[&key].key();
        let retry = if self.tabs[&key].uncertain {
            match self.store.retry_local(&target, alternate) {
                Ok(retry) => retry,
                Err(error) => {
                    self.tabs.get_mut(&key).unwrap().fault = Some(error);
                    cx.notify();
                    return;
                }
            }
        } else {
            None
        };
        if self.submit_side(key, retry.as_ref().map(|o| &o.command), cx) {
            return;
        }
        if self.tabs[&key].pending_branch.is_some() && retry.is_none() {
            if self.proposal(key, alternate).is_err() {
                return;
            }
            self.branch(key, true, window, cx);
            return;
        }
        let result = if let Some(original) = retry {
            Ok(original)
        } else {
            self.proposal(key, alternate).and_then(|command| {
                let tab = &self.tabs[&key];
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
                self.store.prepare_local(
                    &target,
                    command,
                    alternate,
                    self.is_side(key).then_some(&tab.draft),
                    observed,
                )
            })
        };
        match result {
            Ok(drafts::Outgoing {
                command,
                observed,
                admission,
            }) => {
                let token = command.id().to_owned();
                let tab = &self.tabs[&key];
                if let Some(session) = tab.session.as_deref()
                    && let Some(turn) = tab.active_turn()
                    && let Some(stopping) = self.stops.stopping_turn_id(session, turn)
                    && !stop::can_submit(&command, session, &stopping)
                {
                    self.tabs.get_mut(&key).unwrap().fault =
                        Some("Wait for Stop to finish before retrying the earlier message.".into());
                } else if self.send_observed(command, observed, cx) {
                    let tab = self.tabs.get_mut(&key).unwrap();
                    tab.supersede_retry();
                    tab.sending = Some(token);
                    tab.fault = None;
                    tab.list.scroll_to_end();
                    self.focus_conversation(key, window, cx);
                    cx.notify();
                    return;
                }
                let tab = self.tabs.get_mut(&key).unwrap();
                match self.store.not_dispatched(&target, &token, admission) {
                    Ok(uncertain) => tab.set_uncertain(uncertain, &self.store),
                    Err(error) => {
                        tab.set_uncertain(true, &self.store);
                        tab.fault = Some(error);
                    }
                }
            }
            Err(error) => self.tabs.get_mut(&key).unwrap().fault = Some(error),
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
        let through = outcome.as_ref().map_or(0, |r| r.through);
        // Acknowledgement can arrive ahead of the event stream. Expedite
        // the local subscription for an accepted Turn, never replay work.
        if !self.online
            && outcome.as_ref().is_ok_and(|r| {
                r.receipt.command_id == token && r.receipt.accepted && r.receipt.turn_id.is_some()
            })
        {
            self.reconnect(window, cx);
        }
        let unavailable = outcome.as_ref().is_ok_and(|r| r.destination_unavailable);
        let result = outcome.map(|r| r.receipt);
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
        if self.preferences.update(cx, |prefs, cx| {
            prefs.notification_receipt(token, &result, cx);
            prefs.general_receipt(token, &result, cx)
        }) {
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
        if self.branch_receipt(token, &result, window, cx) {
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
        self.responses.receipt(token, &result);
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
            .retry_receipt(token, &result)
        {
            cx.notify();
            return;
        }
        if self.wait_for_fork(key, token, &result, window, cx) {
            return;
        }
        self.finish_delivery(key, token, result, unavailable, window, cx);
    }

    pub(super) fn finish_delivery(
        &mut self,
        key: TabId,
        token: &str,
        result: Result<CommandReceipt, String>,
        unavailable: bool,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(tab) = self
            .tabs
            .get_mut(&key)
            .filter(|tab| tab.sending.as_deref() == Some(token))
        else {
            return;
        };
        tab.sending = None;
        let target = tab.key();
        let first = tab.session.is_none();
        // Flush edits made while the receipt was in flight before subtracting
        // the submitted text. Never install an acknowledgement for another id.
        let resolved = result.and_then(|receipt| {
            if receipt.command_id != token
                || (first && receipt.accepted && receipt.session_id.is_none())
            {
                return Err("Could not verify the message receipt.".into());
            }
            if !self.persist(key) {
                return Err("Save the draft before retrying delivery.".into());
            }
            let other = if first && receipt.accepted && !unavailable {
                self.layout
                    .keys()
                    .iter()
                    .copied()
                    .find(|k| *k != key && self.tabs[k].session == receipt.session_id)
            } else {
                None
            };
            if let Some(other) = other
                && !self.persist(other)
            {
                return Err("Could not save the destination draft.".into());
            }
            let editor = if self.is_side(key) {
                self.store.settle_side(&target, &receipt)?;
                drafts::Settlement {
                    draft: Draft::default(),
                    uncertain: false,
                    keep_editor: false,
                }
            } else if unavailable {
                self.store.settle_unavailable(&target, &receipt)?
            } else {
                self.store.settle(LOCAL, &target, &receipt)?
            };
            Ok((receipt, editor, other, unavailable))
        });
        match resolved {
            Err(error) => {
                let tab = self.tabs.get_mut(&key).unwrap();
                tab.set_uncertain(true, &self.store);
                tab.fault = Some(error);
            }
            Ok((receipt, editor, other, unavailable)) => {
                let drafts::Settlement {
                    draft,
                    uncertain,
                    keep_editor,
                } = editor;
                let dest = if keep_editor {
                    key
                } else {
                    other.unwrap_or(key)
                };
                let tab = self.tabs.get_mut(&dest).unwrap();
                let settled_target = if first && receipt.accepted && !keep_editor {
                    key_for(receipt.session_id.as_deref())
                } else {
                    target
                };
                tab.uncertain = uncertain;
                tab.attachment_check =
                    AttachmentCheck::for_target(uncertain, &settled_target, &self.store);
                if receipt.accepted {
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
