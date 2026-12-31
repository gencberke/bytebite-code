//! The engine owns the queue. The tray holds only unsaved changes and a
//! command awaiting its own receipt, separate from the ordinary composer.
use super::*;
use bytebite_code_contracts::{ChildRequestKind, QueuedMessage, SkillSelection, SteerStatus};
use bytebite_code_native_client::workspace_access::LocalTarget;

#[derive(Default)]
pub(super) struct Tray {
    collapsed: bool,
    edit: Option<Edit>,
    pending: Option<Command>,
}

impl Tray {
    pub(super) fn busy(&self) -> bool {
        self.pending.is_some() || self.edit.is_some()
    }
}

impl Conversation {
    pub(in crate::desktop) fn editing_queue(&self) -> bool {
        self.conversation.queue.edit.is_some()
    }
}

#[derive(PartialEq, Eq)]
enum EditSave {
    Editing,
    Accepted,
    Unconfirmed,
}

struct Edit {
    session: String,
    original: QueuedMessage,
    input: Entity<TextareaState>,
    attachments: Vec<String>,
    skills: Vec<SkillSelection>,
    save: EditSave,
}

impl Edit {
    fn changed(&self, cx: &App) -> bool {
        self.input.read(cx).value().as_ref() != self.original.text.as_str()
            || self.attachments.len() != self.original.attachments.as_ref().map_or(0, Vec::len)
            || self.skills.len() != self.original.skills.as_ref().map_or(0, Vec::len)
    }
}

fn waiting(message: &QueuedMessage) -> bool {
    message.delivery_turn_id.is_none()
        && message.background_task_id.is_none()
        && message.delegated_task_ids.is_none()
        && message.child_request_id.is_none()
}

// Native subscriptions carry the complete queue in each SessionSummary.
// A missing summary is unknown. An empty queue has no LocalTarget and is
// still sufficient evidence that the last message left.
fn left_queue(summary: Option<&SessionSummary>, session: &str, message: &str) -> bool {
    summary.is_some_and(|row| {
        row.id == session
            && row.archive.is_none()
            && !row
                .queue
                .entries
                .iter()
                .any(|entry| entry.id == message && entry.delivery_turn_id.is_none())
    })
}

fn merge_edit(draft: &mut Draft, visible: String, text: &str, skills: Vec<SkillSelection>) {
    draft.text = navigation::edited_text(&draft.text, visible);
    draft.append_text(text);
    for skill in skills {
        if !draft.skills.contains(&skill) {
            draft.skills.push(skill);
        }
    }
}

fn steering(session: &SessionSummary, message: &QueuedMessage) -> bool {
    session.latest_steer.as_deref().is_some_and(|s| {
        s.status == SteerStatus::Submitting
            && s.queue_message_id.as_deref() == Some(message.id.as_str())
    })
}

fn held(tab: &Conversation, session: &SessionSummary) -> bool {
    !session.queue.paused
        && !session.queue.entries.is_empty()
        && tab.history.as_ref().is_some_and(|history| {
            history.control.session_id == session.id
                && history.control.waiting_for_background_tasks == Some(true)
        })
}

fn queued_label(message: &QueuedMessage) -> String {
    if let Some(notice) = &message.child_request {
        return match notice.kind {
            ChildRequestKind::Approval => format!("{} needs approval", notice.task_title),
            ChildRequestKind::Question => format!("{} has a question", notice.task_title),
        };
    }
    let (text, refs) = crate::commands::split_session_references(&message.text);
    if !text.is_empty() {
        return text.chars().take(512).collect();
    }
    if !refs.is_empty() {
        return "Session reference".into();
    }
    if let Some(skills) = message.skills.as_ref().filter(|s| !s.is_empty()) {
        return skills
            .iter()
            .map(|s| format!("/{}", s.name))
            .collect::<Vec<_>>()
            .join(" ");
    }
    "Attachments".into()
}

