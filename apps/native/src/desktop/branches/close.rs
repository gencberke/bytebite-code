//! A reversible close is a distinct action from hiding the tab. Stop only
//! the confirmed work. Never close after a failure, a timeout or a new turn.
use super::*;

#[derive(PartialEq)]
enum Phase {
    Confirm,
    Stopping,
    Closing,
    Restoring,
}

pub(super) struct Closing {
    key: TabId,
    parent: String,
    chat: String,
    turn: Option<String>,
    background: bool,
    failed: bool,
    /// Work was stopped for this close, and the engine may still be settling it.
    stopped: bool,
    phase: Phase,
    waiting: HashSet<String>,
    ticket: String,
    deadline: Instant,
}

impl Desktop {
    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn side_confirming(&self, cx: &App) -> bool {
        self.summary(self.state(cx).active, cx)
            .and_then(|row| self.branches.closing.get(&row.id))
            .is_some_and(|job| job.phase == Phase::Confirm)
    }

    pub(super) fn restoring_side(&self, parent: &str) -> bool {
        self.branches
            .closing
            .get(parent)
            .is_some_and(|job| job.phase == Phase::Restoring)
    }

    fn side_background(&self, id: &str, cx: &App) -> bool {
        self.model
            .read(cx)
            .snapshot
            .background_task_sessions
            .iter()
            .flatten()
            .any(|session| session == id)
    }

    pub(super) fn closing_side(&self, id: &str) -> bool {
        self.branches.closing.values().any(|job| job.chat == id)
    }

    pub(super) fn ask_close_side(&mut self, key: TabId, window: &mut Window, cx: &mut Cx) {
        if !self.active_conversation(key, cx)
            || self.state(cx).covered()
            || !self.submissions.read(cx).online
            || self.closing()
        {
            return;
        }
        let Some(row) = self.summary(key, cx) else {
            return;
        };
        let Some(parent) = row.side_chat_parent_id.clone() else {
            return;
        };
        if self.branches.closing.contains_key(&parent) {
            self.notices
                .show("Finish the previous side chat action first.".into(), cx);
            cx.notify();
            return;
        }
        let tab = self.tabs[&key].read(cx);
        if tab.uncertain {
            self.notices.show(
                "Check the previous send before closing this chat.".into(),
                cx,
            );
            cx.notify();
            return;
        }
        if tab.sending.is_some()
            || row.side_chat_expires_at_ms.is_some()
            || self.branches.pending(&parent, false).is_some()
        {
            return;
        }
        let Some(turn) = tab.side_turn(cx) else {
            self.tabs[&key].update(cx, |tab, cx| tab.read_fallback_control(window, cx));
            self.notices.show(
                "Checking this side chat. Review its status before closing.".into(),
                cx,
            );
            cx.notify();
            return;
        };
        let background = self.side_background(&row.id, cx);
        let confirm = row.latest_turn_status.is_active() || background || row.pending_requests > 0;
        let job = Closing {
            key,
            parent,
            chat: row.id.clone(),
            turn: Some(turn.id.clone()),
            background,
            failed: row.latest_turn_status == TurnStatus::Failed,
            stopped: false,
            phase: Phase::Confirm,
            waiting: HashSet::new(),
            ticket: id(),
            deadline: Instant::now(),
        };
        // The detached editor stays alive through the engine's Undo deadline.
        self.branches.closing.insert(job.parent.clone(), job);
        if !confirm {
            self.confirm_close_side(key, window, cx);
        }
        cx.notify();
    }

    pub(super) fn close_controls(&self, key: TabId, p: Palette, cx: &Cx) -> Div {
        let Some(job) = self.branches.closing.values().find(|j| j.key == key) else {
            return div();
        };
        if job.phase != Phase::Confirm {
            return caption(
                if job.phase == Phase::Stopping {
                    "Waiting for side work to stop…"
                } else {
                    "Updating side chat…"
                },
                p,
            );
        }
        let busy = job.background
            || self
                .summary(key, cx)
                .is_some_and(|row| row.latest_turn_status.is_active() || row.pending_requests > 0);
        let label = if busy {
            "Stop and close"
        } else {
            "Discard and close"
        };
        column()
            .gap(px(5.))
            .child(caption(
                if job.background {
                    "All background tasks in this chat will stop. This chat and its draft will be deleted after 10 seconds."
                } else {
                    "This chat and its draft will be deleted after 10 seconds."
                },
                p,
            ))
            .child(
                row()
                    .gap(px(5.))
                    .child(button(
                        format!("cancel-close-{key}"),
                        "Cancel",
                        p,
                        cx,
                        move |this, _, cx| {
                            this.branches
                                .closing
                                .retain(|_, job| job.key != key || job.phase != Phase::Confirm);
                            cx.notify();
                        },
                    ))
                    .child(
                        button(
                            format!("confirm-close-{key}"),
                            label,
                            p,
                            cx,
                            move |this, w, cx| this.confirm_close_side(key, w, cx),
                        )
                        .text_color(p.danger),
                    ),
            )
    }

