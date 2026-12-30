//! Only an adopted, visible conversation can acknowledge the host's read token.
//! A token may change when another device sets a reminder on the same turn.
use super::*;
use bytebite_code_contracts::SessionControl;

struct Seen {
    epoch: String,
    session: String,
    turn: Option<String>,
    at: f64,
    status: TurnStatus,
    requests: u32,
    questions: u32,
    activity: String,
    retry: bool,
    retried: bool,
}

impl Seen {
    fn same_position(&self, control: &SessionControl) -> bool {
        let row = &control.summary;
        self.epoch == control.epoch
            && self.session == row.id
            && self.turn.as_ref() == control.latest_turn.as_ref().map(|turn| &turn.id)
            && self.at == row.last_activity_at_ms
            && self.status == row.latest_turn_status
            && self.requests == row.pending_requests
            && self.questions == row.pending_questions
    }
}

#[derive(Default)]
pub(super) struct Receipt {
    seen: Option<Seen>,
    shown: bool,
    fresh: bool,
    task: Option<Task<()>>,
}

impl Receipt {
    pub(super) fn adopt(&mut self) {
        self.fresh = true;
    }

    pub(super) fn hide(&mut self) {
        if self.shown {
            self.fresh = false;
            self.shown = false;
        }
        self.pause();
    }

    /// Losing the page or route is not a new visit. Preserve the position
    /// that protects a reminder set while this conversation was open.
    pub(super) fn pause(&mut self) {
        if self.task.take().is_some()
            && let Some(seen) = &mut self.seen
        {
            seen.retry = !seen.retried;
        }
    }

    fn accepted(&mut self, view: &SessionView, token: &str, sequence: u32, accepted: bool) -> bool {
        let Some(seen) = &mut self.seen else {
            return false;
        };
        if view.activity != token || seen.activity != token || !seen.same_position(&view.control) {
            return false;
        }
        // Unrelated sequence changes or a lost route must not consume a
        // failed token's single retry. Success still needs the exact revision.
        seen.retry = !accepted && !seen.retried;
        accepted && self.shown && view.control.sequence == sequence
    }

    fn present(&mut self, view: &SessionView) -> Option<Call> {
        let returning = !self.shown;
        if !returning && !self.fresh {
            return None;
        }
        self.shown = true;
        self.fresh = false;
        let control = &view.control;
        let row = &control.summary;
        if row.archive.is_some() || view.activity.is_empty() {
            return None;
        }
        let mut retried = false;
        if let Some(previous) = &self.seen
            && previous.epoch == control.epoch
            && previous.session == row.id
        {
            if previous.activity == view.activity {
                if !previous.retry || !previous.same_position(control) {
                    return None;
                }
                retried = true;
            } else if !returning && previous.same_position(control) {
                return None;
            }
        }
        self.task = None;
        self.seen = Some(Seen {
            epoch: control.epoch.clone(),
            session: row.id.clone(),
            turn: control.latest_turn.as_ref().map(|turn| turn.id.clone()),
            at: row.last_activity_at_ms,
            status: row.latest_turn_status,
            requests: row.pending_requests,
            questions: row.pending_questions,
            activity: view.activity.clone(),
            retry: false,
            retried,
        });
        row.unread.then(|| Call::MarkRead {
            session_id: control.session_id.clone(),
            activity: view.activity.clone(),
        })
    }
}

impl PeerView {
    fn conversation_visible(&self) -> bool {
        self.project_start.is_none()
            && self.window_visible
            && !self.reader_paused
            && !self.disconnected
            && self.files.is_none()
            && self.terminal.is_none()
            && self.import.is_none()
            && self.reading.is_none()
            && self.jump.is_none()
            && self.peer.permits(Scope::Read)
            && self.live_history()
            && self.session.as_ref().is_some_and(|view| {
                let control = &view.control;
                control.summary.archive.is_none()
                    && self.selected.as_ref() == Some(&control.session_id)
                    && self
                        .snapshot
                        .as_ref()
                        .is_some_and(|s| s.epoch == control.epoch)
                    && self
                        .page
                        .as_ref()
                        .is_some_and(|p| p.sequence >= control.sequence)
            })
    }

