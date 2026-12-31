//! The transcript and the controls are independent reads. Only a matching
//! active turn may bridge a connection gap, never an old approval.
use super::*;
use bytebite_code_contracts::SessionControl;

fn matches_turn(turn: &TurnOverview, row: &SessionSummary) -> bool {
    !turn.id.is_empty()
        && turn.session_id == row.id
        && turn.status == row.latest_turn_status
        && row
            .latest_turn_started_at_ms
            .is_none_or(|ms| ms == turn.started_at_ms)
        && row
            .steerable_turn_id
            .as_deref()
            .is_none_or(|id| id == turn.id)
}

pub(in crate::desktop) fn matches_control(
    control: &SessionControl,
    row: &SessionSummary,
    epoch: &str,
    parent: Option<&str>,
) -> bool {
    control.epoch == epoch
        && control.session_id == row.id
        && control.summary.id == row.id
        && row.side_chat_parent_id.as_deref() == parent
        && control.summary.side_chat_parent_id == row.side_chat_parent_id
        && row.side_chat_expires_at_ms.is_none()
        && control.summary.side_chat_expires_at_ms.is_none()
        && row.archive.is_none()
        && control.summary.archive.is_none()
        && row.latest_turn_started_at_ms == control.summary.latest_turn_started_at_ms
        && row.latest_turn_status == control.summary.latest_turn_status
        && control
            .latest_turn
            .as_ref()
            .is_some_and(|turn| matches_turn(turn, row))
}

fn preserve_newer(control: &mut SessionControl, current: Option<&SessionControl>) {
    if let Some(current) = current
        && current.epoch == control.epoch
        && current.session_id == control.session_id
        && current.summary.id == control.summary.id
        && current.sequence > control.sequence
    {
        control.clone_from(current);
    }
}

fn reconnect_turn<'a>(
    control: &'a SessionControl,
    row: &SessionSummary,
    epoch: &str,
) -> Option<&'a TurnOverview> {
    if row.latest_turn_status.is_active()
        && row.latest_turn_started_at_ms.is_some()
        && matches_control(control, row, epoch, row.side_chat_parent_id.as_deref())
    {
        control.latest_turn.as_ref()
    } else {
        None
    }
}

impl RetainedStop {
    fn matches(&self, row: &SessionSummary, epoch: &str) -> bool {
        self.epoch == epoch
            && self.parent == row.side_chat_parent_id
            && row.archive.is_none()
            && row.side_chat_expires_at_ms.is_none()
            && row.latest_turn_status.is_active()
            && row.latest_turn_started_at_ms.is_some()
            && matches_turn(&self.turn, row)
    }

    fn reconnect(
        control: Option<&SessionControl>,
        previous: Option<Box<Self>>,
        row: Option<&SessionSummary>,
        epoch: &str,
    ) -> Option<Box<Self>> {
        let row = row?;
        // A second gap can precede both recovery reads. Only a verified Stop
        // target survives, and a newer control always supersedes it.
        let Some(control) = control else {
            return previous.filter(|stop| stop.matches(row, epoch));
        };
        let turn = reconnect_turn(control, row, epoch)?;
        Some(Box::new(Self {
            epoch: control.epoch.clone(),
            parent: control.summary.side_chat_parent_id.clone(),
            turn: turn.clone(),
        }))
    }
}

impl Conversation {
    pub(in crate::desktop) fn current_fallback(&self) -> Option<&SessionControl> {
        let control = self.fallback_control.as_deref()?;
        let turn = control.latest_turn.as_ref()?;
        // SessionChanged and TurnChanged can land in different deliveries.
        matches_turn(turn, &control.summary).then_some(control)
    }

    pub(in crate::desktop) fn install_history(&mut self, mut history: History) {
        // History::through is a separate fence for items, independent of control.sequence.
        if self.archive.is_none() {
            let current = self
                .history
                .as_ref()
                .map(|h| &h.control)
                .or(self.fallback_control.as_deref());
            preserve_newer(&mut history.control, current);
        }
        self.retained_stop = None;
        self.fallback_control = None;
        self.history = Some(history.into());
    }

