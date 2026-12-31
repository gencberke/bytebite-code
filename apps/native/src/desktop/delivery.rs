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

impl Desktop {
    pub(super) fn schedule_save(&mut self, key: TabId, window: &mut Window, cx: &mut Cx) {
        let timer = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(110))
                .await;
            let _ = this.update_in(cx, |this, _, cx| {
                let warned = this
                    .notices
                    .read(cx)
                    .text
                    .as_deref()
                    .is_some_and(|s| s.starts_with(SAVE_FAILURE));
                if this.tabs.contains_key(&key) && (!this.persist(key, cx) || warned) {
                    cx.notify();
                }
                if key == this.state(cx).active
                    && this.tab(key, cx).is_some_and(|tab| {
                        tab.session.is_none()
                            && tab.draft == Draft::default()
                            && !tab.saving.pending()
                    })
                {
                    this.sync_initial_provider(cx);
                }
            });
        });
        if let Some(mut tab) = self.tabs.get(&key).map(|view| view.as_mut(cx)) {
            tab.saving = DraftSave::Scheduled { _timer: timer };
        }
    }

    pub(super) fn persist(&mut self, key: TabId, cx: &mut App) -> bool {
        if self.is_side(key, cx) {
            return true;
        }
        let Some(tab) = self.tab(key, cx) else {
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
            self.tabs[&key].as_mut(cx).saving = DraftSave::Failed;
            self.notices.show(format!("{SAVE_FAILURE}{error}"), cx);
            return false;
        }
        self.tabs[&key].as_mut(cx).saving = DraftSave::Saved;
        if self
            .notices
            .read(cx)
            .text
            .as_deref()
            .is_some_and(|s| s.starts_with(SAVE_FAILURE))
            && !self
                .tabs
                .values()
                .map(|view| view.read(cx))
                .any(|tab| tab.saving.pending())
        {
            self.notices.clear(cx);
        }
        true
    }

    pub(super) fn flush_drafts(&mut self, cx: &mut App) -> bool {
        let mut saved = true;
        for key in self.state(cx).layout.keys() {
            // Try every modified tab even if another write failed.
            if self.tab(key, cx).is_some_and(|tab| tab.saving.pending()) {
                saved &= self.persist(key, cx);
            }
        }
        saved
    }

    pub(super) fn follow_up_modes(&self, key: TabId, cx: &App) -> (Mode, Mode) {
        let tab = self.tabs[&key].read(cx);
        let turn = tab.active_turn();
        let stopping = turn.is_some_and(|turn| {
            self.stops
                .stopping_turn_id(&turn.session_id, turn)
                .is_some()
        });
        self.model.read(cx).follow_up_modes(
            self.summary(key, cx),
            turn,
            stopping,
            &tab.draft,
            &tab.draft_files,
        )
    }

    pub(super) fn delivery_keys(&self, key: TabId, cx: &App) -> edits::Shortcuts {
        let tab = self.tabs[&key].read(cx);
        let (primary, modified) = self.follow_up_modes(key, cx);
        tab.receipts
            .shortcuts(&tab.draft, tab.latest_delivery_turn(), primary, modified)
    }

    fn proposal(&self, key: TabId, mode: Mode, cx: &App) -> Result<Command, String> {
        let tab = self.tabs[&key].read(cx);
        let destination = if let Some(session) = tab.session.as_deref() {
            let summary = self
                .model
                .read(cx)
                .session(session)
                .ok_or("This session is unavailable.")?;
            if tab.opening.is_some() || tab.history.is_none() {
                return Err("Wait for the session to finish opening.".into());
            }
            let active = tab.active_turn();
            edits::Destination::Session {
                summary,
                active,
                stopping_turn_id: active
                    .and_then(|turn| self.stops.stopping_turn_id(session, turn)),
            }
        } else {
            edits::Destination::New
        };
        self.model
            .read(cx)
            .propose_message(id(), &tab.draft, mode, destination, &tab.draft_files)
    }

    pub(super) fn submit(&mut self, key: TabId, alternate: bool, window: &mut Window, cx: &mut Cx) {
        if !self.submissions.read(cx).online
            || self.composer_read_only(key, cx)
            || self.closing()
            || self.pages.is_expanded()
            || self.modal_blocks_input(window, cx)
            || self.attachment_open(cx)
            || self.state(cx).covered()
            || self.state(cx).popover.is_some()
            || !self.visible_conversation(key, cx)
            || !self.tab(key, cx).is_some_and(|t| {
                t.archive.is_none() && t.sending.is_none() && !t.input.read(cx).is_composing()
            })
        {
            return;
        }
        if self
            .submissions
            .read(cx)
            .configuration
            .blocked(self.tabs[&key].read(cx).session.as_deref())
            .is_some()
        {
            cx.notify();
            return;
        }
        // A failed-Turn retry may have a different payload from the Side
        // draft. Check the durable command, never submit the visible text.
        if self.is_side(key, cx) && self.tabs[&key].read(cx).uncertain {
            self.check_delivery(key, window, cx);
            return;
        }
        self.edit_in_place(key, cx);
        if self.tabs[&key].read(cx).intake.busy() {
            self.wait_for_intake(key, alternate, cx);
            return;
        }
        if !self.persist(key, cx) {
            cx.notify();
            return;
        }
        let editor = self.tabs[&key].read(cx).editor.clone();
        if self.tabs[&key].read(cx).uncertain && self.tabs[&key].read(cx).receipts.is_empty() {
            // A failed hint read must not offer a fresh action in place of a
            // receipt check. Refresh and let the user see the current choice.
            self.tabs[&key].update(cx, |tab, _| {
                tab.set_uncertain(self.composers.has_pending(&editor), &self.composers);
                tab.fault = Some("Check the previous delivery before sending.".into());
            });
            cx.notify();
            return;
        }
        let (action, alternate) = self.delivery_keys(key, cx).select(alternate);
        let retry = if self.tabs[&key].read(cx).uncertain {
            match self.composers.earlier_message(
                &editor,
                action.mode,
                self.tabs[&key].read(cx).latest_delivery_turn(),
            ) {
                Ok(retry) if retry.is_some() == action.checking => retry,
                Ok(_) => {
                    self.tabs[&key].update(cx, |tab, _| {
                        tab.set_uncertain(self.composers.has_pending(&editor), &self.composers);
                        tab.fault =
                            Some("Delivery changed. Review the draft and try again.".into());
                    });
                    cx.notify();
                    return;
                }
                Err(error) => {
                    self.tabs[&key].as_mut(cx).fault = Some(error);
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
        if self.tabs[&key].read(cx).pending_branch.is_some() && retry.is_none() {
            if let Err(error) = self.proposal(key, action.mode, cx) {
                self.tabs[&key].as_mut(cx).fault = Some(error);
                cx.notify();
                return;
            }
            self.branch(key, true, window, cx);
            return;
        }
        let result = (|| {
            let tab = self.tabs[&key].read(cx);
            let prior = retry.is_some();
            let command = match retry {
                Some(command) => command,
                None => self.proposal(key, action.mode, cx)?,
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
                    .read(cx)
                    .session(session)
                    .ok_or("This session is unavailable.")?;
                let control = tab
                    .control()
                    .filter(|c| {
                        c.epoch == self.model.read(cx).snapshot.epoch && c.session_id == session
                    })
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
        let view = &self.tabs[&key];

        match result {
            Ok(edits::Submitted { token, checking }) => {
                view.update(cx, |tab, _| {
                    tab.supersede_retry();
                    tab.checking_delivery = checking;
                    tab.sending = Some(token);

                    tab.fault = None;
                    tab.list.scroll_to_end();
                });

                self.focus_conversation(key, window, cx);
            }
            Err(error) => {
                view.update(cx, |tab, _| {
                    tab.set_uncertain(self.composers.has_pending(&editor), &self.composers);
                    tab.fault = Some(error);
                });
            }
        }
        cx.notify();
    }

    pub(super) fn received(
        &mut self,
        purpose: Purpose,
        token: &str,
        outcome: Result<crate::connection::CommandOutcome, String>,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        let through = outcome.as_ref().map_or(0, |r| r.through());
        // Acknowledgement can arrive ahead of the event stream. Expedite
        // the local subscription for an accepted Turn, never replay work.
        if !self.submissions.read(cx).online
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
        use Purpose::*;
        let waiting = (through > self.model.read(cx).snapshot.sequence).then_some(through);
        // Reconcile every result, after any configuration/sidebar changes
        // and before selection or other consumers can submit follow-up work.
        match purpose {
            Message => {
                self.sync_configuration(cx);
                let Some((&key, tab)) = self
                    .tabs
                    .iter()
                    .find(|(_, tab)| tab.read(cx).sending.as_deref() == Some(token))
                else {
                    return self.shared_receipt(&result, cx);
                };
                if tab.update(cx, |t, _| t.retry_receipt(token, outcome.as_ref().ok())) {
                    cx.notify();
                    return;
                }
                match outcome {
                    Ok(proof) if proof.awaiting_fork() => {
                        self.wait_for_fork(key, token, proof, window, cx)
                    }
                    result => self.finish_delivery(key, token, result, window, cx),
                }
                return;
            }
            Branch => {
                self.sync_configuration(cx);
                return self.branch_receipt(token, &result, outcome.as_ref().ok(), window, cx);
            }
            Stop | StopAllTasks | SideChat => {
                self.sync_configuration(cx);
                if purpose == Stop && self.stops.receipt(token, &result) {
                    cx.notify();
                }
                return self.close_receipt(token, &result, window, cx);
            }
            StopTask => {
                self.submissions.update(cx, |sub, cx| {
                    sub.task_stops.receipt(
                        token,
                        &result,
                        through,
                        self.model.read(cx).snapshot.sequence,
                    )
                });
                self.sync_configuration(cx);
                self.inspector
                    .update(cx, |view, cx| view.task_receipt(token, &result, window, cx));
                if let Some(other) = &self.other_panel {
                    other
                        .view
                        .update(cx, |view, cx| view.task_receipt(token, &result, window, cx));
                }
            }
            Selection => {
                self.sync_configuration(cx);
                self.selection_receipt(token, &result, window, cx);
            }
            InitialProvider | WorkSettings => {
                if purpose == InitialProvider
                    && self.initial_provider.declined_initial(token, &result)
                {
                    self.submissions
                        .update(cx, |sub, _| sub.configuration.cancel_initial(token));
                    self.sync_configuration(cx);
                    cx.notify();
                    return;
                }
                self.submissions.update(cx, |sub, _| {
                    sub.configuration.receipt(token, &result, through)
                });
                self.sync_configuration(cx);
            }
            SidebarSetting { .. } | Preferences => {
                if purpose != Preferences {
                    self.sidebar.update(cx, |rail, cx| {
                        rail.sidebar_receipt(token, &result, through, cx)
                    });
                }
                self.sync_configuration(cx);
                if !matches!(purpose, SidebarSetting { preferences: false })
                    && self.preferences.update(cx, |prefs, cx| {
                        prefs.receipt(
                            token,
                            &result,
                            waiting,
                            self.model.read(cx).settings.sequence,
                            cx,
                        )
                    })
                {
                    cx.notify();
                    return;
                }
            }
            Status => {
                self.sync_configuration(cx);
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
            }
            ArchiveTrayRestore => {
                self.sync_configuration(cx);
                use bytebite_code_native::archive::RestoreReceipt;
                match self
                    .archive
                    .update(cx, |archive, cx| archive.receipt(token, &result, cx))
                {
                    Some(RestoreReceipt::Handled) => return,
                    Some(RestoreReceipt::Unshown(error))
                        if self.state(cx).settings || self.state(cx).onboarding() =>
                    {
                        self.preferences
                            .update(cx, |prefs, cx| prefs.show_archive_error(error, cx));
                        return;
                    }
                    Some(RestoreReceipt::Unshown(_)) | None => {}
                }
            }
            TranscriptRestore => {
                self.sync_configuration(cx);
                self.archive
                    .update(cx, |archive, cx| archive.receipt(token, &result, cx));
                if let Some(tab) = self
                    .tabs
                    .values()
                    .find(|t| t.read(cx).archive_restore.as_deref() == Some(token))
                {
                    tab.update(cx, |tab, _| {
                        tab.archive_restore = None;
                        if !result
                            .as_ref()
                            .is_ok_and(|receipt| receipt.command_id == token && receipt.accepted)
                        {
                            tab.fault = Some(
                                result
                                    .as_ref()
                                    .ok()
                                    .and_then(|r| r.error.clone())
                                    .unwrap_or_else(|| {
                                        "Could not confirm the restore. Check Archived sessions."
                                            .into()
                                    }),
                            );
                        }
                    });

                    cx.notify();
                    return;
                }
            }
            UndoArchive | SessionAction => {
                self.sync_configuration(cx);
                if purpose == UndoArchive {
                    self.archive
                        .update(cx, |archive, cx| archive.receipt(token, &result, cx));
                }
                // An archive can belong to both Undo and the still-open dialog.
                if self
                    .sidebar
                    .update(cx, |s, _| s.sidebar_state.undo.receipt(token, &result))
                {
                    self.settle_archive_undo(window, cx);
                }
                if purpose == SessionAction {
                    if let Some(dismiss) = self
                        .sidebar
                        .update(cx, |s, cx| s.session_action_receipt(token, &result, cx))
                    {
                        if dismiss && self.dismiss(cx) && self.focus.is_focused(window) {
                            self.focus_editor(window, cx);
                        }
                        return;
                    }
                }
            }
            Queue => {
                self.sync_configuration(cx);
                return self.queue_receipt(token, &result, window, cx);
            }
            Answer => {
                self.sync_configuration(cx);
                // Only an actionable, unconfirmed question has its own retry.
                if self.responses.receipt(token, &result) {
                    cx.notify();
                    return;
                }
            }
            Restart => {
                self.sync_configuration(cx);
                self.restarts.receipt(token, &result);
            }
            Other => self.sync_configuration(cx),
        }
        self.shared_receipt(&result, cx);
    }

    pub(super) fn shared_receipt(&mut self, result: &Result<CommandReceipt, String>, cx: &mut Cx) {
        match result {
            Err(error) => self.notices.show(error.clone(), cx),
            Ok(r) if !r.accepted => self.notices.show(
                r.error
                    .clone()
                    .unwrap_or_else(|| "The action was declined.".into()),
                cx,
            ),
            Ok(_) => {}
        }
        cx.notify();
    }

    fn resume_delivery(&mut self, key: TabId, window: &mut Window, cx: &mut Cx) {
        let Some(pending) = self
            .tabs
            .get(&key)
            .and_then(|view| view.update(cx, |tab, _| tab.deferred_delivery.take()))
        else {
            return;
        };
        let token = pending.outcome.receipt().command_id.clone();
        self.finish_delivery(key, &token, Ok(pending.outcome), window, cx);
        for id in std::iter::once(key).chain((pending.blocked != key).then_some(pending.blocked)) {
            if self.tab(id, cx).is_some_and(|tab| {
                tab.sending.is_none()
                    && !tab.uncertain
                    && tab.ordinary_session().is_some_and(|s| {
                        self.model.read(cx).session(s).is_none()
                            && self.composers.confirmed_archived(s)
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
        let input = &self.tabs[&blocked].read(cx).input.clone();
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
        self.tabs[&key].as_mut(cx).deferred_delivery = Some(Box::new(Deferred {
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
            .tab(key, cx)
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
                self.state(cx).layout.keys().into_iter().find(|k| {
                    *k != key
                        && self
                            .tab(*k, cx)
                            .is_some_and(|tab| tab.session.as_deref() == Some(id))
                })
            });
        let result = match result {
            Ok(outcome) if outcome.receipt().accepted && outcome.receipt().command_id == token => {
                if let Some(blocked) = std::iter::once(key).chain(other).find(|id| {
                    self.tabs[id].read(cx).input.read(cx).is_composing()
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
        let target = self.tabs[&key].update(cx, |tab, _| {
            tab.sending = None;
            tab.checking_delivery = false;
            let target = tab.editor.clone();
            target
        });
        // Flush edits made while the receipt was in flight before subtracting
        // the submitted text. Never install an acknowledgement for another id.
        let resolved = result.and_then(|outcome| {
            let receipt = outcome.receipt();
            if receipt.command_id != token
                || (first && receipt.accepted && receipt.session_id.is_none())
            {
                return Err("Could not verify the message receipt.".into());
            }
            if !self.persist(key, cx) {
                return Err("Save the draft before retrying delivery.".into());
            }
            if let Some(other) = other
                && self.composers.first_destination_available(&outcome)?
                && !self.persist(other, cx)
            {
                return Err("Could not save the destination draft.".into());
            }
            let delivery = self.composers.received(&target, outcome)?;
            Ok((delivery, other))
        });
        match resolved {
            Err(error) => {
                self.tabs[&key].update(cx, |tab, _| {
                    tab.set_uncertain(true, &self.composers);
                    tab.fault = Some(error);
                });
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
                let preserve_side = side_sent
                    .is_some_and(|sent| self.finish_side_request(dest, &receipt, sent, cx));
                self.tabs[&dest].update(cx, |tab, cx| {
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
                        tab.draft_files
                            .retain(|id, _| tab.draft.attachment_ids.contains(id));
                        tab.fault = None;
                    } else {
                        tab.fault = Some(
                            receipt
                                .error
                                .unwrap_or_else(|| "Your message was not accepted.".into()),
                        );
                    }
                });
                if receipt.accepted && !preserve_side {
                    if first && !keep_editor {
                        if let Some(other) = other {
                            // The engine published this session before replying.
                            // It already has a tab: do not re-save that draft
                            // under the old new-session key on close.
                            self.forget_tab(key, Some(other), window, cx);
                        } else {
                            self.tabs[&dest].update(cx, |tab, cx| {
                                tab.session = receipt.session_id;
                                tab.input.update(cx, |input, cx| {
                                    input.set_placeholder("Message ByteBite Code", window, cx)
                                });
                            });

                            self.load(key, None, window, cx);
                        }
                    }
                    if first {
                        if unavailable {
                            self.notices.show("The earlier message was sent. Its session is no longer in the active list.".into(), cx);
                        } else if keep_editor {
                            self.notices.show("The earlier message started a session. Your corrected draft is still here.".into(), cx);
                        }
                        self.session_started(cx);
                        self.sync_surface(window, cx);
                    }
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
        let tab = self.tab(key, cx)?;
        let session_id = tab.session.clone()?;
        let turn = tab.active_turn().filter(|turn| turn.id == expected)?;
        let command_id = id();
        if !self.stops.begin(&session_id, turn, &command_id) {
            return None;
        }
        if !self.submissions.send_observed(
            Purpose::Stop,
            Command::Interrupt {
                command_id: command_id.clone(),
                session_id,
                turn_id: expected.into(),
            },
            Some(LocalTarget::stop(&self.model.read(cx).snapshot.epoch)),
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
