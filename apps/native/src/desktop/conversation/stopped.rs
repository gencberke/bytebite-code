use super::*;
use bytebite_code_contracts::{HistoryTextRef, TurnOrigin};
use recall::Recall;

pub(super) fn review_comments(text: &str) -> bool {
    text.split("\n\nReview comments\n\n")
        .skip(1)
        .chain(text.strip_prefix("Review comments\n\n"))
        .any(|part| {
            part.lines()
                .next()
                .is_some_and(|line| line.len() >= 3 && line.bytes().all(|c| c == b'`'))
        })
}

fn can_restore_side_text(
    turn: &TurnOverview,
    message: &HistoryItem,
    modes: Option<&WorkModes>,
) -> bool {
    turn.status == TurnStatus::Interrupted
        && turn.origin == TurnOrigin::User
        && turn.id == message.turn_id
        && turn.session_id == message.session_id
        && turn.text_only_retry != Some(false)
        && message.kind == ItemKind::UserMessage
        && message.sender_session_id.is_none()
        && message.child_request.is_none()
        && message.attachments.as_ref().is_none_or(Vec::is_empty)
        && message.skills.as_ref().is_none_or(Vec::is_empty)
        && !review_comments(&message.text.preview)
        && (!message.text.complete || !message.text.preview.trim().is_empty())
        // runtime_mode is a display label, not the provider's mode ID.
        && modes.is_some_and(|current| turn.work_modes.as_ref()==Some(current))
}

impl Desktop {
    // Side chat owns a separate, transient draft. Only main Sessions can
    // adopt saved files through the durable recall path.
    fn stopped_message(&self, key: TabId, cx: &Cx) -> Option<&HistoryItem> {
        if !self.is_side(key) {
            return self
                .recall_candidate(key, Recall::Stopped, cx)
                .filter(|_| !self.tabs[&key].recalling());
        }
        let tab = self.tabs.get(&key)?;
        let summary = self.summary(key)?;
        if !self.online
            || self.closing()
            || self.composer_read_only(key)
            || summary.side_chat_expires_at_ms.is_some()
            || summary.continuation_unavailable_reason.is_some()
            || tab.pending_branch.is_some()
            || tab.opening.is_some()
            || tab.intake.busy()
            || tab.uncertain
            || tab.sending.is_some()
            || !summary.queue.entries.is_empty()
            || summary.queue.paused
            || summary.latest_turn_status != TurnStatus::Interrupted
            || !tab.input.read(cx).value().is_empty()
            || tab.draft != Draft::default()
        {
            return None;
        }
        let control = &tab.history.as_ref()?.control;
        let turn = control.latest_turn.as_ref()?;
        let message = turn.user_message.as_ref()?;
        (control.session_id == summary.id
            && turn.session_id == summary.id
            && can_restore_side_text(turn, message, self.work_modes(key).as_ref()))
        .then_some(message)
    }

    pub(super) fn edit_stopped(&self, key: TabId, cx: &Cx) -> Option<Stateful<Div>> {
        let item = self.stopped_message(key, cx)?;
        let revision = item.text.text_ref.clone();
        let p = transcript(self.palette);
        Some(
            action(
                format!("edit-stopped-{key}"),
                "Edit stopped message",
                p,
                cx,
                move |this, w, cx| this.begin_edit_stopped(key, &revision, w, cx),
            )
            .self_start()
            .h(px(32.))
            .px(px(12.))
            .gap(px(8.))
            .text_size(px(p.ui_size))
            .child(mark("square-pen", 16., p.foreground))
            .child("Edit stopped message"),
        )
    }

    fn begin_edit_stopped(
        &mut self,
        key: TabId,
        revision: &HistoryTextRef,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if self.pages_covered(window, cx)
            || self.pages.is_expanded()
            || !self.visible_conversation(key)
        {
            return;
        }
        let Some(item) = self
            .stopped_message(key, cx)
            .filter(|m| m.text.text_ref == *revision)
        else {
            return;
        };
        if !self.is_side(key) {
            self.activate(key, window, cx);
            self.focus_conversation(key, window, cx);
            self.recall_from(key, Recall::Stopped, window, cx);
            return;
        }
        let value = item.text.clone();
        if value.complete {
            self.restore_stopped_side_text(key, value, window, cx);
            return;
        }
        let session = item.session_id.clone();
        let epoch = self.model.snapshot.epoch.clone();
        let engine = self.host.workspace.clone();
        let generation = self.tabs[&key].generation;
        let read =
            tokio::task::spawn_blocking(move || History::expand(&engine, &epoch, &session, &value));
        cx.spawn_in(window, async move |this, cx| {
            let result = read.await.map_err(|e| e.to_string()).and_then(|v| v);
            let _ = this.update_in(cx, |this, w, cx| {
                if !this.active_conversation(key)
                    || this.covered()
                    || !this
                        .tabs
                        .get(&key)
                        .is_some_and(|t| t.generation == generation)
                {
                    return;
                }
                match result {
                    Ok(text) => this.restore_stopped_side_text(key, text, w, cx),
                    Err(error) => {
                        this.notice = Some(error);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn restore_stopped_side_text(
        &mut self,
        key: TabId,
        value: HistoryTextValue,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if !self.is_side(key)
            || !self
                .stopped_message(key, cx)
                .is_some_and(|item| item.text.text_ref == value.text_ref)
        {
            return;
        }
        if !value.complete
            || value.preview.len().to_string() != value.byte_length
            || review_comments(&value.preview)
        {
            self.notice = Some("This message cannot be restored as a text-only draft.".into());
            cx.notify();
            return;
        }
        let Some(tab) = self.tabs.get_mut(&key) else {
            return;
        };
        tab.draft.text = value.preview;
        tab.input.update(cx, |editor, cx| {
            editor.set_value(navigation::editor_text(&tab.draft.text), window, cx)
        });
        self.focus_conversation(key, window, cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::review_comments;
    #[test]
    fn avoids_flattening_sent_review_comments() {
        assert!(review_comments(
            "Please fix this.\n\nReview comments\n\n````\nfile"
        ));
        assert!(review_comments("Review comments\n\n```\nfile"));
        assert!(!review_comments("Review comments in the document"));
    }
}