    pub(in crate::desktop) fn retain_stop(
        &mut self,
        row: Option<&SessionSummary>,
        epoch: &str,
        sequence: u32,
    ) {
        let previous = self.retained_stop.take();
        self.retained_stop = RetainedStop::reconnect(self.control(), previous, row, epoch);
        self.control_floor = sequence;
        self.history = None;
        self.fallback_control = None;
    }

    pub(in crate::desktop) fn observe_fallback(
        &mut self,
        event: &EngineEvent,
        model: &Model,
    ) -> bool {
        use EngineUpdate::*;
        match &event.update {
            ItemChanged { .. } | ContentAppended { .. } => return false,
            SessionRemoved { .. } | SessionArchived { .. } => {
                self.retained_stop = None;
                self.fallback_control = None;
                self.control_floor = event.sequence;
                return false;
            }
            _ => {}
        }
        self.control_floor = event.sequence;
        if let Some(control) = &mut self.fallback_control {
            crate::history::control_event(control, event);
            if control.summary.side_chat_expires_at_ms.is_some()
                || control.summary.archive.is_some()
            {
                self.fallback_control = None;
            }
        }
        if self.control().is_some() {
            return false;
        }
        match &event.update {
            SessionChanged { session } => {
                if self
                    .retained_stop
                    .as_deref()
                    .is_some_and(|stop| !stop.matches(session, &model.snapshot.epoch))
                {
                    self.retained_stop = None;
                }
                // Closing keeps the side tab for Undo, but revokes its
                // controls. A restored settled turn needs a fresh read, too.
                let previous = model.session(&session.id);
                if session.side_chat_parent_id.is_some()
                    && session.side_chat_expires_at_ms.is_none()
                    && previous.is_some_and(|row| row.side_chat_expires_at_ms.is_some())
                {
                    return true;
                }
                // A failed read must not run again for every streamed token.
                (session.latest_turn_status.is_active() || session.pending_requests > 0)
                    && previous.is_none_or(|row| {
                        row.latest_turn_started_at_ms != session.latest_turn_started_at_ms
                            || row.latest_turn_status != session.latest_turn_status
                            || (row.pending_requests == 0 && session.pending_requests > 0)
                    })
            }
            TurnChanged { turn, .. } => {
                if let Some(stop) = &mut self.retained_stop
                    && stop.turn.position <= turn.position
                {
                    if stop.turn.id == turn.id
                        && stop.turn.session_id == turn.session_id
                        && stop.turn.started_at_ms == turn.started_at_ms
                        && stop.turn.position == turn.position
                        && turn.status.is_active()
                    {
                        stop.turn.clone_from(turn);
                    } else {
                        self.retained_stop = None;
                    }
                }
                false
            }
            _ => false,
        }
    }
}

