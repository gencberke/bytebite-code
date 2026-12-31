//! A menu can belong to a session with no tab. Bind the click to that row,
//! then read its exact local turn before reserving the durable operation.
use super::*;
use bytebite_code_contracts::{HistoryReadErrorCode, SessionControl, SessionWorktree};

#[derive(Clone)]
pub(super) struct Origin {
    key: TabId,
    session: Option<String>,
    generation: u64,
    revision: u64,
    epoch: String,
}

impl Origin {
    pub(super) fn current(&self, desktop: &Desktop, cx: &App) -> bool {
        self.key == desktop.state(cx).active
            && self.revision == desktop.state(cx).navigation_revision
            && self.epoch == desktop.model.read(cx).snapshot.epoch
            && desktop
                .tab(self.key, cx)
                .is_some_and(|tab| tab.generation == self.generation && tab.session == self.session)
    }
}

#[derive(Clone)]
pub(in crate::desktop) struct MenuFork {
    origin: Origin,
    source: String,
    provider: String,
    instance: String,
    reference: String,
    workspace: String,
    worktree: Option<Box<SessionWorktree>>,
    started: Option<f64>,
    status: TurnStatus,
    earlier: Option<Box<str>>,
    known_turn: Option<String>,
}

impl MenuFork {
    fn capture(
        origin: Origin,
        row: &SessionSummary,
        reference: &str,
        known_turn: Option<String>,
    ) -> Self {
        Self {
            origin,
            source: row.id.clone(),
            provider: row.provider.clone(),
            instance: row.provider_instance.clone(),
            reference: reference.to_owned(),
            workspace: row.workspace.clone(),
            worktree: row.worktree.clone(),
            started: row.latest_turn_started_at_ms,
            status: row.latest_turn_status,
            earlier: row.earlier_fork_point.clone(),
            known_turn,
        }
    }

    fn matches(&self, row: &SessionSummary) -> bool {
        ready(row)
            && row.remote_fork.is_none()
            && row.side_chat_expires_at_ms.is_none()
            && row.id == self.source
            && row.provider == self.provider
            && row.provider_instance == self.instance
            && row.provider_conversation_reference.as_ref() == Some(&self.reference)
            && row.workspace == self.workspace
            && row.worktree == self.worktree
            && row.latest_turn_started_at_ms == self.started
            && row.latest_turn_status == self.status
            && row.earlier_fork_point == self.earlier
    }

    fn point(&self, control: &SessionControl, row: &SessionSummary) -> Option<String> {
        if !self.matches(row)
            || !self.matches(&control.summary)
            || !matches_control(control, row, &self.origin.epoch, None)
        {
            return None;
        }
        let latest = &control.latest_turn.as_ref()?.id;
        if latest.trim().is_empty() || self.known_turn.as_ref().is_some_and(|id| id != latest) {
            return None;
        }
        if self.status == TurnStatus::Completed {
            Some(latest.clone())
        } else {
            self.earlier
                .as_deref()
                .filter(|id| !id.trim().is_empty() && *id != latest.as_str())
                .map(str::to_owned)
        }
    }
}

impl Desktop {
    pub(super) fn branch_origin(&self, cx: &App) -> Option<Origin> {
        let tab = self.tab(self.state(cx).active, cx)?;
        Some(Origin {
            key: self.state(cx).active,
            session: tab.session.clone(),
            generation: tab.generation,
            revision: self.state(cx).navigation_revision,
            epoch: self.model.read(cx).snapshot.epoch.clone(),
        })
    }

    pub(in crate::desktop) fn menu_fork_target(
        &self,
        row: &SessionSummary,
        cx: &App,
    ) -> Option<MenuFork> {
        let reference = row.provider_conversation_reference.as_ref()?;
        let check = self.model.read(cx).check(&row.provider_instance)?;
        if self.state(cx).covered()
            || !self.submissions.read(cx).online
            || !ready(row)
            || row.remote_fork.is_some()
            || row.side_chat_expires_at_ms.is_some()
            || row.id.trim().is_empty()
            || row.provider.trim().is_empty()
            || row.provider_instance.trim().is_empty()
            || reference.trim().is_empty()
            || check.provider != row.provider
            || !check.capabilities.fork
            || self.branches.pending(&row.id, true).is_some()
            || (row.latest_turn_status != TurnStatus::Completed
                && row
                    .earlier_fork_point
                    .as_deref()
                    .is_none_or(|id| id.trim().is_empty()))
        {
            return None;
        }
        let known_turn = self
            .tabs
            .values()
            .map(|view| view.read(cx))
            .find(|tab| tab.session.as_ref() == Some(&row.id))
            .and_then(Conversation::control)
            .filter(|control| {
                matches_control(control, row, &self.model.read(cx).snapshot.epoch, None)
            })
            .and_then(|control| control.latest_turn.as_ref())
            .map(|t| t.id.clone());
        Some(MenuFork::capture(
            self.branch_origin(cx)?,
            row,
            reference,
            known_turn,
        ))
    }

    pub(in crate::desktop) fn fork_from_menu(
        &mut self,
        target: &MenuFork,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if !target.origin.current(self, cx) {
            return;
        }
        let target = target.clone();
        self.read_branch(target.source.clone(), w, cx, move |this, control, _, cx| {
            let point = this.model.read(cx).session(&target.source).and_then(|row| {
                let current = this.menu_fork_target(row, cx)?;
                let point = target.point(&control, row)?;
                (current.point(&control, row)? == point).then_some(point)
            });
            let Some(point) = point else {
                this.notices.show(
                    "This session changed. Choose a completed response to fork.".into(),
                    cx,
                );
                return;
            };
            this.launch(
                this.state(cx).active,
                &target.source,
                Intent::Fork { turn_id: point },
                cx,
            );
        });
    }

