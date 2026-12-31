use super::*;

impl Desktop {
    /// Only a pending request follows the end of a partial timeline. Its
    /// outcome belongs to the original Turn, even after newer work starts.
    pub(in crate::desktop) fn archive_wait_line(
        &self,
        key: TabId,
        index: Option<usize>,
        cx: &Cx,
    ) -> Option<Div> {
        let tab = self.tabs.get(&key)?;
        let history = tab.history.as_ref()?;
        let session = self.summary(key, cx)?;
        let wait = session.archive_wait.as_deref()?;
        if tab.archive.is_some()
            || session.archive.is_some()
            || history.control.epoch != self.model.read(cx).snapshot.epoch
            || history.control.session_id != session.id
        {
            return None;
        }
        let turns = &history.turns;
        let anchor = wait.turn_id.as_deref();
        match index {
            Some(i) if Some(turns.get(i)?.id.as_str()) == anchor => {}
            Some(i) if i + 1 == turns.len() && waiting(session) => {
                if anchor.is_some_and(|id| turns.iter().any(|turn| turn.id == id)) {
                    return None;
                }
            }
            None if turns.is_empty() && waiting(session) => {}
            _ => return None,
        }

        let p = Palette::current(cx);
        let (icon, text) = match &wait.state {
            ArchiveWaitState::Waiting => {
                let message = if session.running_delegated_tasks == Some(1) {
                    "Archives when its delegated task ends. New work here cancels it."
                } else {
                    "Archives when its delegated tasks end. New work here cancels it."
                };
                (mark("archive", 14., p.muted), message.to_owned())
            }
            ArchiveWaitState::NewWork => (
                mark("warning", 14., p.warning),
                "Not archived. New work started in this session.".to_owned(),
            ),
            ArchiveWaitState::Blocked { reason } => (
                mark("warning", 14., p.warning),
                format!("Not archived. {reason}"),
            ),
        };
        let mut line = row().w_full().gap_1().child(icon).child(
            caption(text, p)
                .min_w_0()
                .flex_shrink(1.)
                .text_size(px((p.chat_size - 2.).max(10.))),
        );
        if waiting(session) {
            let sequence = self.model.read(cx).archive_wait_observed(&session.id)?;
            line = line.child(
                action(
                    format!(
                        "cancel-archive-{key}-{}-{}-{sequence}",
                        self.model.read(cx).snapshot.epoch,
                        session.id
                    ),
                    "Cancel archive",
                    p,
                    cx,
                    self.cancel_wait(session, sequence, Some((key, tab.generation)), cx),
                )
                .h(px(24.))
                .px_1()
                .text_size(px((p.ui_size - 2.).max(10.)))
                .child("Cancel"),
            );
        }
        Some(line)
    }

    pub(super) fn cancel_wait(
        &self,
        session: &SessionSummary,
        sequence: u32,
        pane: Option<(TabId, u64)>,
        cx: &App,
    ) -> impl Fn(&mut Desktop, &mut Window, &mut Cx) + use<> {
        let session_id = session.id.clone();
        let epoch = self.model.read(cx).snapshot.epoch.clone();
        let turn = session
            .archive_wait
            .as_ref()
            .and_then(|wait| wait.turn_id.clone());
        move |this, window, cx| {
            // The engine compares the wait observed here with the one it
            // still owns at admission, even across a same-Turn rearm.
            if this.modal_blocks_input(window, cx)
                || this.model.read(cx).snapshot.epoch != epoch
                || this.model.read(cx).archive_wait_observed(&session_id) != Some(sequence)
                || !this.model.read(cx).session(&session_id).is_some_and(|s| {
                    s.archive.is_none()
                        && s.archive_wait.as_ref().is_some_and(|wait| {
                            wait.state == ArchiveWaitState::Waiting && wait.turn_id == turn
                        })
                })
                || pane.is_some_and(|(key, generation)| {
                    !this.visible_conversation(key, cx)
                        || (this.state(cx).covered() && !this.visible_find(cx))
                        || this.tabs.get(&key).is_none_or(|tab| {
                            tab.generation != generation
                                || tab.opening.is_some()
                                || tab.archive.is_some()
                                || tab.session.as_ref() != Some(&session_id)
                        })
                })
            {
                return;
            }
            this.submissions.send_observed(
                Purpose::Other,
                Command::CancelArchiveWait {
                    command_id: id(),
                    session_id: session_id.clone(),
                },
                Some(
                    bytebite_code_native_client::workspace_access::LocalTarget::cancel_archive_wait(
                        &epoch,
                        &session_id,
                        sequence,
                    ),
                ),
                cx,
            );
        }
    }
}