    fn read_ready(&mut self, visible: bool) -> bool {
        if !visible || !self.window_visible {
            self.receipt.hide();
            return false;
        }
        if !self.conversation_visible() {
            self.receipt.pause();
            return false;
        }
        // A queued follow-up reload must not starve a freshly adopted page.
        self.receipt.fresh || (!self.receipt.shown && self.loading.is_none())
    }

    pub(super) fn sync_read_receipt(&mut self, visible: bool, cx: &mut Context<Self>) {
        if !self.read_ready(visible) {
            return;
        }
        let Some(view) = &self.session else { return };
        if !self.remote.readable(&self.peer) {
            self.receipt.pause();
            return;
        }
        let Some(call) = self.receipt.present(view) else {
            return;
        };
        let peer = self.peer.clone();
        let remote = self.remote.clone();
        let sequence = view.control.sequence;
        let token = view.activity.clone();
        self.receipt.task = Some(cx.spawn(async move |this, cx| {
            let result = owned_read(async move {
                if !remote.readable(&peer) {
                    return false;
                }
                matches!(remote.peer_request(&peer, call).await, Ok(Reply::Accepted))
            })
            .await;
            let _ = this.update(cx, |this, cx| {
                this.receipt.task = None;
                if !this.session.as_ref().is_some_and(|view| {
                    this.receipt
                        .accepted(view, &token, sequence, matches!(result, Ok(true)))
                }) || !this.conversation_visible()
                    || !this.remote.readable(&this.peer)
                {
                    return;
                }
                let (Some(view), Some(snapshot)) = (&mut this.session, &mut this.snapshot) else {
                    return;
                };
                if apply_receipt(
                    view,
                    snapshot,
                    &mut this.reads,
                    chrono::Utc::now().timestamp_millis(),
                ) {
                    cx.notify();
                }
            });
        }));
    }
}

fn apply_receipt(
    view: &mut SessionView,
    snapshot: &mut Snapshot,
    reads: &mut crate::activity::state::ReadTimes,
    now: i64,
) -> bool {
    let control = &mut view.control;
    if control.epoch != snapshot.epoch || control.sequence < snapshot.sequence {
        return false;
    }
    let Some(row) = snapshot
        .sessions
        .iter_mut()
        .find(|row| row.id == control.session_id)
    else {
        return false;
    };
    if row.archive.is_some() || control.summary.archive.is_some() {
        return false;
    }
    control.summary.unread = false;
    reads.changed(row, &control.summary, now);
    row.unread = false;
    true
}

#[cfg(test)]
mod tests {
    use super::{Call, Receipt, Scope, SessionView, Snapshot, apply_receipt};
    #[cfg(feature = "driver")]
    use super::{Palette, PeerView, Remote, Retained, TurnOverview, TurnStatus, retention};
    #[cfg(feature = "driver")]
    use gpui::{AppContext, Context};
    use serde_json::{from_value, json};

    fn conversation() -> SessionView {
        SessionView {
            control: from_value(json!({
                "epoch":"store","sequence":11,"sessionId":"s","runtimePresent":true,
                "summary":{
                    "id":"s","title":"Session","workspace":"test","provider":"test","providerInstance":"test",
                    "createdAtMs":0,"lastActivityAtMs":0,"latestTurnStatus":"completed","unread":true,
                    "latestModelSelection":{"provider":"test","model":"test"},"pendingRequests":0
                },
                "pendingRequests":[]
            })).unwrap(),
            activity: "first".into(),
            revision: "revision".into(),
            template: None,
            editable: None,
            catalogs: Default::default(),
        }
    }

