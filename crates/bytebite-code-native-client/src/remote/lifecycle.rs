//! Each explicit management decision has its own intent. Replaying an old
//! action can return a historical receipt without changing the current state.
use super::{
    DraftKey, Peer, Remote, SessionView,
    archive::{ArchiveCandidate, Archived},
};
use bytebite_code_contracts::{
    ArchiveBlocker, CommandReceipt, RemoteSessionAction as Change, RunningDelegatedTask,
    SubagentOrigin, SubagentState,
};
use bytebite_code_contracts::{
    HistoryItem, HistoryPage, HistoryWindow, RemoteAgentCall as Call, RemoteAgentReply as Reply,
};
use uuid::Uuid;

#[derive(Clone, PartialEq)]
pub struct Target {
    pub key: DraftKey,
    pub revision: String,
    pub title: String,
    pub archive: Option<bytebite_code_contracts::SessionArchive>,
    pub pinned: bool,
    pub unread: bool,
    pub running: Option<u32>,
}

impl Target {
    pub fn read(peer: &Peer, view: &SessionView) -> Self {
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
            archive: row.archive,
            pinned: row.pinned,
            unread: row.unread,
            running: row.running_delegated_tasks,
        }
    }

    pub fn permits(&self, change: &Change) -> bool {
        if self.archive.is_some() {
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
pub struct Request {
    target: Target,
    intent: String,
    change: Change,
    reviewed_tasks: Vec<String>,
}

pub enum ResultState {
    Changed,
    Blocked(Vec<RunningDelegatedTask>),
    Declined,
    Stale,
    Unknown,
}

impl Request {
    pub fn target(&self) -> &Target {
        &self.target
    }

    pub fn change(&self) -> &Change {
        &self.change
    }

    pub fn reviewed(target: &Target, change: Change, tasks: &[RunningDelegatedTask]) -> Self {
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

    pub async fn apply(&self, remote: Remote) -> ResultState {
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
        self.send(&remote).await
    }

    /// A quick Archive never stops delegated work. Only a reviewed
    /// decision in the Session can answer a host blocker.
    pub async fn archive_listed(remote: Remote, row: &ArchiveCandidate) -> ResultState {
        if !row.peer.manage()
            || !remote.readable(&row.peer)
            || remote.cursor(&row.peer).await.is_err()
        {
            return ResultState::Stale;
        }
        let Ok(view) = remote.control(&row.peer, &row.session, &row.epoch).await else {
            return ResultState::Stale;
        };
        let target = Target::read(&row.peer, &view);
        if target.title != row.title || !target.permits(&Change::Archive) {
            return ResultState::Stale;
        }
        Self::reviewed(&target, Change::Archive, &[])
            .send(&remote)
            .await
    }

    /// A list click starts with an archive identity, not a loaded Session.
    /// Read the exact control once and use the same receipt path as the reader.
    pub async fn restore(remote: Remote, row: &Archived) -> ResultState {
        if !row.peer.manage()
            || !remote.readable(&row.peer)
            || remote.cursor(&row.peer).await.is_err()
        {
            return ResultState::Stale;
        }
        let Ok(view) = remote.control(&row.peer, &row.session, &row.epoch).await else {
            return ResultState::Stale;
        };
        let target = Target::read(&row.peer, &view);
        if target.key.epoch != row.epoch
            || target.key.session != row.session
            || !target.archive.is_some_and(|stamp| row.matches(stamp))
        {
            return ResultState::Stale;
        }
        Self::reviewed(&target, Change::Restore, &[])
            .send(&remote)
            .await
    }

    async fn send(&self, remote: &Remote) -> ResultState {
        let key = &self.target.key;
        if !remote.readable(&key.peer) {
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

#[cfg(test)]
use bytebite_code_contracts::ArchiveDelegatedTasks as Tasks;

#[cfg(test)]
mod tests {
    use super::{Change, CommandReceipt, DraftKey, Request, ResultState, Target};

    fn target() -> Target {
        Target {
            key: DraftKey::test_key(),
            title: "Source".into(),
            revision: "rev".into(),
            archive: None,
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
                refusal: None,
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
        row.archive = Some(bytebite_code_contracts::SessionArchive {
            archived_at_ms: 4.,
            reason: bytebite_code_contracts::ArchiveReason::Manual,
        });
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
            refusal: None,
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