impl Desktop {
    // The complete queue arrives with a Session event or a subscription.
    // Settlement can write a draft. It must never depend on painting a tab.
    pub(in crate::desktop) fn reconcile_queue_edits(&self, window: &mut Window, cx: &mut Cx) {
        for view in self.tabs.values() {
            view.update(cx, |tab, cx| tab.reconcile_queue(window, cx));
        }
    }
}

impl Conversation {
    /// Closing loses neither an unsaved comment nor a queued edit.
    pub(in crate::desktop) fn can_leave_edits(&self, cx: &mut ViewCx) -> bool {
        if !self.can_leave_selection(cx) {
            return false;
        }
        let tray = &self.conversation.queue;
        let Some(edit) = tray.edit.as_ref() else {
            return true;
        };
        if tray.pending.is_none() && !edit.input.read(cx).is_composing() && !edit.changed(cx) {
            return true;
        }
        let title = self
            .summary(cx)
            .map_or("this session", |s| s.title.as_str());
        self.services.notices.show(format!(
            "Finish the queued edit in {title} before closing. Save, keep it in the draft or cancel."
        ), cx);
        self.changed(cx);
        false
    }

    fn queue_command(&mut self, command: Command, observed: &LocalTarget, cx: &mut ViewCx) {
        let Some(session) = self.summary(cx) else {
            return;
        };
        if self.conversation.queue.pending.is_some()
            || session.archive.is_some()
            || self.opening.is_some()
            || self.history.is_none()
        {
            return;
        }
        if self.conversation.queue.edit.is_some()
            && !matches!(&command, Command::EditQueuedMessage { .. })
        {
            return;
        }
        let current = match &command {
            Command::StopAllBackgroundTasks { session_id, .. } => {
                session_id == &session.id && held(self, session)
            }
            Command::ResumeQueue { session_id, .. } => {
                session_id == &session.id
                    && session.queue.paused
                    && !session.latest_turn_status.is_active()
                    && self.active_turn().is_none()
            }
            Command::PauseQueue { session_id, .. } => {
                session_id == &session.id && !session.queue.paused
            }
            Command::EditQueuedMessage {
                session_id,
                message_id,
                ..
            } => {
                session_id == &session.id
                    && self.conversation.queue.edit.as_ref().is_some_and(|edit| {
                        edit.save == EditSave::Editing
                            && edit.original.id == *message_id
                            && session.queue.entries.contains(&edit.original)
                            && !steering(session, &edit.original)
                    })
            }
            Command::RemoveQueuedMessage {
                session_id,
                message_id,
                ..
            } => {
                session_id == &session.id
                    && session.queue.entries.iter().any(|m| {
                        m.id == *message_id && m.delivery_turn_id.is_none() && !steering(session, m)
                    })
            }
            Command::SteerQueuedMessage {
                session_id,
                message_id,
                expected_provider_instance,
                expected_turn_id,
                ..
            } => {
                session_id == &session.id
                    && expected_provider_instance == &session.provider_instance
                    && session.queue.entries.iter().any(|m| {
                        m.id == *message_id
                            && self.queue_steer_target(session, m, cx)
                                == Some(expected_turn_id.as_str())
                    })
            }
            _ => false,
        };
        if !current || self.services.model.read(cx).queue_target(&session.id) != Some(observed) {
            self.services.notices.show(
                "The queue changed. Review the current message before trying again.".into(),
                cx,
            );
            self.changed(cx);
            return;
        }
        if self.services.submissions.send_observed(
            Purpose::Queue,
            command.clone(),
            Some(observed.clone()),
            cx,
        ) {
            self.conversation.queue.pending = Some(command);
            self.changed(cx);
        }
    }

    pub(in crate::desktop) fn awaits_queue(&self, token: &str) -> bool {
        let pending = self.conversation.queue.pending.as_ref();
        pending.is_some_and(|command| command.id() == token)
    }