    #[cfg(feature = "driver")]
    #[gpui::test]
    fn only_the_visible_selected_history_can_request_a_read(cx: &mut gpui::TestAppContext) {
        Remote::with_local_account(|remote| {
            cx.update(|cx| {
                let peer = retention::tests::connected_peer("account", "host", "grant", &["read"]);
                let view = cx.new(|cx| {
                    let mut view = PeerView::new(
                        remote, peer, "Remote".into(), Palette::new(false, false), Retained::default(), Default::default(), cx,
                    );
                    // Cancel the initial dial before the executor gets a turn.
                    view.lease = None;
                    view
                });
                view.update(cx, |view, cx| {
                    view.selected = Some("s".into());
                    view.snapshot = Some(from_value(json!({
                        "epoch":"store","sequence":11,"providerUpdates":{"checksEnabled":false,"entries":[]},
                        "projects":[],"sessions":[]
                    })).unwrap());
                    view.session = Some(conversation());
                    assert!(!view.conversation_visible());
                    view.page = Some(from_value(json!({
                        "epoch":"store","sequence":11,"sessionId":"s","entries":[],
                        "hasOlder":false,"hasNewer":false
                    })).unwrap());
                    assert!(view.conversation_visible());
                    view.set_window_visible(false, cx);
                    assert!(!view.conversation_visible());
                    view.set_window_visible(true, cx);
                    assert!(view.conversation_visible());
                    view.archived = true;
                    assert!(!view.conversation_visible());
                    view.archived = false;
                    view.selected = Some("different".into());
                    assert!(!view.conversation_visible());
                    view.selected = Some("s".into());
                    // A visible conversation without an active grant cannot dispatch.
                    view.sync_read_receipt(true, cx);
                    assert!(view.receipt.task.is_none());
                });
            });
            cx.run_until_parked();
        });
    }

    #[cfg(feature = "driver")]
    fn with_reader(
        cx: &mut gpui::TestAppContext,
        run: impl FnOnce(&mut PeerView, &mut Context<PeerView>),
    ) {
        Remote::with_local_account(|remote| {
            cx.update(|cx| {
                let mut status = retention::tests::status("account", "host", "grant", &["read"]);
                status.client.origin = Some("server".into());
                remote.test_reader_directory(&status.client);
                let peer = status.devices().pop().unwrap().peer.unwrap();
                let view = cx.new(|cx| PeerView::new(
                    remote, peer, "Remote".into(), Palette::new(false, false), Retained::default(), Default::default(), cx,
                ));
                view.update(cx, |view, cx| {
                    // Keep all transport work queued until the test drops the tasks.
                    view.lease = None;
                    view.selected = Some("s".into());
                    view.snapshot = Some(from_value(json!({
                        "epoch":"store","sequence":11,"providerUpdates":{"checksEnabled":false,"entries":[]},
                        "projects":[],"sessions":[]
                    })).unwrap());
                    view.session = Some(conversation());
                    view.page = Some(from_value(json!({
                        "epoch":"store","sequence":11,"sessionId":"s","entries":[],
                        "hasOlder":false,"hasNewer":false
                    })).unwrap());
                    run(view, cx);
                    view.lease = None;
                    view.loading = None;
                    view.receipt.pause();
                });
            });
            cx.run_until_parked();
        });
    }

    #[cfg(feature = "driver")]
    #[gpui::test]
    fn earlier_turns_do_not_acknowledge_a_new_answer_until_jump_to_latest(
        cx: &mut gpui::TestAppContext,
    ) {
        with_reader(cx, |view, cx| {
            let text = json!({"preview":"test","complete":true,"byteLength":"4",
                "textRef":{"id":"field","revision":"1"}});
            let latest: TurnOverview = from_value(json!({
                "id":"new","sessionId":"s","position":2,"origin":"user","status":"completed",
                "startedAtMs":1,"modelProvider":text,"modelId":text,"runtimeMode":text,
                "itemCount":1,"requestCount":0,"noticeCount":0,"planCount":0,
                "hasUnfinishedContent":false,"hasUnfinishedMessageContent":false
            }))
            .unwrap();
            let mut previous = latest.clone();
            previous.id = "previous".into();
            let page = view.page.as_mut().unwrap();
            page.has_newer = true;
            page.entries = vec![previous];
            let session = view.session.as_mut().unwrap();
            session.control.latest_turn = Some(latest.clone());
            session.control.sequence = 12;
            view.receipt.adopt();
            view.sync_read_receipt(true, cx);
            assert!(view.receipt.task.is_none());
            // A page can claim to be latest yet predate the new turn or its completion.
            view.page.as_mut().unwrap().has_newer = false;
            view.sync_read_receipt(true, cx);
            assert!(view.receipt.task.is_none());
            view.page.as_mut().unwrap().entries = vec![latest];
            view.sync_read_receipt(true, cx);
            assert!(view.receipt.task.is_none());
            let page = view.page.as_mut().unwrap();
            page.sequence = 12;
            page.entries[0].status = TurnStatus::Working;
            view.sync_read_receipt(true, cx);
            assert!(view.receipt.task.is_none());
            view.page.as_mut().unwrap().entries[0].status = TurnStatus::Completed;
            view.loading = Some(cx.spawn(async |_, _| std::future::pending().await));
            view.sync_read_receipt(true, cx);
            assert!(
                view.receipt.task.is_some(),
                "a fresh page must not wait for the next reload"
            );
        });
    }