    fn confirm_close_side(&mut self, key: TabId, window: &mut Window, cx: &mut Cx) {
        if !self.active_conversation(key, cx) || self.state(cx).covered() {
            return;
        }
        let Some(parent) = self
            .summary(key, cx)
            .and_then(|row| row.side_chat_parent_id.clone())
        else {
            return;
        };
        let Some(job) = self.branches.closing.get(&parent) else {
            return;
        };
        if job.phase != Phase::Confirm || job.key != key {
            return;
        }
        let mut job = self.branches.closing.remove(&parent).unwrap();
        let Some(row) = self
            .summary(key, cx)
            .filter(|s| s.id == job.chat && s.side_chat_expires_at_ms.is_none())
        else {
            return;
        };
        let tab = self.tabs[&key].read(cx);
        let current = self.tab(key, cx).and_then(|tab| tab.side_turn(cx));
        let background = self.side_background(&job.chat, cx);
        if current.map(|t| &t.id) != job.turn.as_ref()
            || (background && !job.background)
            || tab.sending.is_some()
            || tab.uncertain
            || (row.latest_turn_status == TurnStatus::Failed && !job.failed)
        {
            self.notices
                .show("Side chat changed. Review it before closing.".into(), cx);
            cx.notify();
            return;
        }
        if let Some(turn) = current.filter(|t| t.status == TurnStatus::Working) {
            if self
                .submissions
                .read(cx)
                .stops
                .stopping_turn_id(&job.chat, turn)
                .is_some()
            {
                self.notices.show(
                    "Stop is already in progress. Close the side chat when it finishes.".into(),
                    cx,
                );
                cx.notify();
                return;
            }
            let expected = turn.id.clone();
            let Some(command_id) = self.stop_turn(key, &expected, cx) else {
                return;
            };
            job.waiting.insert(command_id);
        }
        if background {
            let command_id = id();
            job.waiting.insert(command_id.clone());
            if !self.submissions.send(
                Purpose::StopAllTasks,
                Command::StopAllBackgroundTasks {
                    command_id,
                    session_id: job.chat.clone(),
                },
                cx,
            ) {
                return;
            }
        }
        job.stopped = !job.waiting.is_empty();
        job.phase = Phase::Stopping;
        self.track_close(job, window, cx);
    }

    pub(super) fn restore_side(
        &mut self,
        key: TabId,
        chat: &str,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if self.state(cx).active != key || self.state(cx).covered() {
            return;
        }
        let Some(parent) = self.summary(key, cx).map(|s| s.id.clone()) else {
            return;
        };
        if self.branches.closing.contains_key(&parent) || !self.can_undo_side(&parent, chat, cx) {
            return;
        }
        let command_id = id();
        if !self.submissions.send(
            Purpose::SideChat,
            Command::SetSideChatClosed {
                command_id: command_id.clone(),
                session_id: chat.into(),
                closed: false,
            },
            cx,
        ) {
            return;
        }
        self.dismiss(cx);
        self.track_close(
            Closing {
                key,
                parent,
                chat: chat.into(),
                turn: None,
                background: false,
                failed: false,
                stopped: false,
                phase: Phase::Restoring,
                waiting: HashSet::from([command_id]),
                ticket: id(),
                deadline: Instant::now(),
            },
            window,
            cx,
        );
    }