    pub(in crate::desktop) fn queue_receipt(
        &mut self,
        token: &str,
        result: &Result<CommandReceipt, String>,
        window: &mut Window,
        cx: &mut ViewCx,
    ) {
        let command = self.conversation.queue.pending.take();
        let editing = matches!(&command, Some(Command::EditQueuedMessage { .. }));
        match result {
            Ok(receipt)
                if receipt.command_id == token
                    && receipt
                        .session_id
                        .as_ref()
                        .is_none_or(|id| self.session.as_ref() == Some(id)) =>
            {
                if receipt.accepted {
                    if let Some(Command::EditQueuedMessage {
                        session_id,
                        message_id,
                        text,
                        ..
                    }) = &command
                    {
                        // An accepted edit can already be running by the time
                        // the receipt arrives. Keep the user's work once, just
                        // as when the queue changes before they press Save.
                        if left_queue(
                            self.services.model.read(cx).session(session_id),
                            session_id,
                            message_id,
                        ) {
                            // Keep the acknowledgement with the edit if marked input delays the merge.
                            if let Some(edit) = &mut self.conversation.queue.edit {
                                edit.save = EditSave::Accepted;
                            }
                            self.keep_queue_edit(true, window, cx);
                        } else if self.conversation.queue.edit.as_ref().is_some_and(|edit| {
                            // A final input event may have arrived before the
                            // editor became read-only.
                            edit.input.read(cx).value().as_ref() != text.as_str()
                        }) {
                            self.keep_queue_edit(false, window, cx);
                        } else if let Some(edit) = self.conversation.queue.edit.take()
                            && edit.input.focus_handle(cx).is_focused(window)
                        {
                            cx.emit(Event::FocusInput);
                        }
                    }
                } else if editing
                    && receipt.error.as_deref() == Some("Queued message is no longer queued")
                {
                    self.keep_queue_edit(true, window, cx);
                } else {
                    self.services.notices.show(
                        receipt
                            .error
                            .clone()
                            .unwrap_or_else(|| "The queue action was declined.".into()),
                        cx,
                    );
                }
            }
            _ => {
                if editing && let Some(edit) = self.conversation.queue.edit.as_mut() {
                    edit.save = EditSave::Unconfirmed;
                }
                self.services.notices.show(
                    "Queue change unconfirmed. Check the current queue before trying again.".into(),
                    cx,
                );
            }
        }
        // A queue update may have arrived while reconciliation was waiting
        // for this receipt, including when the editing tab is now hidden.
        if editing {
            self.reconcile_queue(window, cx);
        }
        self.changed(cx);
    }