    #[cfg(feature = "driver")]
    #[gpui::test]
    fn refresh_and_wait_retries_preserve_the_reminder_and_revision_floor(
        cx: &mut gpui::TestAppContext,
    ) {
        with_reader(cx, |view, cx| {
            view.session.as_mut().unwrap().control.summary.unread = false;
            view.sync_read_receipt(true, cx);
            let page = view.page.take();
            view.sync_read_receipt(true, cx);
            view.page = page;
            let mut reminder = conversation();
            reminder.activity = "manual".into();
            view.session = Some(reminder);
            view.receipt.adopt();
            view.sync_read_receipt(true, cx);
            assert!(view.receipt.task.is_none(), "Refresh is not a new visit");

            let snapshot = view.snapshot.clone();
            let page = view.page.clone();
            // A lost Wait after install, then another while the first overview is pending.
            for _ in 0..2 {
                view.disconnect(cx);
                assert_eq!(
                    view.incoming_reads.as_ref().unwrap().floor(&view.peer),
                    Some(("store".into(), 11))
                );
                view.sync_read_receipt(true, cx);
                assert!(view.receipt.task.is_none());
            }
            view.lease = None;
            view.disconnected = false;
            view.snapshot = snapshot;
            view.page = page;
            let mut reminder = conversation();
            reminder.activity = "manual".into();
            view.session = Some(reminder);
            view.receipt.adopt();
            view.sync_read_receipt(true, cx);
            assert!(
                view.receipt.task.is_none(),
                "Wait recovery is not a new visit"
            );
            view.set_window_visible(false, cx);
            view.set_window_visible(true, cx);
            view.sync_read_receipt(true, cx);
            assert!(
                view.receipt.task.is_some(),
                "a real return acknowledges the reminder"
            );
            view.disconnect(cx);
            assert!(view.receipt.task.is_none());
            view.stop_reconnecting(cx);
            assert!(view.incoming_reads.is_none() && view.receipt.seen.is_none());
        });
    }

    #[cfg(feature = "driver")]
    #[gpui::test]
    fn a_route_gap_preserves_the_reader_but_a_replaced_grant_drops_it(
        cx: &mut gpui::TestAppContext,
    ) {
        with_reader(cx, |view, cx| {
            view.sync_read_receipt(true, cx);
            assert!(view.receipt.task.is_some());
            let mut unavailable = retention::tests::status("account", "host", "grant", &["read"]);
            unavailable.client.origin = Some("server".into());
            unavailable.client.connections[0].connected = false;
            let offline = crate::remote::Directory::read(&unavailable.client, None).unwrap();
            view.clear_read_marks(Some(&offline));
            assert!(view.receipt.task.is_none() && view.receipt.seen.is_some());
            view.remote.test_reader_directory(&unavailable.client);
            view.disconnect(cx);
            assert!(view.incoming_reads.is_some() && view.receipt.seen.is_some());
            let mut other = retention::tests::status("account", "host", "other", &["read"]);
            other.client.origin = Some("server".into());
            let replaced = crate::remote::Directory::read(&other.client, Some(&offline)).unwrap();
            view.clear_read_marks(Some(&replaced));
            assert!(view.incoming_reads.is_none() && view.receipt.seen.is_none());
        });
    }