    // One explicit navigation or menu intent owns the result. Reading activity
    // avoids checkout inspection, provider startup and transcript loading.
    pub(super) fn read_branch(
        &mut self,
        session: String,
        window: &mut Window,
        cx: &mut Cx,
        apply: impl FnOnce(&mut Desktop, SessionControl, &mut Window, &mut Cx) + 'static,
    ) {
        if !self.submissions.read(cx).online
            || self.state(cx).covered()
            || self.closing()
            || session.trim().is_empty()
        {
            return;
        }
        let Some(origin) = self.branch_origin(cx) else {
            return;
        };
        let floor = self.model.read(cx).snapshot.sequence;
        let ticket = id();
        self.branches.lookup = Some((ticket.clone(), session.clone()));
        let workspace = self.host.workspace.clone();
        let requested = session.clone();
        let job = tokio::task::spawn_blocking(move || workspace.read_session_activity(&requested));
        cx.spawn_in(window, async move |this, cx| {
            let result = job.await;
            let _ = this.update_in(cx, |this, w, cx| {
                if this
                    .branches
                    .lookup
                    .as_ref()
                    .is_none_or(|(id, _)| *id != ticket)
                {
                    return;
                }
                this.branches.lookup = None;
                if !origin.current(this, cx)
                    || !this.submissions.read(cx).online
                    || this.state(cx).covered()
                    || this.closing()
                    || this.state(cx).popover.is_some()
                {
                    return;
                }
                match result {
                    Ok(Ok(control))
                        if control.session_id == session
                            && control.summary.id == session
                            && control.epoch == origin.epoch
                            && control.sequence >= floor =>
                    {
                        apply(this, control, w, cx);
                    }
                    Ok(Err(error))
                        if error.session_id == session
                            && error.code == HistoryReadErrorCode::SessionNotFound =>
                    {
                        this.branches.deleted_forks.insert((origin.epoch, session));
                        this.notices.show("This session was deleted.".into(), cx);
                    }
                    _ => this
                        .notices
                        .show("Could not verify this session. Try again.".into(), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{MenuFork, Origin, SessionControl, TurnStatus};
    use bytebite_code_contracts::{ArchiveReason, SessionArchive};
    use serde_json::json;

    fn control() -> SessionControl {
        let text = json!({"preview":"test", "complete":true, "byteLength":"4", "textRef":{"id":"field","revision":"1"}});
        serde_json::from_value(json!({
            "epoch":"engine","sequence":15,"sessionId":"source",
            "summary":{"id":"source","title":"Source","workspace":"/test","provider":"test",
                "providerInstance":"instance","providerConversationReference":"conversation",
                "createdAtMs":0,"lastActivityAtMs":0,"latestTurnStatus":"completed","latestTurnStartedAtMs":1,
                "latestModelSelection":{"provider":"test","model":"test"},"pendingRequests":0},
            "latestTurn":{"id":"selected-turn","sessionId":"source","position":1,
                "origin":"user","status":"completed","startedAtMs":1,
                "modelProvider":text,"modelId":text,"runtimeMode":text,
                "itemCount":1,"requestCount":0,"noticeCount":0,"planCount":0,
                "hasUnfinishedContent":false,"hasUnfinishedMessageContent":false},
            "runtimePresent":false,"pendingRequests":[]
        })).unwrap()
    }

    fn other_tab() -> Origin {
        Origin {
            key: 1,
            session: Some("active".into()),
            generation: 4,
            revision: 2,
            epoch: "engine".into(),
        }
    }

    #[test]
    fn inactive_fork_requires_the_clicked_sessions_exact_checkpoint() {
        let mut control = control();
        let row = control.summary.clone();
        let target = MenuFork::capture(other_tab(), &row, "conversation", None);
        assert_eq!(
            target.point(&control, &row).as_deref(),
            Some("selected-turn")
        );
        control.latest_turn.as_mut().unwrap().session_id = "active".into();
        assert!(target.point(&control, &row).is_none());
        control.latest_turn.as_mut().unwrap().session_id = "source".into();
        let known = MenuFork::capture(other_tab(), &row, "conversation", Some("previous".into()));
        assert!(known.point(&control, &row).is_none());
        control.summary.provider_conversation_reference = None;
        assert!(target.point(&control, &row).is_none());
        control.summary = row.clone();
        control.summary.archive = Some(SessionArchive {
            archived_at_ms: 2.,
            reason: ArchiveReason::Manual,
        });
        assert!(target.point(&control, &row).is_none());
    }

    #[test]
    fn inactive_working_session_only_forks_its_original_earlier_point() {
        let mut control = control();
        control.latest_turn.as_mut().unwrap().status = TurnStatus::Working;
        control.summary.latest_turn_status = TurnStatus::Working;
        control.summary.earlier_fork_point = Some("earlier".into());
        let row = control.summary.clone();
        let target = MenuFork::capture(other_tab(), &row, "conversation", None);
        assert_eq!(target.point(&control, &row).as_deref(), Some("earlier"));
        control.summary.earlier_fork_point = Some("another".into());
        assert!(target.point(&control, &row).is_none());
    }
}
