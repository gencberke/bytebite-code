//! Stop and confirmation stay available even when a side transcript page
//! fails to load. The engine control is independent of the history collection.
use super::*;
use bytebite_code_contracts::SessionControl;

fn matches_side(control: &SessionControl, row: &SessionSummary, epoch: &str, parent: &str) -> bool {
    control.epoch == epoch
        && control.session_id == row.id
        && control.summary.id == row.id
        && row.side_chat_parent_id.as_deref() == Some(parent)
        && control.summary.side_chat_parent_id == row.side_chat_parent_id
        && row.side_chat_expires_at_ms.is_none()
        && control.summary.side_chat_expires_at_ms.is_none()
        && row.archive.is_none()
        && control.summary.archive.is_none()
        && row.latest_turn_started_at_ms == control.summary.latest_turn_started_at_ms
        && row.latest_turn_status == control.summary.latest_turn_status
        && control.latest_turn.as_ref().is_some_and(|turn| {
            !turn.id.is_empty()
                && turn.session_id == row.id
                && turn.status == row.latest_turn_status
                && row
                    .latest_turn_started_at_ms
                    .is_none_or(|ms| ms == turn.started_at_ms)
        })
}

impl Desktop {
    pub(super) fn side_turn(&self, key: TabId) -> Option<&TurnOverview> {
        let row = self.summary(key)?;
        let control = self.tabs.get(&key)?.control()?;
        if !self.online
            || !matches_side(
                control,
                row,
                &self.model.snapshot.epoch,
                row.side_chat_parent_id.as_deref()?,
            )
        {
            return None;
        }
        control.latest_turn.as_ref()
    }

    pub(in crate::desktop) fn read_side_control(
        &mut self,
        key: TabId,
        window: &Window,
        cx: &mut Cx,
    ) {
        let Some(row) = self.summary(key) else { return };
        let Some(parent) = row.side_chat_parent_id.clone() else {
            return;
        };
        let session = row.id.clone();
        let epoch = self.model.snapshot.epoch.clone();
        let generation = self.tabs[&key].generation;
        let engine = self.host.engine.clone();
        let read = tokio::task::spawn_blocking(move || engine.read_session_control(&session));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(mut control)) = read.await else {
                return;
            };
            let _ = this.update_in(cx, |this, w, cx| {
                if !this.online || this.model.snapshot.epoch != epoch {
                    return;
                }
                let Some(tab) = this.tabs.get_mut(&key).filter(|tab| {
                    tab.generation == generation
                        && tab.history.is_none()
                        && tab.session.as_ref() == Some(&control.session_id)
                }) else {
                    return;
                };
                for event in tab.opening.iter().flatten() {
                    crate::history::control_event(&mut control, event);
                }
                let Some(row) = this.model.session(&control.session_id) else {
                    return;
                };
                if !matches_side(&control, row, &epoch, &parent)
                    || tab
                        .side_control
                        .as_ref()
                        .is_some_and(|current| current.sequence >= control.sequence)
                {
                    return;
                }
                tab.side_control = Some(Box::new(control));
                this.sync_close(w, cx);
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{SessionControl, matches_side};
    use serde_json::json;
    #[test]
    fn failed_transcript_can_still_control_only_the_same_current_turn() {
        let text = json!({"preview":"test", "complete":true, "byteLength":"4", "textRef":{"id":"field","revision":"1"}});
        let mut control: SessionControl = serde_json::from_value(json!({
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
        .unwrap();
        let row = control.summary.clone();
        assert!(matches_side(&control, &row, "engine", "parent"));
        assert!(!matches_side(&control, &row, "new engine", "parent"));
        assert!(!matches_side(&control, &row, "engine", "unrelated"));
        let mut next = row.clone();
        next.latest_turn_started_at_ms = Some(2.);
        assert!(!matches_side(&control, &next, "engine", "parent"));
        control.latest_turn.as_mut().unwrap().session_id = "another".into();
        assert!(!matches_side(&control, &row, "engine", "parent"));
    }
}