    #[test]
    fn an_open_reader_respects_manual_unread_until_reselection_or_return() {
        let mut view = conversation();
        let mut receipt = Receipt::default();
        let call = receipt.present(&view).unwrap();
        assert_eq!(call.scope(), Scope::Read);
        assert!(!call.requires_session_controls());
        assert!(
            matches!(call, Call::MarkRead { session_id, activity } if session_id == "s" && activity == "first")
        );
        assert!(receipt.accepted(&view, "first", 11, true));
        view.control.sequence += 1;
        view.activity = "reminder".into();
        receipt.adopt();
        assert!(receipt.present(&view).is_none());
        assert!(!receipt.accepted(&view, "first", 11, true));
        receipt.hide();
        assert!(
            matches!(receipt.present(&view), Some(Call::MarkRead { activity, .. }) if activity == "reminder")
        );
        receipt.hide();
        assert!(receipt.present(&view).is_none());
        let mut reselected = Receipt::default();
        assert!(reselected.present(&view).is_some());
        view.control.summary.pending_requests += 1;
        view.activity = "question".into();
        reselected.adopt();
        assert!(
            matches!(reselected.present(&view), Some(Call::MarkRead { activity, .. }) if activity == "question")
        );
    }

    #[test]
    fn a_failed_read_can_retry_after_an_unrelated_sequence_advance() {
        let mut receipt = Receipt::default();
        let mut view = conversation();
        assert!(receipt.present(&view).is_some());
        view.control.sequence += 1;
        assert!(!receipt.accepted(&view, "first", 11, false));
        assert!(receipt.present(&view).is_none());
        receipt.adopt();
        assert!(receipt.present(&view).is_some());
        view.control.sequence += 1;
        assert!(!receipt.accepted(&view, "first", 12, true));
        receipt.adopt();
        assert!(receipt.present(&view).is_none());
    }

    #[test]
    fn retry_requires_a_fresh_control_with_the_same_token() {
        let mut receipt = Receipt::default();
        let mut view = conversation();
        assert!(receipt.present(&view).is_some());
        assert!(!receipt.accepted(&view, "first", 11, false));
        assert!(receipt.present(&view).is_none());
        receipt.adopt();
        assert!(receipt.present(&view).is_some());
        assert!(!receipt.accepted(&view, "first", 11, false));
        for _ in 0..3 {
            receipt.adopt();
            assert!(receipt.present(&view).is_none());
        }
        view.activity = "reminder".into();
        view.control.sequence += 1;
        receipt.adopt();
        assert!(receipt.present(&view).is_none());
        view.control.summary.archive =
            Some(from_value(json!({"archivedAtMs":22,"reason":"manual"})).unwrap());
        assert!(Receipt::default().present(&view).is_none());
    }

    #[test]
    fn an_accepted_read_only_changes_its_current_overview_and_starts_the_grace_period() {
        use crate::activity::state::{ReadTimes, SessionState};
        let mut view = conversation();
        let mut snapshot: Snapshot = from_value(json!({
            "epoch":"store","sequence":12,"providerUpdates":{"checksEnabled":false,"entries":[]},
            "projects":[],"sessions":[]
        }))
        .unwrap();
        snapshot.sessions.push(view.control.summary.clone());
        let mut reads = ReadTimes::default();
        assert!(!apply_receipt(&mut view, &mut snapshot, &mut reads, 90_000));
        assert!(snapshot.sessions[0].unread);
        snapshot.sequence = 11;
        snapshot.epoch = "replacement".into();
        assert!(!apply_receipt(&mut view, &mut snapshot, &mut reads, 90_000));
        snapshot.epoch = "store".into();
        assert!(apply_receipt(&mut view, &mut snapshot, &mut reads, 90_000));
        assert!(!snapshot.sessions[0].unread && !view.control.summary.unread);
        assert_eq!(
            reads.expiry(&snapshot.sessions[0], SessionState::Done),
            Some(120_000)
        );
    }
}
