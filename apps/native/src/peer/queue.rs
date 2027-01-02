//! Only addresses queue entries the host says are complete, plain and
//! editable. A projected preview is never enough authority to replace text.
use super::*;
use bytebite_code_contracts::RemoteQueueAction as Change;

pub(super) struct Edit {
    id: String,
    original: String,
    input: Entity<TextareaState>,
}

pub(super) struct SavedEdit {
    id: String,
    original: String,
    pub(super) text: SharedString,
    pub(super) parked: Uuid,
}

impl Edit {
    pub(super) fn save(self, cx: &App) -> SavedEdit {
        SavedEdit::new(
            self.id,
            self.original,
            self.input.read(cx).value().to_string(),
        )
    }
}

impl SavedEdit {
    pub(super) fn new(id: String, original: String, text: String) -> Self {
        Self {
            id,
            original,
            text: text.into(),
            parked: Uuid::new_v4(),
        }
    }

    pub(super) fn mount(self, window: &mut Window, cx: &mut Context<PeerView>) -> Edit {
        Edit {
            id: self.id,
            original: self.original,
            input: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(1, 6)
                    .default_value(self.text.to_string())
            }),
        }
    }
}

use crate::remote::queue::{allowed, complete};

impl PeerView {
    fn queue_button(
        &self,
        id: String,
        label: &'static str,
        view: &SessionView,
        action: Change,
        cx: &Context<Self>,
    ) -> Button {
        let revision = view.revision.clone();
        let session_id = view.control.session_id.clone();
        Button::new(id)
            .small()
            .ghost()
            .label(label)
            .disabled(!self.can_submit())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.submit(
                    Call::QueueAction {
                        session_id: session_id.clone(),
                        revision: revision.clone(),
                        intent_id: String::new(),
                        action: action.clone(),
                    },
                    None,
                    &revision,
                    cx,
                );
            }))
    }

    pub(super) fn queue(&self, cx: &Context<Self>) -> Option<Div> {
        let view = self.session.as_ref()?;
        let queue = &view.control.summary.queue;
        let mut visible = bytebite_code_native_client::delivery::tray_messages(
            &view.control.summary,
            self.snapshot.as_ref(),
        )
        .peekable();
        if visible.peek().is_none() && self.edit.is_none() && !(queue.paused && self.peer.manage())
        {
            return None;
        }
        let mut list = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .border_t_1()
            .border_color(self.palette.border)
            .child(self.note(if queue.paused {
                "Queue paused"
            } else {
                "Queued messages"
            }));
        if let Some(edit) = &self.edit {
            let id = edit.id.clone();
            let original = edit.original.clone();
            let revision = view.revision.clone();
            let session = view.control.session_id.clone();
            let current = allowed(
                view,
                &Change::Remove {
                    entry_id: id.clone(),
                    expected_text: original.clone(),
                },
            );
            let mut buttons = div().flex().items_center().gap_1().child(
                Button::new("cancel-queue-edit")
                    .small()
                    .ghost()
                    .label("Cancel")
                    .disabled(self.sending)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.edit = None;
                        cx.notify();
                    })),
            );
            list = list.child(Textarea::new(&edit.input).disabled(self.sending));
            if current {
                buttons = buttons.child(
                    Button::new("save-queue-edit")
                        .small()
                        .primary()
                        .label("Save changes")
                        .disabled(!self.can_submit())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let Some(edit) = this
                                .edit
                                .as_ref()
                                .filter(|edit| edit.id == id && edit.original == original)
                            else {
                                return;
                            };
                            let text = edit.input.read(cx).value().to_string();
                            if text.trim().is_empty() || text.len() > 65536 || text == original {
                                this.notice =
                                    Some("Enter a different message of up to 64 KiB.".into());
                                cx.notify();
                                return;
                            }
                            this.submit(
                                Call::QueueAction {
                                    session_id: session.clone(),
                                    revision: revision.clone(),
                                    intent_id: String::new(),
                                    action: Change::Edit {
                                        entry_id: id.clone(),
                                        expected_text: original.clone(),
                                        text,
                                    },
                                },
                                None,
                                &revision,
                                cx,
                            );
                        })),
                );
            } else {
                list = list.child(
                    self.note("This queued message changed. Copy your edits before cancelling."),
                );
            }
            return Some(list.child(buttons));
        }
        if self.peer.manage() && allowed(view, &Change::Resume) {
            list = list.child(self.queue_button(
                "resume-queue".into(),
                "Resume queue",
                view,
                Change::Resume,
                cx,
            ));
        }
        if self.peer.manage()
            && queue.paused
            && !complete(
                queue.entries.iter().map(|e| e.id.as_str()),
                view.editable.as_deref(),
            )
        {
            list=list.child(self.note("This queue includes incomplete or protected messages. Review and resume it on the host."));
        }
        for (index, entry) in visible.enumerate() {
            list = list.child(entry.text.clone());
            let id = entry.id.clone();
            let original = entry.text.clone();
            let remove = Change::Remove {
                entry_id: id.clone(),
                expected_text: original.clone(),
            };
            if !self.peer.manage() || !allowed(view, &remove) {
                continue;
            }
            let steer = Change::Steer {
                entry_id: id.clone(),
                expected_text: original.clone(),
            };
            let mut buttons = div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    Button::new(format!("edit-{index}"))
                        .small()
                        .ghost()
                        .label("Edit")
                        .disabled(!self.can_submit())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if !this.can_submit() {
                                return;
                            }
                            this.edit = Some(
                                SavedEdit::new(id.clone(), original.clone(), original.clone())
                                    .mount(window, cx),
                            );
                            cx.notify();
                        })),
                )
                .child(self.queue_button(format!("remove-{index}"), "Remove", view, remove, cx));
            if allowed(view, &steer) {
                buttons = buttons.child(self.queue_button(
                    format!("steer-{index}"),
                    "Steer",
                    view,
                    steer,
                    cx,
                ));
            }
            list = list.child(buttons);
        }
        Some(list)
    }
}
