//! Save the exact operation before dispatch. A lost receipt never turns into
//! an implicit replay and a late receipt may only change its originating tab.
use super::*;
pub(super) use edits::Mode;

impl Desktop {
    /// Stop one Turn. A Stop already sent needs no second Escape.
    pub(crate) fn stop_turn(&mut self, key: TabId, turn: &str, cx: &mut Cx) -> Option<String> {
        let sent = self
            .tabs
            .get(&key)?
            .update(cx, |tab, cx| tab.interrupt(turn, cx))?;
        self.escape = None;
        Some(sent)
    }

    /// Send this conversation's draft if nothing in the window objects.
    pub(super) fn submit(&mut self, key: TabId, alternate: bool, window: &mut Window, cx: &mut Cx) {
        let Some(view) = self.tabs.get(&key).cloned() else {
            return;
        };
        if !view.update(cx, |tab, cx| tab.ready_to_send(window, cx)) {
            return;
        }
        // A failed-Turn retry may have a different payload from the Side
        // draft. Check the durable command, never submit the visible text.
        if view.read(cx).uncertain && view.read(cx).is_side(cx) {
            view.update(cx, |tab, cx| tab.check_delivery(window, cx));
            return;
        }
        self.edit_in_place(key, cx);
        if !self.block_side_send(key, cx) {
            view.update(cx, |tab, cx| tab.send_draft(alternate, cx));
        }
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
                let Some((key, view)) = self
                    .tabs
                    .iter()
                    .find(|(_, tab)| tab.read(cx).sending.as_deref() == Some(token))
                    .map(|(key, view)| (*key, view.clone()))
                else {
                    return self.shared_receipt(&result, cx);
                };
                if let Some(proof) = view.update(cx, |tab, cx| {
                    tab.message_received(token, outcome, window, cx)
                }) {
                    self.finish_delivery(key, token, proof, window, cx);
                }
                return;
            }
            Branch => {
                self.sync_configuration(cx);
                return self.branch_receipt(token, &result, outcome.as_ref().ok(), window, cx);
            }
            Stop | StopAllTasks | SideChat => {
                self.sync_configuration(cx);
                if purpose == Stop
                    && self
                        .submissions
                        .update(cx, |s, _| s.stops.receipt(token, &result))
                {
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
                    && self.launch.update(cx, |launch, _| {
                        launch.provider.declined_initial(token, &result)
                    })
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
                let mut tabs = self.tabs.values();
                if let Some(view) = tabs.find(|view| view.read(cx).awaits_queue(token)) {
                    view.update(cx, |tab, cx| tab.queue_receipt(token, &result, window, cx));
                    return;
                }
            }
            Answer => {
                self.sync_configuration(cx);
                // Only an actionable, unconfirmed question has its own retry.
                if self
                    .responses
                    .update(cx, |responses, _| responses.receipt(token, &result))
                {
                    cx.notify();
                    return;
                }
            }
            Restart => {
                self.sync_configuration(cx);
                self.submissions
                    .update(cx, |s, _| s.restarts.receipt(token, &result));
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

    pub(super) fn resume_delivery(&mut self, key: TabId, window: &mut Window, cx: &mut Cx) {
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

    /// One Session can already have a tab when its first receipt arrives. Decide
    /// which tab keeps the draft, then let each update its own editor.
    pub(super) fn finish_delivery(
        &mut self,
        key: TabId,
        token: &str,
        result: Result<crate::connection::CommandOutcome, String>,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(view) = self
            .tabs
            .get(&key)
            .filter(|view| view.read(cx).sending.as_deref() == Some(token))
            .cloned()
        else {
            return;
        };
        let first = view.read(cx).session.is_none();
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
                    let input = self.tabs[&blocked].read(cx).input.clone();
                    view.update(cx, |tab, cx| {
                        tab.defer_delivery(blocked, &input, outcome, window, cx)
                    });
                    return;
                }
                Ok(outcome)
            }
            other => other,
        };
        let target = view.update(cx, |tab, _| {
            tab.sending = None;
            tab.checking_delivery = false;
            tab.editor.clone()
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
            if !view.update(cx, |tab, cx| tab.persist(cx)) {
                return Err("Save the draft before retrying delivery.".into());
            }
            if let Some(other) = other
                && self.composers.first_destination_available(&outcome)?
                && !self.tabs[&other].update(cx, |tab, cx| tab.persist(cx))
            {
                return Err("Could not save the destination draft.".into());
            }
            self.composers.received(&target, outcome)
        });
        let edits::Delivered {
            side_sent,
            receipt,
            next,
            keep_editor,
            unavailable,
        } = match resolved {
            Ok(delivery) => delivery,
            Err(error) => {
                view.update(cx, |tab, _| {
                    tab.set_uncertain(true);
                    tab.fault = Some(error);
                });
                cx.notify();
                return;
            }
        };
        let dest = other.filter(|_| !keep_editor).unwrap_or(key);
        let keep_draft =
            side_sent.is_some_and(|sent| self.finish_side_request(dest, &receipt, sent, cx));
        self.tabs[&dest].update(cx, |tab, cx| {
            tab.install_delivery(next, &receipt, keep_draft, window, cx)
        });
        if first && receipt.accepted && !keep_draft {
            if keep_editor {
                // The corrected draft stays here for a separate Session.
            } else if let Some(other) = other {
                // The engine published this session before replying.
                // It already has a tab: do not re-save that draft
                // under the old new-session key on close.
                self.forget_tab(key, Some(other), window, cx);
            } else {
                view.update(cx, |tab, cx| {
                    tab.session = receipt.session_id;
                    tab.input.update(cx, |input, cx| {
                        input.set_placeholder("Message ByteBite Code", window, cx)
                    });
                });
                self.tabs[&key].update(cx, |tab, cx| tab.load(window, cx));
            }
            if unavailable {
                self.notices.show(
                    "The earlier message was sent. Its session is no longer in the active list."
                        .into(),
                    cx,
                );
            } else if keep_editor {
                self.notices.show(
                    "The earlier message started a session. Your corrected draft is still here."
                        .into(),
                    cx,
                );
            }
            self.session_started(cx);
            self.sync_surface(window, cx);
        }
        cx.notify();
    }
}