impl Desktop {
    pub(super) fn side_turn<'a>(&self, key: TabId, cx: &'a App) -> Option<&'a TurnOverview> {
        // Closing a side chat also needs a fresh background-task and approval state.
        if !self.submissions.read(cx).online || self.tab(key, cx)?.control().is_none() {
            return None;
        }
        self.side_stop_turn(key, cx)
    }

    pub(in crate::desktop) fn side_stop_turn<'a>(
        &self,
        key: TabId,
        cx: &'a App,
    ) -> Option<&'a TurnOverview> {
        let row = self.summary(key, cx)?;
        let parent = row.side_chat_parent_id.as_deref()?;
        let tab = self.tab(key, cx)?;
        if let Some(control) = tab.control() {
            if !matches_control(
                control,
                row,
                &self.model.read(cx).snapshot.epoch,
                Some(parent),
            ) {
                return None;
            }
            return control.latest_turn.as_ref();
        }
        tab.retained_stop
            .as_deref()
            .filter(|stop| stop.matches(row, &self.model.read(cx).snapshot.epoch))
            .map(|stop| &stop.turn)
    }

    pub(in crate::desktop) fn read_fallback_control(
        &mut self,
        key: TabId,
        window: &Window,
        cx: &mut Cx,
    ) {
        self.start_control_read(key, true, window, cx);
    }

    fn start_control_read(&mut self, key: TabId, retry: bool, window: &Window, cx: &mut Cx) {
        let Some(row) = self.summary(key, cx) else {
            return;
        };
        let parent = row.side_chat_parent_id.clone();
        if row.archive.is_some()
            || row.side_chat_expires_at_ms.is_some()
            || (parent.is_none()
                && !row.latest_turn_status.is_active()
                && row.pending_requests == 0)
        {
            return;
        }
        let session = row.id.clone();
        let epoch = self.model.read(cx).snapshot.epoch.clone();
        let tab = self.tabs[&key].read(cx);
        if tab.control_reading || tab.history.is_some() || tab.archive.is_some() {
            return;
        }
        let generation = tab.generation;
        self.tabs[&key].update(cx, |tab, _| tab.control_reading = true);

        let engine = self.host.workspace.clone();
        let read = tokio::task::spawn_blocking(move || engine.read_session_activity(&session));
        cx.spawn_in(window, async move |this, cx| {
            let result = read.await;
            let _ = this.update_in(cx, |this, w, cx| {
                let Some(view) = this.tabs.get(&key) else {
                    return;
                };
                view.update(cx, |tab, _| tab.control_reading = false);
                let tab = view.read(cx);
                if tab.history.is_some() || tab.archive.is_some() {
                    return;
                }
                let changed =
                    tab.generation != generation || this.model.read(cx).snapshot.epoch != epoch;
                let mut missed = changed;
                let fresh = result.ok().and_then(Result::ok).and_then(|mut control| {
                    if changed || tab.session.as_ref() != Some(&control.session_id) {
                        return None;
                    }
                    let Some(events) = tab.loading.events(control.sequence) else {
                        missed = true;
                        return None;
                    };
                    for event in events {
                        crate::history::control_event(&mut control, event);
                    }
                    // Opening may have ended before the worker returned. Don't
                    // revive a request answered since the worker read it.
                    if control.sequence < tab.control_floor {
                        missed = true;
                        return None;
                    }
                    let row = this.model.read(cx).session(&control.session_id)?;
                    matches_control(&control, row, &epoch, parent.as_deref()).then_some(control)
                });
                let Some(control) = fresh else {
                    if retry && missed {
                        this.start_control_read(key, false, w, cx);
                    }
                    return;
                };
                if tab
                    .fallback_control
                    .as_ref()
                    .is_some_and(|current| current.sequence >= control.sequence)
                {
                    return;
                }
                view.update(cx, |tab, _| {
                    tab.retained_stop = None;
                    tab.fallback_control = Some(Box::new(control));
                });

                if this.submissions.read(cx).online && parent.is_some() {
                    this.sync_close(w, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{RetainedStop, SessionControl, matches_control, preserve_newer, reconnect_turn};
    use serde_json::json;
    fn side_control() -> SessionControl {
        let text = json!({"preview":"test", "complete":true, "byteLength":"4", "textRef":{"id":"field","revision":"1"}});
        serde_json::from_value(json!({
            "epoch":"engine","sequence":15,"sessionId":"side",
            "summary":{"id":"side","title":"Side chat","workspace":"/test","provider":"test",
                "sideChatParentId":"parent","providerInstance":"test","createdAtMs":0,
                "lastActivityAtMs":0,"latestTurnStatus":"working","latestTurnStartedAtMs":1,
                "latestModelSelection":{"provider":"test","model":"test"},"pendingRequests":0},
            "latestTurn":{"id":"turn","sessionId":"side","position":0,
                "origin":"user","status":"working","startedAtMs":1,
                "modelProvider":text,"modelId":text,"runtimeMode":text,
                "itemCount":1,"requestCount":0,"noticeCount":0,"planCount":0,
                "hasUnfinishedContent":true,"hasUnfinishedMessageContent":true},
            "runtimePresent":true,"pendingRequests":[]
        }))
        .unwrap()
    }

    #[test]
    fn failed_transcript_can_still_control_only_the_same_current_turn() {
        let mut control = side_control();
        let row = control.summary.clone();
        assert!(matches_control(&control, &row, "engine", Some("parent")));
        assert!(!matches_control(
            &control,
            &row,
            "new engine",
            Some("parent")
        ));
        assert!(!matches_control(
            &control,
            &row,
            "engine",
            Some("unrelated")
        ));
        let mut next = row.clone();
        next.latest_turn_started_at_ms = Some(2.);
        assert!(!matches_control(&control, &next, "engine", Some("parent")));
        control.latest_turn.as_mut().unwrap().session_id = "another".into();
        assert!(!matches_control(&control, &row, "engine", Some("parent")));
    }

    #[test]
    fn reconnect_keeps_only_a_matching_active_main_turn() {
        let mut control = side_control();
        control.summary.side_chat_parent_id = None;
        let mut row = control.summary.clone();
        assert!(matches_control(&control, &row, "engine", None));
        assert_eq!(reconnect_turn(&control, &row, "engine").unwrap().id, "turn");
        assert!(reconnect_turn(&control, &row, "other").is_none());
        row.steerable_turn_id = Some("later".into());
        assert!(reconnect_turn(&control, &row, "engine").is_none());
        row.steerable_turn_id = None;
        row.latest_turn_started_at_ms = None;
        control.summary.latest_turn_started_at_ms = None;
        assert!(reconnect_turn(&control, &row, "engine").is_none());
    }

    #[test]
    fn main_and_side_stop_survive_repeated_gaps_before_reads_return() {
        for parent in [None, Some("parent".into())] {
            let mut control = side_control();
            control.summary.side_chat_parent_id = parent;
            let row = Some(&control.summary);
            let first = RetainedStop::reconnect(Some(&control), None, row, "engine");
            let second = RetainedStop::reconnect(None, first, row, "engine");
            let third = RetainedStop::reconnect(None, second, row, "engine").unwrap();
            assert_eq!(third.turn.id, "turn");
            assert!(RetainedStop::reconnect(None, Some(third), row, "new engine").is_none());
        }
    }

    #[test]
    fn repeated_gap_revokes_stop_when_identity_or_availability_changes() {
        let control = side_control();
        let row = &control.summary;
        let revoked = |next: Option<&super::SessionSummary>| {
            let first = RetainedStop::reconnect(Some(&control), None, Some(row), "engine").unwrap();
            assert!(RetainedStop::reconnect(None, Some(first), next, "engine").is_none());
        };
        revoked(None);
        let mut next = row.clone();
        next.id = "other".into();
        revoked(Some(&next));
        let mut next = row.clone();
        next.side_chat_parent_id = None;
        revoked(Some(&next));
        let mut next = row.clone();
        next.latest_turn_started_at_ms = None;
        revoked(Some(&next));
        next.latest_turn_started_at_ms = Some(2.);
        revoked(Some(&next));
        let mut next = row.clone();
        next.steerable_turn_id = Some("later".into());
        revoked(Some(&next));
        let mut next = row.clone();
        next.latest_turn_status = super::TurnStatus::Interrupted;
        revoked(Some(&next));
        let mut next = row.clone();
        next.side_chat_expires_at_ms = Some(5.);
        revoked(Some(&next));
        let mut next = row.clone();
        next.archive =
            Some(serde_json::from_value(json!({"archivedAtMs":5, "reason":"manual"})).unwrap());
        revoked(Some(&next));
    }

    #[test]
    fn opening_an_older_transcript_cannot_restore_a_stopped_turn() {
        let mut loaded = side_control();
        let mut newer = loaded.clone();
        newer.sequence += 1;
        newer.latest_turn.as_mut().unwrap().status = super::TurnStatus::Interrupted;
        newer.summary.latest_turn_status = super::TurnStatus::Interrupted;
        newer.epoch = "other".into();
        preserve_newer(&mut loaded, Some(&newer));
        assert!(loaded.latest_turn.as_ref().unwrap().status.is_active());
        newer.epoch = loaded.epoch.clone();
        preserve_newer(&mut loaded, Some(&newer));
        assert!(!loaded.latest_turn.unwrap().status.is_active());
    }
}