    fn start_queue_edit(&mut self, message: &str, window: &mut Window, cx: &mut ViewCx) {
        // A controls-only tab cannot preserve an edit when the message leaves.
        if !self.editor.loaded() {
            return;
        }
        // A lost send receipt pins the command to the existing draft prefix.
        // Merging a queue edit now would make Send replay only that prefix.
        if self.uncertain {
            self.services.notices.show(
                "Resolve the unconfirmed send before editing the queue.".into(),
                cx,
            );
            self.changed(cx);
            return;
        }
        if self.intake.busy()
            || self.sending.is_some()
            || self.recalling()
            || self.retry_preparing()
            || self.input.read(cx).is_composing()
            || self.editing_passage()
        {
            self.services.notices.show(
                "Finish the current draft action before editing the queue.".into(),
                cx,
            );
            self.changed(cx);
            return;
        }
        let Some(session) = self.summary(cx).filter(|s| s.archive.is_none()) else {
            return;
        };
        let Some(entry) = session
            .queue
            .entries
            .iter()
            .find(|m| m.id == message && waiting(m) && !steering(session, m))
        else {
            return;
        };
        let original = entry.clone();
        let session = session.id.clone();
        let tray = &self.conversation.queue;
        if tray.pending.is_some() || tray.edit.is_some() {
            return;
        }
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 5)
                .submit_on_enter(true)
                .default_value(original.text.clone())
        });
        self.conversation.queue.edit = Some(Edit {
            session,
            attachments: original
                .attachments
                .iter()
                .flatten()
                .map(|f| f.id.clone())
                .collect(),
            skills: original.skills.clone().unwrap_or_default(),
            original,
            input: input.clone(),
            save: EditSave::Editing,
        });
        cx.subscribe_in(
            &input,
            window,
            move |this, input, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Blur | InputEvent::Change)
                    && this.state(cx).covered()
                {
                    cx.defer_in(window, move |this, w, cx| this.reconcile_queue(w, cx));
                }
                if matches!(event, InputEvent::PressEnter { shift: false, .. })
                    && !this.state(cx).covered()
                    && this.state(cx).popover.is_none()
                    && !this.pages.read(cx).is_expanded()
                    && !this.modal_blocks_input(window, cx)
                    && this.active_conversation(cx)
                    && this
                        .conversation
                        .queue
                        .edit
                        .as_ref()
                        .is_some_and(|edit| &edit.input == input && edit.save == EditSave::Editing)
                    && input.focus_handle(cx).is_focused(window)
                    && !input.read(cx).is_composing()
                {
                    this.save_queue_edit(cx);
                } else if matches!(event, InputEvent::Focus) {
                    cx.emit(Event::QueueFocused);
                }
            },
        )
        .detach();
        // A cancelled preedit can end without a Change event. Reconcile
        // only after the field has committed its text, even if now covered.
        let mut composing = false;
        cx.observe_in(&input, window, move |_, input, window, cx| {
            let marked = input.read(cx).is_composing();
            if std::mem::replace(&mut composing, marked) && !marked {
                cx.defer_in(window, move |this, window, cx| {
                    this.reconcile_queue(window, cx);
                });
            }
        })
        .detach();
        input.update(cx, |editor, cx| editor.focus(window, cx));
        self.changed(cx);
    }

    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn queue_edit_focused(&self, window: &Window, cx: &App) -> bool {
        self.conversation
            .queue
            .edit
            .as_ref()
            .is_some_and(|edit| edit.input.focus_handle(cx).is_focused(window))
    }

    pub(in crate::desktop) fn escape_queue_edit(
        &mut self,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> bool {
        let Some(edit) = self
            .conversation
            .queue
            .edit
            .as_ref()
            .filter(|edit| edit.input.focus_handle(cx).is_focused(window))
        else {
            return false;
        };
        if edit.input.read(cx).is_composing() {
            return true;
        }
        let editing = edit.save == EditSave::Editing;
        cx.stop_propagation();
        // A failed acknowledgement leaves this as the only visible copy.
        // Require an explicit choice between Keep in draft and Cancel.
        if editing {
            self.cancel_queue_edit(cx);
        }
        true
    }

    fn cancel_queue_edit(&mut self, cx: &mut ViewCx) {
        let tray = &mut self.conversation.queue;
        if tray.pending.is_none() && tray.edit.take().is_some() {
            cx.emit(Event::FocusInput);
            self.changed(cx);
        }
    }

    fn save_queue_edit(&mut self, cx: &mut ViewCx) {
        let Some(edit) = &self.conversation.queue.edit else {
            return;
        };
        if edit.input.read(cx).is_composing() {
            return;
        }
        let text = edit.input.read(cx).value().to_string();
        if text.trim().is_empty() && edit.attachments.is_empty() && edit.skills.is_empty() {
            self.services.notices.show(
                "Keep some text, a Skill or an attachment in the queued message.".into(),
                cx,
            );
            self.changed(cx);
            return;
        }
        let Some(observed) = self
            .services
            .model
            .read(cx)
            .queue_target(&edit.session)
            .cloned()
        else {
            self.services.notices.show(
                "The queue changed. Check the current message before trying again.".into(),
                cx,
            );
            self.changed(cx);
            return;
        };
        let changed = edit.original.skills.as_deref().unwrap_or_default() != edit.skills.as_slice();
        self.queue_command(
            Command::EditQueuedMessage {
                command_id: id(),
                session_id: edit.session.clone(),
                message_id: edit.original.id.clone(),
                text,
                attachment_ids: edit.attachments.clone(),
                skills: changed.then(|| edit.skills.clone()),
            },
            &observed,
            cx,
        );
    }

    fn reconcile_queue(&mut self, window: &mut Window, cx: &mut ViewCx) {
        let tray = &self.conversation.queue;
        if let Some(edit) = &tray.edit
            && tray.pending.is_none()
            && self.services.submissions.read(cx).online
            && !self.services.model.read(cx).storage_unavailable()
            && self
                .services
                .model
                .read(cx)
                .snapshot
                .runtime_recovery_error
                .is_none()
            && !edit.input.read(cx).is_composing()
            && left_queue(self.summary(cx), &edit.session, &edit.original.id)
        {
            self.keep_queue_edit(true, window, cx);
        }
    }

    // Never transfer an attachment handle from a sent message to a new draft.
    // A failed disk write leaves the merged text visible and blocks normal close.
    fn keep_queue_edit(&mut self, automatic: bool, window: &mut Window, cx: &mut ViewCx) {
        let tray = &self.conversation.queue;
        if self.archive.is_some()
            || self.sending.is_some()
            || self.uncertain
            || self.input.read(cx).is_composing()
            || tray.pending.is_some()
            || tray.edit.as_ref().is_none_or(|edit| {
                self.session.as_deref() != Some(edit.session.as_str())
                    || edit.input.read(cx).is_composing()
            })
        {
            return;
        }
        let Some(edit) = self.conversation.queue.edit.take() else {
            return;
        };
        if automatic && !edit.changed(cx) {
            self.changed(cx);
            return;
        }
        let text = edit.input.read(cx).value().to_string();
        if text.trim().is_empty() && edit.skills.is_empty() {
            self.services
                .notices
                .show("The queued edit had no text or Skills to keep.".into(), cx);
            self.changed(cx);
            return;
        }
        let visible = self.input.read(cx).value().to_string();
        merge_edit(&mut self.draft, visible, &text, edit.skills);
        self.input.update(cx, |input, cx| {
            input.set_value(navigation::editor_text(&self.draft.text), window, cx)
        });
        if self.persist(cx) {
            self.services.notices.show(if edit.save == EditSave::Unconfirmed {
                    "Save unconfirmed. Your edit is in the draft. Check whether it already ran before sending."
                } else if edit.save == EditSave::Accepted {
                    "Edit saved. The message left the queue. Check history before resending."
                } else if automatic {
                    "The message left the queue. Your edit is in the draft."
                } else {
                    "Kept the text and Skills in the draft. Attachments stay with the queued message."
                }
                .into(), cx);
        }
        self.changed(cx);
    }

    fn queue_steer_target<'a>(
        &self,
        session: &'a SessionSummary,
        message: &QueuedMessage,
        cx: &App,
    ) -> Option<&'a str> {
        let turn = self.active_turn()?;
        if !waiting(message) || steering(session, message) {
            return None;
        }
        self.services.model.read(cx).queued_steer_target(
            session,
            turn,
            self.services
                .submissions
                .read(cx)
                .stops
                .stopping_turn_id(&session.id, turn)
                .is_some(),
            message,
        )
    }

    pub(in crate::desktop) fn queue_view(&self, cx: &ViewCx) -> Option<AnyElement> {
        let key = self.key;
        let tray = &self.conversation.queue;
        let p = Palette::current(cx);
        let frame = column()
            .id(format!("queue-{key}"))
            .w_full()
            .max_h(px(218.))
            .overflow_y_scroll()
            .bg(p.code)
            .rounded(px(11.))
            .px(px(8.))
            .py(px(4.))
            .gap(px(3.));
        if let Some(edit) = &tray.edit {
            return Some(frame.child(self.queue_editor(edit, cx)).into_any_element());
        }
        let session = self.summary(cx)?;
        let paused = session.queue.paused;
        let entries: Vec<_> = session
            .queue
            .entries
            .iter()
            .filter(|m| paused || m.background_task_id.is_none())
            .collect();
        if entries.is_empty() && !paused {
            return None;
        }
        let busy = tray.pending.is_some();
        let managed = self
            .services
            .model
            .read(cx)
            .queue_target(&session.id)
            .filter(|_| {
                !busy
                    && session.archive.is_none()
                    && self.opening.is_none()
                    && self.history.is_some()
                    && self.services.submissions.read(cx).online
            });
        let mut header = row()
            .gap(px(4.))
            .child(icon(
                format!("fold-queue-{key}"),
                if tray.collapsed {
                    "Show queued messages"
                } else {
                    "Hide queued messages"
                },
                if tray.collapsed {
                    "chevron-right"
                } else {
                    "chevron-down"
                },
                p,
                cx,
                move |this, _, cx| {
                    let tray = &mut this.conversation.queue;
                    tray.collapsed = !tray.collapsed;
                    this.changed(cx);
                },
            ))
            .child(caption(format!("{} queued", entries.len()), p));
        let summary = if tray.collapsed
            && let Some(next) = entries.first()
        {
            format!("Next: {}", queued_label(next))
        } else {
            String::new()
        };
        header = header.child(caption(summary, p).flex_1().min_w_0().truncate());
        let resume_blocked =
            paused && (session.latest_turn_status.is_active() || self.active_turn().is_some());
        if busy {
            header = header.child(caption("Updating…", p));
        } else if let Some(observed) = managed.filter(|_| !resume_blocked).cloned() {
            let session_id = session.id.clone();
            header = header.child(button(
                format!("pause-{key}"),
                if paused { "Resume" } else { "Pause" },
                p,
                cx,
                move |this, _, cx| {
                    let session_id = session_id.clone();
                    this.queue_command(
                        if paused {
                            Command::ResumeQueue {
                                command_id: id(),
                                session_id,
                            }
                        } else {
                            Command::PauseQueue {
                                command_id: id(),
                                session_id,
                            }
                        },
                        &observed,
                        cx,
                    );
                },
            ));
        }
        let mut frame = frame.child(header);
        if paused {
            let reason = if resume_blocked {
                "Resume after current work ends."
            } else {
                session
                    .queue
                    .pause_reason
                    .as_deref()
                    .unwrap_or("Resume when ready.")
            };
            frame =
                frame.child(caption(format!("Queue paused · {reason}"), p).text_color(p.warning));
        } else if held(self, session) {
            let mut line = row().child(
                caption("Waiting for background tasks", p)
                    .flex_1()
                    .truncate(),
            );
            if let Some(observed) = managed.cloned() {
                let command = Command::StopAllBackgroundTasks {
                    command_id: id(),
                    session_id: session.id.clone(),
                };
                line = line.child(button(
                    format!("stop-held-{key}"),
                    "Stop tasks and send",
                    p,
                    cx,
                    move |this, _, cx| this.queue_command(command.clone(), &observed, cx),
                ));
            }
            frame = frame.child(line);
        }
        if !tray.collapsed {
            for entry in entries {
                let uid = format!("{key}-{}", entry.id);
                let mut line = row().gap(px(4.)).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(queued_label(entry)),
                );
                if steering(session, entry) {
                    line = line.child(caption("Steering…", p));
                } else if entry.delivery_turn_id.is_some() {
                    line = line.child(caption("Sending…", p));
                } else if let Some(observed) = managed {
                    if let Some(target) = self.queue_steer_target(session, entry, cx) {
                        let observed = observed.clone();
                        let cmd = Command::SteerQueuedMessage {
                            command_id: id(),
                            session_id: session.id.clone(),
                            message_id: entry.id.clone(),
                            expected_turn_id: target.into(),
                            expected_provider_instance: session.provider_instance.clone(),
                        };
                        line = line.child(button(
                            format!("steer-{uid}"),
                            "Steer",
                            p,
                            cx,
                            move |this, _, cx| this.queue_command(cmd.clone(), &observed, cx),
                        ));
                    }
                    if waiting(entry) && self.editor.loaded() {
                        let message = entry.id.clone();
                        let edit = icon(
                            format!("edit-queue-{uid}"),
                            "Edit queued message",
                            "file-pen",
                            p,
                            cx,
                            move |this, w, cx| this.start_queue_edit(&message, w, cx),
                        );
                        #[cfg(feature = "driver")]
                        let edit = edit.relative().child(acceptance::control_target(
                            key,
                            acceptance::Control::EditQueued,
                        ));
                        line = line.child(edit);
                    }
                    let observed = observed.clone();
                    let command = Command::RemoveQueuedMessage {
                        command_id: id(),
                        session_id: session.id.clone(),
                        message_id: entry.id.clone(),
                    };
                    let remove = icon(
                        format!("remove-{uid}"),
                        "Delete queued message",
                        "x",
                        p,
                        cx,
                        move |this, _, cx| this.queue_command(command.clone(), &observed, cx),
                    );
                    #[cfg(feature = "driver")]
                    let remove = remove.relative().child(acceptance::control_target(
                        key,
                        acceptance::Control::RemoveQueued,
                    ));
                    line = line.child(remove);
                }
                let mut details = Vec::new();
                if let Some(sender) = entry
                    .sender_session_id
                    .as_deref()
                    .and_then(|id| self.services.model.read(cx).session(id))
                {
                    details.push(format!("From {}", sender.title));
                }
                let (_, refs) = crate::commands::split_session_references(&entry.text);
                details.extend(
                    refs.into_iter()
                        .filter_map(|id| self.services.model.read(cx).session(id))
                        .map(|s| format!("@{}", s.title)),
                );
                details.extend(entry.attachments.iter().flatten().map(|f| f.name.clone()));
                if !entry.text.is_empty() {
                    details.extend(
                        entry
                            .skills
                            .iter()
                            .flatten()
                            .map(|s| format!("/{}", s.name)),
                    );
                }
                details.push(entry.model_selection.model.clone());
                details.extend(entry.model_selection.effort.clone());
                details.push(entry.runtime_mode.clone());
                frame = frame.child(
                    column()
                        .w_full()
                        .flex_shrink_0()
                        .bg(p.panel)
                        .rounded(px(8.))
                        .px(px(7.))
                        .py(px(3.))
                        .child(line)
                        .child(caption(details.join(" · "), p).truncate()),
                );
            }
        }
        Some(frame.into_any_element())
    }

    fn queue_editor(&self, edit: &Edit, cx: &ViewCx) -> Div {
        let key = self.key;
        let p = Palette::current(cx);
        let busy = self.conversation.queue.pending.is_some();
        let current = self.summary(cx).is_some_and(|s| {
            s.id == edit.session
                && s.archive.is_none()
                && s.queue.entries.contains(&edit.original)
                && !steering(s, &edit.original)
        });
        let mut editor = column()
            .gap(px(4.))
            .w_full()
            .child(caption("Editing queued message", p))
            .child(
                div()
                    .on_action(|_: &gpui_component::input::Enter, _, cx| cx.stop_propagation())
                    .map(|field| {
                        #[cfg(feature = "driver")]
                        let field = field.relative().child(acceptance::control_target(
                            key,
                            acceptance::Control::QueueEditor,
                        ));
                        field
                    })
                    .child(
                        Textarea::new(&edit.input)
                            .aria_label("Edit queued message")
                            .disabled(busy),
                    ),
            );
        for f in edit
            .original
            .attachments
            .iter()
            .flatten()
            .filter(|f| edit.attachments.contains(&f.id))
        {
            let mut line = row().child(caption(f.name.clone(), p).flex_1().truncate());
            if !busy {
                let attachment = f.id.clone();
                line = line.child(icon(
                    format!("remove-file-{key}-{attachment}"),
                    "Remove attachment",
                    "x",
                    p,
                    cx,
                    move |this, _, cx| {
                        let tray = &mut this.conversation.queue;
                        if tray.pending.is_none()
                            && let Some(edit) = tray.edit.as_mut()
                        {
                            edit.attachments.retain(|a| a != &attachment);
                            this.changed(cx);
                        }
                    },
                ));
            }
            editor = editor.child(line);
        }
        for (i, skill) in edit.skills.iter().enumerate() {
            let mut line = row().child(caption(format!("/{}", skill.name), p).flex_1().truncate());
            if !busy {
                let skill = skill.clone();
                line = line.child(icon(
                    format!("remove-skill-{key}-{i}"),
                    "Remove Skill",
                    "x",
                    p,
                    cx,
                    move |this, _, cx| {
                        let tray = &mut this.conversation.queue;
                        if tray.pending.is_none()
                            && let Some(edit) = tray.edit.as_mut()
                            && edit.skills.get(i) == Some(&skill)
                        {
                            edit.skills.remove(i);
                            this.changed(cx);
                        }
                    },
                ));
            }
            editor = editor.child(line);
        }
        if busy {
            return editor.child(caption("Saving changes…", p));
        }
        if edit.save == EditSave::Unconfirmed {
            editor = editor.child(
                caption(
                    "Save unconfirmed. Check the queue before using this text again.",
                    p,
                )
                .text_color(p.warning),
            );
        } else if !current {
            editor = editor.child(
                caption(
                    "This queued message changed. Keep the edit in your draft or cancel.",
                    p,
                )
                .text_color(p.warning),
            );
        }
        let mut actions = row()
            .justify_end()
            .flex_wrap()
            .gap(px(4.))
            .child(button(
                format!("cancel-edit-{key}"),
                "Cancel",
                p,
                cx,
                move |this, _, cx| this.cancel_queue_edit(cx),
            ))
            .child(button(
                format!("keep-edit-{key}"),
                "Keep in draft",
                p,
                cx,
                move |this, w, cx| this.keep_queue_edit(false, w, cx),
            ));
        if current && edit.save == EditSave::Editing {
            actions = actions.child(
                button(
                    format!("save-edit-{key}"),
                    "Save",
                    p,
                    cx,
                    move |this, _, cx| this.save_queue_edit(cx),
                )
                .text_color(p.accent),
            );
        }
        editor.child(actions)
    }
}