    fn track_close(&mut self, mut job: Closing, window: &mut Window, cx: &mut Cx) {
        let timeout = Duration::from_secs(10);
        job.deadline = Instant::now() + timeout;
        let ticket = job.ticket.clone();
        let parent = job.parent.clone();
        self.branches.closing.insert(parent.clone(), job);
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(timeout).await;
            let _ = this.update_in(cx, |this, _, cx| {
                let job = this.branches.closing.get(&parent);
                if let Some(job) = job.filter(|job| job.ticket == ticket) {
                    // A close that was already sent can still be accepted. The
                    // chat takes no new text until its answer arrives.
                    if job.phase != Phase::Closing || job.waiting.is_empty() {
                        this.branches.closing.remove(&parent);
                    }
                    this.notices.show(
                        "Side chat did not finish updating. Check its status before trying again."
                            .into(),
                        cx,
                    );
                    cx.notify();
                }
            });
        })
        .detach();
        self.sync_close(window, cx);
        cx.notify();
    }

    pub(in crate::desktop) fn close_receipt(
        &mut self,
        token: &str,
        result: &Result<CommandReceipt, String>,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(job) = self
            .branches
            .closing
            .values_mut()
            .find(|job| job.waiting.contains(token))
        else {
            return self.shared_receipt(result, cx);
        };
        job.waiting.remove(token);
        if matches!(result,Ok(r) if r.command_id==token && r.accepted) {
            self.sync_close(window, cx);
        } else if job.stopped
            && job.phase == Phase::Closing
            && result.is_ok()
            && Instant::now() < job.deadline
        {
            // The Turn and its tasks read as ended before the engine has saved
            // their last output, and until then it refuses. Nothing changed, so
            // check everything again shortly, within the same deadline.
            let (parent, ticket) = (job.parent.clone(), job.ticket.clone());
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let _ = this.update_in(cx, |this, window, cx| {
                    if let Some(job) = this.branches.closing.get_mut(&parent)
                        && job.ticket == ticket
                    {
                        job.phase = Phase::Stopping;
                        this.sync_close(window, cx);
                    }
                });
            })
            .detach();
        } else {
            let parent = job.parent.clone();
            self.branches.closing.remove(&parent);
            self.notices.show(
                result
                    .as_ref()
                    .ok()
                    .and_then(|r| r.error.clone())
                    .unwrap_or_else(|| {
                        "Could not confirm the side chat action. Check its status.".into()
                    }),
                cx,
            );
        }
        cx.notify();
    }

    pub(in crate::desktop) fn sync_close(&mut self, window: &mut Window, cx: &mut Cx) {
        // Closing A cannot consume the ten-second undo interval for B.
        let parents = self.branches.closing.keys().cloned().collect::<Vec<_>>();
        for parent in parents {
            if let Some(job) = self.branches.closing.remove(&parent) {
                self.advance_close(job, window, cx);
            }
        }
    }

    fn advance_close(&mut self, mut job: Closing, window: &mut Window, cx: &mut Cx) {
        let Some(row) = self
            .model
            .read(cx)
            .session(&job.chat)
            .filter(|s| s.side_chat_parent_id.as_ref() == Some(&job.parent))
        else {
            return;
        };
        if job.phase == Phase::Confirm {
            if self.active_conversation(job.key, cx) && row.side_chat_expires_at_ms.is_none() {
                self.branches.closing.insert(job.parent.clone(), job);
            }
            return;
        }
        let late = job.phase != Phase::Closing && Instant::now() >= job.deadline;
        if !job.waiting.is_empty() || late {
            self.branches.closing.insert(job.parent.clone(), job);
            return;
        }
        match job.phase {
            Phase::Stopping => {
                let current = self
                    .tab(job.key, cx)
                    .filter(|tab| tab.session.as_ref() == Some(&job.chat))
                    .and_then(|tab| tab.control())
                    .and_then(|control| control.latest_turn.as_ref());
                if current.map(|t| &t.id) != job.turn.as_ref()
                    || (row.latest_turn_status == TurnStatus::Failed && !job.failed)
                    || row.side_chat_expires_at_ms.is_some()
                    || (!job.background && self.side_background(&job.chat, cx))
                {
                    self.notices.show(
                        "Side chat changed while stopping. Check it before closing.".into(),
                        cx,
                    );
                    return;
                }
                if !row.latest_turn_status.is_active()
                    && !current.is_some_and(|t| t.status.is_active())
                    && row.pending_requests == 0
                    && !self.side_background(&job.chat, cx)
                    && row.queue.entries.is_empty()
                    && row.running_delegated_tasks.is_none()
                {
                    let command_id = id();
                    job.waiting.insert(command_id.clone());
                    if !self.submissions.send(
                        Purpose::SideChat,
                        Command::SetSideChatClosed {
                            command_id,
                            session_id: job.chat.clone(),
                            closed: true,
                        },
                        cx,
                    ) {
                        return;
                    }
                    job.phase = Phase::Closing;
                }
            }
            Phase::Closing if row.side_chat_expires_at_ms.is_some() => {
                if self.branches.cards.represents(&job.parent, &job.chat) {
                    self.side_closed(&job.parent, window, cx);
                }
                return;
            }
            Phase::Restoring if row.side_chat_expires_at_ms.is_none() => {
                if self.state(cx).active == job.key
                    && !self.state(cx).covered()
                    && self
                        .summary(job.key, cx)
                        .is_some_and(|s| s.id == job.parent)
                {
                    self.open_side(job.key, window, cx);
                }
                return;
            }
            _ => {}
        }
        self.branches.closing.insert(job.parent.clone(), job);
    }
}
