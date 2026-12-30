use super::*;
pub(super) use crate::remote::lifecycle::Request;
use crate::remote::lifecycle::{ResultState, Target};
use bytebite_code_contracts::{
    ArchiveDelegatedTasks as Tasks, RemoteSessionAction as Change, RunningDelegatedTask,
};

pub(super) struct Menu {
    target: Target,
    title: Entity<InputState>,
    confirm: bool,
    blocked: Vec<RunningDelegatedTask>,
}

impl PeerView {
    fn management_target(&self) -> Option<Target> {
        let view = self.session.as_ref()?;
        if !self.peer.manage()
            || self.disconnected
            || self.starting
            || self.files.is_some()
            || self.terminal.is_some()
            || self.items.is_some()
            || self.chunk.is_some()
            || self.archived != view.control.summary.archive.is_some()
            || self.selected.as_ref() != Some(&view.control.session_id)
            || self.snapshot.as_ref()?.epoch != view.control.epoch
        {
            return None;
        }
        Some(Target::read(&self.peer, view))
    }

    pub(super) fn management_ready(&self) -> bool {
        self.can_hide()
            && self.loading.is_none()
            && self.reading.is_none()
            && self.jump.is_none()
            && self
                .composer
                .as_ref()
                .is_none_or(|c| c.picking.is_none() && c.model_review.is_none())
    }

    pub(super) fn management_button(&self, cx: &Context<Self>) -> Option<Button> {
        let target = self.management_target()?;
        Some(
            Button::new("manage-session")
                .small()
                .ghost()
                .label(if target.archive.is_some() {
                    "Restore…"
                } else {
                    "Manage"
                })
                .selected(self.management.is_some())
                .disabled(!self.management_ready())
                .on_click(cx.listener(move |this, _, window, cx| {
                    if !this.management_ready()
                        || this.management_target().as_ref() != Some(&target)
                    {
                        return;
                    }
                    if this.management.take().is_none() {
                        this.management = Some(Menu {
                            title: cx.new(|cx| {
                                InputState::new(window, cx).default_value(target.title.clone())
                            }),
                            target: target.clone(),
                            confirm: false,
                            blocked: vec![],
                        });
                    }
                    cx.notify();
                })),
        )
    }

