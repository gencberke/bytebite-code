//! Each explicit management decision has its own intent. Replaying an old
//! action can return a historical receipt without changing the current state.
use super::*;
use bytebite_code_contracts::{
    ArchiveBlocker, ArchiveDelegatedTasks as Tasks, CommandReceipt, RemoteSessionAction as Change,
    RunningDelegatedTask, SubagentOrigin, SubagentState,
};

#[derive(Clone, PartialEq)]
struct Target {
    key: DraftKey,
    revision: String,
    title: String,
    archived: bool,
    pinned: bool,
    unread: bool,
    running: Option<u32>,
}

impl Target {
    fn read(peer: &Peer, view: &SessionView) -> Self {
        let row = &view.control.summary;
        Self {
            key: DraftKey {
                peer: peer.clone(),
                epoch: view.control.epoch.clone(),
                session: view.control.session_id.clone(),
                starting: false,
            },
            revision: view.revision.clone(),
            title: row.title.clone(),
            archived: row.archive.is_some(),
            pinned: row.pinned,
            unread: row.unread,
            running: row.running_delegated_tasks,
        }
    }

    fn permits(&self, change: &Change) -> bool {
        if self.archived {
            return matches!(change, Change::Restore);
        }
        match change {
            Change::Rename { title } => {
                !title.trim().is_empty() && title.chars().count() <= 512 && title != &self.title
            }
            Change::Pin { pinned } => self.pinned != *pinned,
            Change::MarkUnread { unread } => self.unread != *unread,
            Change::Archive
            | Change::CancelArchiveWait
            | Change::ArchiveWithDelegatedTasks { .. } => true,
            _ => false,
        }
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct Request {
    target: Target,
    intent: String,
    change: Change,
    reviewed_tasks: Vec<String>,
}

enum ResultState {
    Changed,
    Blocked(Vec<RunningDelegatedTask>),
    Declined,
    Stale,
    Unknown,
}

impl Request {
    fn reviewed(target: &Target, change: Change, tasks: &[RunningDelegatedTask]) -> Self {
        Self {
            target: target.clone(),
            change,
            intent: Uuid::new_v4().to_string(),
            reviewed_tasks: tasks.iter().map(|task| task.task_id.clone()).collect(),
        }
    }

    fn same_tasks(&self, live: &[&str]) -> bool {
        let expected: std::collections::HashSet<_> =
            self.reviewed_tasks.iter().map(String::as_str).collect();
        !expected.is_empty()
            && !expected.contains("")
            && expected.len() == self.reviewed_tasks.len()
            && self.target.running == Some(expected.len() as u32)
            && live.len() == expected.len()
            && live
                .iter()
                .copied()
                .collect::<std::collections::HashSet<_>>()
                == expected
    }

    // The blocker and Children use the same opaque task tokens. A count
    // alone cannot distinguish tasks replaced while the menu was open.
    async fn tasks_current(&self, remote: &Remote) -> bool {
        let key = &self.target.key;
        self.verify_children(|window| async move {
            let call = Call::Children {
                session_id: key.session.clone(),
                window,
                list: true,
            };
            match remote.agent(&key.peer, call).await {
                Ok(Reply::Activity { page }) => Some(page),
                _ => None,
            }
        })
        .await
    }

    async fn verify_children<F>(&self, mut fetch: impl FnMut(HistoryWindow) -> F) -> bool
    where
        F: Future<Output = Option<HistoryPage<HistoryItem>>> + Send,
    {
        // A long-lived task can predate hundreds of completed children.
        // The host selects up to 500 by priority, then pages by launch order.
        let key = &self.target.key;
        let mut window = HistoryWindow::Latest;
        let mut seen = std::collections::HashSet::new();
        let mut live = Vec::new();
        while seen.len() < 500 {
            let Some(page) = fetch(window).await else {
                return false;
            };
            if page.epoch != key.epoch
                || page.session_id != key.session
                || page.parent_id.as_deref() != Some(key.session.as_str())
                || page.entries.is_empty()
                || page.entries.len() > 500 - seen.len()
            {
                return false;
            }
            for item in page.entries {
                if item.session_id != key.session
                    || item.kind != bytebite_code_contracts::ItemKind::Subagent
                    || item.id.is_empty()
                    || !seen.insert(item.id)
                {
                    return false;
                }
                let Some(child) = item.subagent else {
                    return false;
                };
                if child.origin == Some(SubagentOrigin::Delegated)
                    && child.state == SubagentState::Running
                {
                    let Some(id) = child.task_id else {
                        return false;
                    };
                    live.push(id);
                }
            }
            if live.len() >= self.reviewed_tasks.len() || !page.has_older {
                return self.same_tasks(&live.iter().map(String::as_str).collect::<Vec<_>>());
            }
            let Some(cursor) = page.before_cursor.filter(|c| !c.is_empty()) else {
                return false;
            };
            window = HistoryWindow::Before { cursor };
        }
        false
    }

    fn receipt(&self, receipt: CommandReceipt) -> ResultState {
        if receipt.command_id != self.intent
            || receipt.session_id.as_deref() != Some(self.target.key.session.as_str())
        {
            return ResultState::Unknown;
        }
        if receipt.accepted {
            return ResultState::Changed;
        }
        if self.change == Change::Archive
            && let Some(ArchiveBlocker::DelegatedTasks { tasks }) = receipt.archive_blocker
            && !tasks.is_empty()
        {
            return ResultState::Blocked(tasks);
        }
        ResultState::Declined
    }

    async fn apply(&self, remote: Remote) -> ResultState {
        let key = &self.target.key;
        if !key.peer.manage()
            || !self.target.permits(&self.change)
            || remote.cursor(&key.peer).await.is_err()
        {
            return ResultState::Stale;
        }
        if matches!(self.change, Change::ArchiveWithDelegatedTasks { .. })
            && !self.tasks_current(&remote).await
        {
            return ResultState::Stale;
        }
        // Re-read the summary after the potentially paged task check.
        let Ok(now) = remote.control(&key.peer, &key.session, &key.epoch).await else {
            return ResultState::Stale;
        };
        if Target::read(&key.peer, &now) != self.target {
            return ResultState::Stale;
        }
        match remote
            .agent(
                &key.peer,
                Call::SessionAction {
                    session_id: key.session.clone(),
                    intent_id: self.intent.clone(),
                    action: self.change.clone(),
                },
            )
            .await
        {
            Ok(Reply::SessionAction { receipt }) => self.receipt(*receipt),
            _ => ResultState::Unknown,
        }
    }
}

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
        self.can_close()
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
                .label(if target.archived {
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
        if self.disconnected || self.draft_key().as_ref() != Some(&request.target.key) {
            return;
        }
        if !matches!(result, ResultState::Blocked(_))
            && !matches!(request.change, Change::Rename { .. })
        {
            self.management = None;
        }
        let message = match result {
            ResultState::Changed => {
                self.management = None;
                match request.change {
                    Change::Archive
                    | Change::Restore
                    | Change::ArchiveWithDelegatedTasks {
                        tasks: Tasks::StopThem,
                    } => {
                        // Both active and archived offsets changed. Retain local
                        // work before re-reading this exact session in its new list.
                        self.search = None;
                        self.clear_reader(cx);
                        self.archived = !request.target.archived;
                        if self.archived {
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
                .is_some_and(|old| old.target.key == current.key)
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
        if current.archived {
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

#[cfg(test)]
mod tests {
    use super::{Change, CommandReceipt, DraftKey, Request, ResultState, Target};

    fn target() -> Target {
        Target {
            key: DraftKey::test_key(),
            title: "Source".into(),
            revision: "rev".into(),
            archived: false,
            pinned: false,
            unread: false,
            running: None,
        }
    }

    #[test]
    fn a_new_decision_cannot_accept_the_previous_receipt_for_an_identical_view() {
        let row = target();
        for change in [
            Change::CancelArchiveWait,
            Change::Archive,
            Change::ArchiveWithDelegatedTasks {
                tasks: super::Tasks::StopThem,
            },
        ] {
            let old = Request::reviewed(&row, change.clone(), &[]);
            let new = Request::reviewed(&row, change, &[]);
            let previous = CommandReceipt {
                command_id: old.intent,
                accepted: true,
                session_id: Some(row.key.session.clone()),
                turn_id: None,
                provider_profile_id: None,
                project_id: None,
                error: None,
                archive_blocker: None,
            };
            assert!(matches!(new.receipt(previous), ResultState::Unknown));
        }
    }

    #[test]
    fn stopping_requires_the_exact_tasks_even_when_the_count_is_unchanged() {
        let mut row = target();
        row.running = Some(2);
        let mut request = Request::reviewed(
            &row,
            Change::ArchiveWithDelegatedTasks {
                tasks: super::Tasks::StopThem,
            },
            &[],
        );
        assert!(!request.same_tasks(&[]));
        request.reviewed_tasks = vec!["one".into(), "two".into()];
        assert!(request.same_tasks(&["two", "one"]));
        assert!(!request.same_tasks(&["three", "one"]));
        assert!(!request.same_tasks(&["one", "one"]));
        assert!(!request.same_tasks(&["one"]));
    }

    #[test]
    fn only_restore_is_available_for_archived_sessions() {
        let mut row = target();
        assert!(row.permits(&Change::Archive));
        assert!(!row.permits(&Change::Restore));
        assert!(row.permits(&Change::Rename {
            title: "🦈".repeat(512)
        }));
        assert!(!row.permits(&Change::Rename {
            title: "🦈".repeat(513)
        }));
        row.archived = true;
        assert!(row.permits(&Change::Restore));
        assert!(!row.permits(&Change::Archive));
        assert!(!row.permits(&Change::Pin { pinned: true }));
        assert!(!row.permits(&Change::Rename {
            title: "Other".into()
        }));
    }

    #[test]
    fn action_receipts_must_match_both_target_and_intent() {
        let request = Request {
            target: target(),
            intent: "intent".into(),
            change: Change::Archive,
            reviewed_tasks: vec![],
        };
        let mut receipt = CommandReceipt {
            command_id: "other".into(),
            accepted: true,
            session_id: Some(request.target.key.session.clone()),
            turn_id: None,
            provider_profile_id: None,
            project_id: None,
            error: None,
            archive_blocker: None,
        };
        assert!(matches!(
            request.receipt(receipt.clone()),
            ResultState::Unknown
        ));
        receipt.command_id = request.intent.clone();
        assert!(matches!(
            request.receipt(receipt.clone()),
            ResultState::Changed
        ));
        receipt.session_id = Some("other".into());
        assert!(matches!(request.receipt(receipt), ResultState::Unknown));
    }

    #[tokio::test]
    async fn an_old_task_is_still_reviewable_after_a_hundred_other_children_finish() {
        use super::{HistoryItem, HistoryPage, HistoryWindow};
        use serde_json::json;
        let mut row = target();
        row.running = Some(1);
        let mut request = Request::reviewed(
            &row,
            Change::ArchiveWithDelegatedTasks {
                tasks: super::Tasks::AfterTheyEnd,
            },
            &[],
        );
        request.reviewed_tasks = vec!["expected".into()];
        let child = |position: u32| -> HistoryItem {
            serde_json::from_value(json!({
                "id":format!("child-{position}"), "position":position,
                "sessionId":"session", "turnId":"turn", "kind":"subagent",
                "completed":position > 0, "createdAtMs":0,
                "text":{"preview":"", "complete":true, "byteLength":"0",
                        "textRef":{"id":"x","revision":"1"}},
                "subagent":{"origin":"delegated","taskId":"expected","title":"Task",
                    "state": if position == 0 {"running"} else {"completed"}, "startedAtMs":0}
            }))
            .unwrap()
        };
        let page = |first: u32, last: u32| HistoryPage {
            epoch: row.key.epoch.clone(),
            session_id: row.key.session.clone(),
            parent_id: Some(row.key.session.clone()),
            sequence: 1,
            collection_revision: None,
            entries: (first..=last).map(child).collect(),
            has_older: first > 0,
            before_cursor: Some(first.to_string()),
            has_newer: last < 100,
            after_cursor: None,
        };
        for stale in [true, false] {
            let result = request
                .verify_children(|window| async move {
                    let end = match window {
                        HistoryWindow::Latest => 100,
                        HistoryWindow::Before { cursor } => {
                            cursor.parse::<u32>().ok()?.checked_sub(1)?
                        }
                        _ => return None,
                    };
                    let mut children = page(end.saturating_sub(24), end);
                    if stale && end == 0 {
                        children.epoch = "new".into();
                    }
                    Some(children)
                })
                .await;
            assert_eq!(result, !stale);
        }
    }
}