#[cfg(test)]
mod tests {
    use super::{Draft, SessionSummary, left_queue, merge_edit};
    use serde_json::json;

    #[test]
    fn queue_edit_recovery_requires_the_same_known_queue() {
        let mut row: SessionSummary = serde_json::from_value(json!({
            "id":"s", "title":"Work", "workspace":"/workspace", "provider":"local",
            "providerInstance":"local", "createdAtMs":1, "lastActivityAtMs":10,
            "latestTurnStatus":"working", "pendingRequests":0,
            "latestModelSelection":{"provider":"local","model":"model"},
            "queue":{"paused":false, "entries":[{
                "id":"m", "text":"original", "runtimeMode":"default",
                "modelSelection":{"provider":"local","model":"model"}
            }]}
        }))
        .unwrap();
        assert!(!left_queue(None, "s", "m"));
        assert!(!left_queue(Some(&row), "s", "m"));
        row.queue.entries[0].delivery_turn_id = Some("turn".into());
        assert!(left_queue(Some(&row), "s", "m"));
        row.queue.entries.clear();
        assert!(!left_queue(Some(&row), "other", "m"));
        assert!(left_queue(Some(&row), "s", "m"));
        row.archive = Some(
            serde_json::from_value(json!({
                "archivedAtMs":20, "reason":"manual"
            }))
            .unwrap(),
        );
        assert!(!left_queue(Some(&row), "s", "m"));
    }

    #[test]
    fn queue_edit_recovery_keeps_live_draft_files_and_references() {
        let reference = r#"[[read_session session_id="context"]]"#;
        let mut draft = Draft {
            text: format!("old\n\n{reference}"),
            attachment_ids: vec!["draft-file".into()],
            ..Draft::default()
        };
        merge_edit(
            &mut draft,
            "unsaved".into(),
            &format!("edited\n\n{reference}"),
            vec![],
        );
        assert_eq!(draft.text, format!("unsaved\n\nedited\n\n{reference}"));
        assert_eq!(draft.attachment_ids, ["draft-file"]);
    }
}