    fn change(&mut self, target: &Target, change: Change, cx: &mut Context<Self>) {
        if !self.management_ready()
            || self.management_target().as_ref() != Some(target)
            || !target.permits(&change)
        {
            return;
        }
        let Some(menu) = self.management.as_ref().filter(|m| &m.target == target) else {
            return;
        };
        if (matches!(change, Change::Archive) && !menu.confirm)
            || (matches!(change, Change::ArchiveWithDelegatedTasks { .. })
                && menu.blocked.is_empty())
        {
            return;
        }
        let request = Request::reviewed(target, change, &menu.blocked);
        // Consume the confirmation even on timeout. A new task decision
        // requires a new Archive response, never an old blocker.
        if let Some(menu) = &mut self.management {
            menu.blocked.clear();
            menu.confirm = false;
        }
        self.sending = true;
        self.notice = None;
        self.uncertain_change = Some(request.clone());
        let remote = self.remote.clone();
        let job = tokio::spawn(async move { request.apply(remote).await });
        cx.spawn(async move |this, cx| {
            let result = job.await.unwrap_or(ResultState::Unknown);
            let _ = this.update(cx, |this, cx| {
                this.sending = false;
                this.finish_change(result, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn finish_change(&mut self, result: ResultState, cx: &mut Context<Self>) {
        let Some(request) = self.uncertain_change.take() else {
            return;
        };
        // Preserve uncertainty across a connection loss for display only.
        // SessionAction has no read-only receipt lookup, so never replay it.
        if matches!(result, ResultState::Unknown) {
            self.uncertain_change = Some(request.clone());
        }
        if self.disconnected || self.draft_key().as_ref() != Some(&request.target().key) {
            return;
        }
        if !matches!(result, ResultState::Blocked(_))
            && !matches!(request.change(), Change::Rename { .. })
        {
            self.management = None;
        }
        let message = match result {
            ResultState::Changed => {
                self.management = None;
                match request.change() {
                    Change::Archive
                    | Change::Restore
                    | Change::ArchiveWithDelegatedTasks {
                        tasks: Tasks::StopThem,
                    } => {
                        // Both active and archived offsets changed. Retain local
                        // work before re-reading this exact session in its new list.
                        self.search = None;
                        self.clear_reader(cx);
                        self.archived = request.target().archive.is_none();
                        if self.archived {
                            let target = request.target();
                            cx.emit(PeerEvent::Archived(
                                crate::remote::archive::ArchiveCandidate {
                                    peer: target.key.peer.clone(),
                                    epoch: target.key.epoch.clone(),
                                    session: target.key.session.clone(),
                                    title: target.title.clone(),
                                },
                            ));
                            "Session archived."
                        } else {
                            "Session restored."
                        }
                    }
                    Change::ArchiveWithDelegatedTasks {
                        tasks: Tasks::AfterTheyEnd,
                    } => {
                        self.search = None;
                        "Archive requested after delegated tasks finish."
                    }
                    Change::CancelArchiveWait => "The host accepted the cancellation request.",
                    Change::Rename { .. } => {
                        self.search = None;
                        "Session renamed."
                    }
                    _ => "Session updated.",
                }
            }
            ResultState::Blocked(tasks) => {
                if let Some(menu) = &mut self.management {
                    menu.blocked = tasks;
                }
                "Delegated tasks are still running."
            }
            ResultState::Declined => {
                "The host declined the change. Check for unfinished work or changed permissions."
            }
            ResultState::Stale => {
                "Could not verify the session, access or tasks. Nothing was sent. Review the session again."
            }
            ResultState::Unknown => {
                "The change may have taken effect. Check the host before requesting another change."
            }
        };
        self.notice = Some(message.into());
        self.reload(None, cx);
    }

    pub(super) fn management_panel(&self, cx: &Context<Self>) -> Option<Div> {
        let menu = self.management.as_ref()?;
        let current = self.management_target()?;
        let mut panel = div()
            .flex()
            .flex_col()
            .gap_2()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(self.palette.border);
        if !self.sending
            && self
                .uncertain_change
                .as_ref()
                .is_some_and(|old| old.target().key == current.key)
        {
            panel = panel.child(self.note("Previous change unconfirmed. Check the host first. Each new action is a separate request.").text_color(self.palette.warning));
        }
        let ready = self.management_ready();
        let mut buttons = div().flex().items_center().flex_wrap().gap_2();
        let close = Button::new("close-management")
            .small()
            .ghost()
            .label("Cancel")
            .disabled(self.sending)
            .on_click(cx.listener(|this, _, _, cx| {
                if !this.sending {
                    this.management = None;
                    cx.notify();
                }
            }));
        if current != menu.target {
            return Some(
                panel
                    .child(self.note("Session changed. Reopen the menu to review it."))
                    .child(close),
            );
        }
        let action = |id: &'static str, label: &'static str, change: Change| {
            let target = current.clone();
            let menu_id = menu.title.clone();
            Button::new(id)
                .small()
                .label(label)
                .disabled(!ready)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this
                        .management
                        .as_ref()
                        .is_some_and(|menu| menu.title == menu_id)
                    {
                        this.change(&target, change.clone(), cx);
                    }
                }))
        };
        if current.archive.is_some() {
            panel =
                panel.child(self.note(format!("Restore “{}” on {}?", current.title, self.label)));
            buttons = buttons.child(action("restore", "Restore session", Change::Restore));
        } else if !menu.blocked.is_empty() {
            let mut list = div()
                .id("archive-blockers")
                .max_h(px(110.))
                .overflow_y_scroll();
            for task in &menu.blocked {
                list = list.child(
                    self.note(format!("{} · {}", task.provider, task.title))
                        .truncate(),
                );
            }
            panel=panel.child(list).child(self.note("Results will not return to this session. Stop and archive cancels all delegated tasks still running when the host acts.").text_color(self.palette.warning));
            buttons = buttons
                .child(action(
                    "wait-archive",
                    "Archive when tasks finish",
                    Change::ArchiveWithDelegatedTasks {
                        tasks: Tasks::AfterTheyEnd,
                    },
                ))
                .child(action(
                    "stop-archive",
                    "Stop tasks and archive",
                    Change::ArchiveWithDelegatedTasks {
                        tasks: Tasks::StopThem,
                    },
                ));
        } else if menu.confirm {
            panel = panel.child(self.note(format!(
                "Archive “{}” on {}? Restore it from Archived to continue editing.",
                current.title, self.label
            )));
            buttons = buttons.child(action(
                "confirm-archive",
                "Archive session",
                Change::Archive,
            ));
        } else {
            let title = menu.title.clone();
            let target = current.clone();
            panel = panel.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&menu.title).disabled(self.sending)),
                    )
                    .child(
                        Button::new("rename-session")
                            .small()
                            .label("Rename")
                            .disabled(!ready)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.management.as_ref().is_some_and(|m| m.title == title) {
                                    return;
                                }
                                let value = title.read(cx).value().trim().to_string();
                                if value.is_empty()
                                    || value.chars().count() > 512
                                    || value == target.title
                                {
                                    this.notice = Some(
                                        "Enter a different title of 1 to 512 characters.".into(),
                                    );
                                    cx.notify();
                                    return;
                                }
                                this.change(&target, Change::Rename { title: value }, cx);
                            })),
                    ),
            );
            buttons = buttons
                .child(action(
                    "toggle-pin",
                    if current.pinned { "Unpin" } else { "Pin" },
                    Change::Pin {
                        pinned: !current.pinned,
                    },
                ))
                .child(action(
                    "toggle-unread",
                    if current.unread {
                        "Mark read"
                    } else {
                        "Mark unread"
                    },
                    Change::MarkUnread {
                        unread: !current.unread,
                    },
                ))
                .child(
                    Button::new("archive-session")
                        .small()
                        .label("Archive…")
                        .disabled(!ready)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(m) = &mut this.management {
                                m.confirm = true;
                                cx.notify();
                            }
                        })),
                );
            // The projection omits archive_wait. Cancel is idempotent even
            // if no request remains; never claim a wait is actually active.
            if current.running.unwrap_or_default() > 0 {
                buttons = buttons.child(action(
                    "cancel-wait",
                    "Cancel archive wait",
                    Change::CancelArchiveWait,
                ));
            }
        }
        Some(panel.child(buttons.child(close)))
    }
}
