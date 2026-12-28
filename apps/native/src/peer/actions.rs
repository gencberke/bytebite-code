use super::*;
use crate::remote::{Choice, Draft};
use bytebite_code_contracts::ApprovalRequest;

pub(super) struct Composer {
    pub(super) key: DraftKey,
    pub(super) input: Entity<TextareaState>,
    pub(super) attachments: Vec<attachments::Attachment>,
    pub(super) picking: Option<Task<()>>,
    _listener: Subscription,
    pub(super) draft: Draft,
    pub(super) unsaved: Option<&'static str>,
    has_start: bool,
    pub(super) options_open: bool,
    pub(super) model_review: Option<models::Review>,
    pub(super) loading_profiles: Option<Task<()>>,
}

#[derive(PartialEq, Eq)]
pub(super) enum Outcome {
    Accepted(Option<String>),
    Refused,
    NotSent,
    UploadStopped,
    Unknown,
}

pub(super) fn receipt(reply: Reply, expected: &str, session: &str, starting: bool) -> Outcome {
    let Reply::Receipt {
        intent_id,
        status,
        session_id,
        ..
    } = reply
    else {
        return Outcome::Unknown;
    };
    if intent_id != expected || (!starting && session_id.as_deref().is_some_and(|id| id != session))
    {
        return Outcome::Unknown;
    }
    match status {
        RemoteSendStatus::Admitted | RemoteSendStatus::Queued => {
            if starting {
                match session_id {
                    Some(id)
                        if matches!(status, RemoteSendStatus::Admitted)
                            && !id.trim().is_empty()
                            && id != session =>
                    {
                        Outcome::Accepted(Some(id))
                    }
                    _ => Outcome::Unknown,
                }
            } else if session_id.as_deref() == Some(session) {
                Outcome::Accepted(None)
            } else {
                Outcome::Unknown
            }
        }
        RemoteSendStatus::Refused | RemoteSendStatus::ClosedUnseen => Outcome::Refused,
        _ => Outcome::Unknown,
    }
}

fn matches_review(view: &SessionView, call: &Call, reviewed: Option<&ApprovalRequest>) -> bool {
    let control = &view.control;
    if call.session_id() != Some(control.session_id.as_str()) || control.summary.archive.is_some() {
        return false;
    }
    let working = |id: &String| {
        control
            .latest_turn
            .as_ref()
            .is_some_and(|t| &t.id == id && t.status == TurnStatus::Working)
    };
    match call {
        Call::Start { revision, .. } => view.template.is_some() && revision == &view.revision,
        Call::Send { revision, .. } => revision == &view.revision,
        Call::SetModel {
            revision,
            selection,
            ..
        } => revision == &view.revision && selection.provider == control.summary.provider,
        Call::Stop { turn_id, .. } => working(turn_id),
        Call::QueueAction {
            revision, action, ..
        } => revision == &view.revision && queue::allowed(view, action),
        Call::Approve {
            turn_id,
            request_id,
            ..
        }
        | Call::Answer {
            turn_id,
            request_id,
            ..
        } => {
            working(turn_id)
                && reviewed.is_some_and(|r| {
                    &r.turn_id == turn_id
                        && &r.id == request_id
                        && requests::actionable(r)
                        && control.pending_requests.contains(r)
                })
        }
        _ => false,
    }
}

struct Action {
    key: DraftKey,
    revision: String,
    request: Option<ApprovalRequest>,
    call: Call,
    intent: Option<String>,
    upload: Option<(attachments::Upload, Vec<attachments::Attachment>)>,
}

impl Action {
    async fn run(mut self, remote: Remote) -> Outcome {
        let peer = &self.key.peer;
        let checking = matches!(self.call, Call::Receipt { .. });
        let skipped = || {
            if checking {
                Outcome::Unknown
            } else {
                Outcome::NotSent
            }
        };
        if !peer.permits(self.call.scope()) || remote.cursor(peer).await.is_err() {
            return skipped();
        }
        if !checking {
            let Ok(now) = remote
                .control(peer, &self.key.session, &self.key.epoch)
                .await
            else {
                return Outcome::NotSent;
            };
            if now.control.epoch != self.key.epoch
                || self.revision != now.revision
                || !matches_review(&now, &self.call, self.request.as_ref())
                || !remote
                    .confirm_target(peer, &now, &self.call, self.upload.is_some())
                    .await
            {
                return Outcome::NotSent;
            }
        }
        if let Some((upload, files)) = self.upload.take() {
            let Some(intent) = self.intent.as_deref() else {
                return Outcome::NotSent;
            };
            if !peer.manage() || checking {
                return Outcome::NotSent;
            }
            let ready = async {
                let manifest = upload.stage(&remote, &self.key, intent, &files).await?;
                remote.cursor(peer).await.ok()?;
                let current = remote
                    .control(peer, &self.key.session, &self.key.epoch)
                    .await
                    .ok()?;
                if current.revision != self.revision
                    || !matches_review(&current, &self.call, None)
                    || !remote
                        .confirm_target(peer, &current, &self.call, true)
                        .await
                    || !upload.admit()
                {
                    return None;
                }
                Some(manifest)
            }
            .await;
            let Some(manifest) = ready else {
                if remote.cursor(peer).await.is_ok() {
                    let _ = remote
                        .agent(
                            peer,
                            Call::CloseUnseen {
                                intent_id: intent.to_owned(),
                            },
                        )
                        .await;
                }
                return Outcome::UploadStopped;
            };
            match &mut self.call {
                Call::Send { files, .. } | Call::Start { files, .. } => *files = Some(manifest),
                _ => return Outcome::NotSent,
            }
        }
        let Ok(mut reply) = remote.agent(peer, self.call).await else {
            return Outcome::Unknown;
        };
        let Some(intent_id) = self.intent else {
            return if matches!(reply, Reply::Accepted) {
                Outcome::Accepted(None)
            } else {
                Outcome::Unknown
            };
        };
        // An explicit receipt check may seal a never-admitted intent. It
        // cannot send the message or make a second attempt on its behalf.
        if checking
            && matches!(&reply,Reply::Receipt {intent_id:id, status:RemoteSendStatus::Uncertain,..} if *id == intent_id)
        {
            let Ok(closed) = remote
                .agent(
                    peer,
                    Call::CloseUnseen {
                        intent_id: intent_id.clone(),
                    },
                )
                .await
            else {
                return Outcome::Unknown;
            };
            reply = closed;
        }
        receipt(reply, &intent_id, &self.key.session, self.key.starting)
    }
}

pub(super) async fn check_delivery(remote: Remote, key: DraftKey, intent: String) -> Outcome {
    Action {
        key,
        revision: String::new(),
        request: None,
        call: Call::Receipt {
            intent_id: intent.clone(),
        },
        intent: Some(intent),
        upload: None,
    }
    .run(remote)
    .await
}

impl PeerView {
    pub(super) fn draft_key(&self) -> Option<DraftKey> {
        let view = self.session.as_ref()?;
        Some(DraftKey {
            peer: self.peer.clone(),
            epoch: view.control.epoch.clone(),
            session: view.control.session_id.clone(),
            starting: self.starting,
        })
    }

    fn ensure_composer(
        &mut self,
        key: &DraftKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), &'static str> {
        if self.composer.as_ref().is_some_and(|c| c.key == *key) {
            return Ok(());
        }
        self.park_composer();
        let (draft, attachments, unsaved) =
            self.retained.recover(key, self.remote.drafts.load(key))?;
        let has_start = if key.starting {
            false
        } else {
            self.remote
                .drafts
                .load(&DraftKey {
                    starting: true,
                    ..key.clone()
                })
                .is_ok_and(|start| {
                    !start.text.is_empty()
                        || start.pending.is_some()
                        || start.attachment_set.is_some()
                        || Choice::read(start.template_revision.as_deref()).is_some()
                })
                || self.retained.has_start(key)
        };
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 8)
                .placeholder(if key.starting {
                    "Ask anything"
                } else {
                    "Ask a follow-up"
                })
                .default_value(draft.text.clone())
        });
        let key = key.clone();
        let listener = cx.subscribe(&input, |this, field, event: &InputEvent, cx| {
            if !matches!(event, InputEvent::Change) {
                return;
            }
            let Some(composer) = &mut this.composer else {
                return;
            };
            if composer.input != field {
                return;
            }
            let draft = &mut composer.draft;
            if draft.pending.is_some() {
                return;
            }
            // Typing or pasting after acknowledgement keeps this draft in view.
            if let Some(import) = &mut this.import {
                import.interrupt();
            }
            draft.text = field.read(cx).value().to_string();
            draft.sync_revision(
                composer.key.starting,
                this.session.as_ref().map(|s| s.revision.as_str()),
            );
            composer.unsaved = this.remote.drafts.edit(&composer.key, draft).err();
            cx.notify();
        });
        self.composer = Some(Composer {
            key,
            input,
            attachments,
            picking: None,
            _listener: listener,
            draft,
            unsaved,
            has_start,
            options_open: false,
            model_review: None,
            loading_profiles: None,
        });
        self.load_profiles(cx);
        Ok(())
    }

    pub(super) fn submit(
        &mut self,
        call: Call,
        request: Option<ApprovalRequest>,
        revision: &str,
        cx: &mut Context<Self>,
    ) {
        if !self.can_act()
            || request
                .as_ref()
                .is_some_and(|r| self.request_id.as_ref() != Some(&r.id))
            || !self.peer.permits(call.scope())
            || call.requires_session_controls() && !self.peer.manage()
        {
            return;
        }
        let Some(key) = self.draft_key() else {
            return;
        };
        let Some(view) = self.session.as_ref().filter(|s| s.revision == revision) else {
            return;
        };
        let mut upload = None;
        let intent = match &call {
            Call::Start {
                intent_id, text, ..
            }
            | Call::Send {
                intent_id, text, ..
            } => {
                let Some(composer) = self
                    .composer
                    .as_mut()
                    .filter(|c| c.key == key && c.unsaved.is_none())
                else {
                    return;
                };
                let draft = &mut composer.draft;
                if let Call::Start {
                    selection,
                    harness_revision,
                    ..
                } = &call
                {
                    let review = draft.template_revision.as_deref();
                    match Choice::read(review) {
                        Some(choice)
                            if self.peer.manage()
                                && view.catalogs.target(&choice).is_some()
                                && choice.harness == *harness_revision
                                && selection.as_ref() == Some(&choice.selection) => {}
                        None if review == Some(revision)
                            && selection.is_none()
                            && harness_revision.is_none() => {}
                        _ => return,
                    }
                }
                if draft.pending.is_some()
                    || composer.model_review.is_some()
                    || composer.loading_profiles.is_some()
                    || &*composer.input.read(cx).value() != text.as_str()
                    || draft.text != *text
                    || composer.picking.is_some()
                    || draft.attachment_set.is_some() != !composer.attachments.is_empty()
                    || (!composer.attachments.is_empty()
                        && (!view.files_allowed(key.starting, draft.template_revision.as_deref())
                            || !self.peer.manage()))
                    || (text.trim().is_empty() && composer.attachments.is_empty())
                    || text.len() > 65536
                    || key.starting != matches!(call, Call::Start { .. })
                    || !matches_review(view, &call, None)
                {
                    return;
                }
                if let Err(error) = self.remote.drafts.reserve(&key, draft, intent_id) {
                    composer.unsaved = Some(error);
                    cx.notify();
                    return;
                }
                if !composer.attachments.is_empty() {
                    let transfer = attachments::Upload::default();
                    self.upload = Some(transfer.clone());
                    upload = Some((transfer, composer.attachments.clone()));
                }
                draft.pending = Some(intent_id.clone());
                Some(intent_id.clone())
            }
            Call::SetModel {
                session_id,
                selection,
                ..
            } => {
                if key.starting
                    || !self.peer.configure_models()
                    || !matches_review(view, &call, None)
                    || !view.catalogs.allows_change(session_id, revision, selection)
                    || view
                        .catalogs
                        .source()
                        .is_none_or(|c| &c.selection != view.next_selection())
                {
                    return;
                }
                let Some(composer) = self.composer.as_mut().filter(|c| {
                    c.key == key
                        && c.picking.is_none()
                        && c.draft.pending.is_none()
                        && c.model_review
                            .as_ref()
                            .is_some_and(|r| r.revision == revision && &r.selection == selection)
                }) else {
                    return;
                };
                composer.model_review = None;
                None
            }
            Call::Receipt { intent_id }
                if self.composer.as_ref().is_some_and(|c| {
                    c.key == key && c.draft.pending.as_ref() == Some(intent_id)
                }) =>
            {
                Some(intent_id.clone())
            }
            _ if matches_review(view, &call, request.as_ref()) => None,
            _ => return,
        };
        self.deliveries = None;
        self.sending = true;
        self.notice = None;
        let action = Action {
            key: key.clone(),
            revision: revision.to_owned(),
            request,
            call,
            intent: intent.clone(),
            upload,
        };
        let remote = self.remote.clone();
        let queued = matches!(action.call, Call::QueueAction { .. });
        let configuring = matches!(action.call, Call::SetModel { .. });
        let answered = action
            .request
            .as_ref()
            .filter(|r| r.question.is_some())
            .cloned();
        let job = tokio::spawn(action.run(remote));
        cx.spawn(async move |this,cx| {
            let outcome = job.await.unwrap_or(Outcome::Unknown);
            let _ = this.update(cx, |this,cx| {
                this.sending = false;
                this.upload=None;
                if let Some(request)=&answered && matches!(outcome,Outcome::Accepted(_)) {
                    this.accepted_answer(&key,request);
                }
                let current=this.draft_key();
                if this.disconnected || current.as_ref().is_none_or(|k|k.peer!=key.peer || k.epoch!=key.epoch || k.session!=key.session) {
                    cx.notify();
                    return;
                }
                if configuring {
                    // The host returns Accepted without an effective selection.
                    // Re-read the source on every outcome. Never retry the action.
                    if let Some(view) = &mut this.session {
                        view.catalogs = Default::default();
                    }
                    this.notice = Some(match outcome {
                        Outcome::Accepted(_) => "The host accepted the model change. Review the next turn settings.",
                        Outcome::NotSent => "Session settings or access changed. No model change was sent.",
                        _ => "The model change was not confirmed. Review the host settings before trying again.",
                    }.into());
                    this.reload(None,cx);
                    cx.notify();
                    return;
                }
                if let Some(intent) = intent && !matches!(outcome,Outcome::Unknown) {
                    let accepted = matches!(outcome,Outcome::Accepted(_));
                    if this.remote.drafts.settle(&key,&intent,accepted).is_err() {
                        this.notice=Some("Could not save the delivery result. Check delivery again before sending another message.".into());
                        this.reload(None,cx);
                        cx.notify();
                        return;
                    }
                    if accepted {this.retained.accepted(&key,&intent);}
                    if let Some(composer)=this.composer.as_mut().filter(|c|c.key==key && c.draft.pending.as_ref()==Some(&intent)){
                        if accepted {this.composer=None;} else {composer.draft.pending=None;}
                    }
                }

                this.notice = match outcome {
                    Outcome::Accepted(new_id) => {
                        if queued { this.edit = None; }
                        if let Some(id) = new_id {
                            if current.as_ref()==Some(&key) {this.clear_reader(cx);this.selected = Some(id);None}
                            else {Some("New session started. Open it from the session list.".into())}
                        } else {None}
                    }
                    Outcome::Refused => Some("The host did not accept this message. Review your draft before sending again.".into()),
                    Outcome::UploadStopped=>Some("Attachment upload stopped. No message was sent. Review your files and permissions.".into()),
                    Outcome::NotSent => Some("The session or permissions changed. Nothing was sent. Review the updated session.".into()),
                    Outcome::Unknown => Some("Delivery is unconfirmed. Check the host before trying again.".into()),
                };
                this.reload(None,cx);
            });
        }).detach();
        cx.notify();
    }

    pub(super) fn composer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut panel = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .border_t_1()
            .border_color(self.palette.border);
        if !self.starting
            && let Some(view) = &self.session
        {
            panel = panel.child(self.note(format!(
                "Next turn · {}",
                models::review_label(view.next_selection())
            )));
            let permission = view.catalogs.source().and_then(|c| c.permission.as_ref());
            if let Some(label) = permission
                .map(|p| p.label.as_str())
                .or_else(|| view.template.as_ref().map(|t| t.mode.as_str()))
            {
                let mut access = self.note(format!("Host access · {label}"));
                if permission.is_some_and(|p| p.warning) {
                    access = access.text_color(self.palette.warning);
                }
                panel = panel.child(access);
            }
        }
        if !self.peer.permits(Scope::Operate) {
            return panel.child(
                self.note("Read access only. Ask the host for permission to send messages."),
            );
        }
        let Some(key) = self.draft_key() else {
            return panel;
        };
        if let Err(error) = self.ensure_composer(&key, window, cx) {
            panel = panel.child(self.note(error).text_color(self.palette.danger));
            if key.starting || self.retained.has_start(&key) {
                panel = panel.child(
                    Button::new("switch-retained")
                        .small()
                        .label(if key.starting {
                            "Back to session"
                        } else {
                            "Resume new session draft"
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.draft_key().as_ref() == Some(&key) {
                                this.starting = !key.starting;
                                cx.notify();
                            }
                        })),
                );
            }
            return panel;
        }
        let Some(view) = self.session.as_ref() else {
            return panel;
        };
        let Some(composer) = self.composer.as_ref() else {
            return panel;
        };
        let draft = composer.draft.clone();
        if let Some(error) = composer.unsaved {
            panel = panel
                .child(self.note(error).text_color(self.palette.danger))
                .child(
                    Button::new("retry-draft")
                        .small()
                        .label("Retry save")
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(composer) = &mut this.composer
                                && composer.unsaved.is_some()
                                && composer.draft.pending.is_none()
                            {
                                composer.unsaved = this
                                    .remote
                                    .drafts
                                    .edit(&composer.key, &composer.draft)
                                    .err();
                                cx.notify();
                            }
                        })),
                );
        }
        let revision = view.revision.clone();
        let disabled = !self.can_act() || composer.picking.is_some();
        let mut buttons = div().flex().items_center().flex_wrap().gap_2();
        let choice = Choice::read(draft.template_revision.as_deref());
        if key.starting {
            panel = self.launch_panel(panel, view, composer, cx);
        } else {
            panel = self.session_models(panel, view, composer, cx);
        }
        panel = self.attachment_panel(panel, cx);
        if view.template.is_some() || key.starting || composer.has_start {
            let switch_key = key.clone();
            buttons = buttons.child(
                Button::new("switch-draft")
                    .small()
                    .ghost()
                    .label(if key.starting {
                        "Back to session"
                    } else {
                        if composer.has_start {
                            "Resume new session draft"
                        } else {
                            "New session here"
                        }
                    })
                    .disabled(composer.picking.is_some() || (disabled && self.upload.is_none()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if (this.can_act() || this.upload.is_some())
                            && this.draft_key().as_ref() == Some(&switch_key)
                        {
                            this.park_composer();
                            this.starting = !this.starting;

                            cx.notify();
                        }
                    })),
            );
        }
        if let Some(upload) = &self.upload {
            return panel.child(buttons).child(upload.panel(cx));
        }
        if let Some(intent_id) = draft.pending {
            let held = intent_id.clone();
            let target = key.clone();
            buttons = buttons.child(
                Button::new("set-aside")
                    .small()
                    .label("Set aside and write another")
                    .disabled(disabled)
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.set_aside(&target, &held, cx)),
                    ),
            );
            return panel
                .child(buttons)
                .child(self.note(
                    "This message is awaiting confirmation. Checking it will not send it again.",
                ))
                .child(
                    Button::new("check-receipt")
                        .small()
                        .label("Check delivery")
                        .disabled(disabled)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.submit(
                                Call::Receipt {
                                    intent_id: intent_id.clone(),
                                },
                                None,
                                &revision,
                                cx,
                            )
                        })),
                );
        }
        if key.starting && view.template.is_none() {
            return panel
                .child(self.note("The host no longer offers this session as a template."))
                .child(buttons);
        }
        if key.starting
            && draft.template_revision.as_ref().is_some_and(|r| {
                r != &revision
                    && !choice
                        .as_ref()
                        .is_some_and(|v| self.peer.manage() && view.catalogs.target(v).is_some())
            })
        {
            if composer.loading_profiles.is_some() {
                return panel.child(buttons);
            }
            if let Some(template) = &view.template {
                panel = panel.child(self.note(format!(
                    "Current host template · {} · {} · {}",
                    template.provider, template.model, template.mode
                )));
            }
            return panel
                .child(self.note("The previous selection is unavailable. Review the profile and model before starting."))
                .child(
                    buttons.child(
                        Button::new("review-template")
                            .small()
                            .label("Use current host template")
                            .disabled(disabled)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.can_act() && this.draft_key().as_ref() == Some(&key) && this.session.as_ref().is_some_and(|s|s.revision == revision && s.template.is_some()) {
                                    let Some(composer) =
                                        this.composer.as_mut().filter(|c| c.key == key && c.draft.pending.is_none() && c.draft.template_revision == draft.template_revision)
                                    else {
                                        return;
                                    };
                                    composer.draft.template_revision = Some(revision.clone());
                                    composer.unsaved =
                                        this.remote.drafts.edit(&key, &composer.draft).err();
                                    cx.notify();
                                }
                            })),
                    ),
                );
        }
        buttons = buttons.children(self.import_button(cx));
        let summary = &view.control.summary;
        let queue = !key.starting
            && (summary.latest_turn_status.is_active() || !summary.queue.entries.is_empty());
        if draft.text.len() > 65536 {
            panel = panel.child(self.note("Messages must be at most 64 KiB."));
        }
        let can_send = composer.unsaved.is_none()
            && composer.model_review.is_none()
            && composer.loading_profiles.is_none()
            && composer.picking.is_none()
            && draft.attachment_set.is_some() == !composer.attachments.is_empty()
            && (composer.attachments.is_empty()
                || view.files_allowed(key.starting, draft.template_revision.as_deref())
                    && self.peer.manage())
            && (!draft.text.trim().is_empty() || !composer.attachments.is_empty())
            && draft.text.len() <= 65536;
        let label = if key.starting {
            "Start session"
        } else if queue {
            "Queue"
        } else {
            "Send"
        };
        buttons = buttons.child(
            Button::new("send")
                .small()
                .primary()
                .label(label)
                .disabled(disabled || !can_send)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.composer.as_ref().is_some_and(|c| {
                        c.key == key
                            && c.draft.attachment_set == draft.attachment_set
                            && c.draft.template_revision == draft.template_revision
                    }) {
                        return;
                    }
                    let intent_id = Uuid::new_v4().to_string();
                    let session_id = key.session.clone();
                    let text = draft.text.clone();
                    let call = if key.starting {
                        Call::Start {
                            session_id,
                            revision: revision.clone(),
                            intent_id,
                            text,
                            selection: choice.as_ref().map(|v| v.selection.clone()),
                            files: None,
                            harness_revision: choice.as_ref().and_then(|v| v.harness.clone()),
                        }
                    } else {
                        Call::Send {
                            session_id,
                            revision: revision.clone(),
                            intent_id,
                            text,
                            queue,
                            files: None,
                        }
                    };
                    this.submit(call, None, &revision, cx);
                })),
        );
        panel.child(buttons)
    }
}

#[cfg(test)]
mod tests {
    use super::{Outcome, RemoteSendStatus, Reply, receipt};

    #[::core::prelude::v1::test]
    fn an_expired_or_unresolved_receipt_never_unlocks_a_send() {
        for status in [
            RemoteSendStatus::Expired,
            RemoteSendStatus::Uncertain,
            RemoteSendStatus::Conflict,
        ] {
            let reply = Reply::Receipt {
                intent_id: "original".into(),
                status,
                session_id: Some("here".into()),
                turn_id: None,
            };
            assert!(matches!(
                receipt(reply, "original", "here", false),
                Outcome::Unknown
            ));
        }
    }

    #[::core::prelude::v1::test]
    fn a_different_receipt_or_target_never_clears_an_unconfirmed_draft() {
        let acknowledged = |id: &str, session: Option<&str>| Reply::Receipt {
            intent_id: id.into(),
            status: RemoteSendStatus::Admitted,
            session_id: session.map(str::to_string),
            turn_id: None,
        };
        assert!(matches!(
            receipt(acknowledged("old", Some("here")), "new", "here", false),
            Outcome::Unknown
        ));
        assert!(matches!(
            receipt(acknowledged("new", Some("there")), "new", "here", false),
            Outcome::Unknown
        ));
        assert!(matches!(
            receipt(acknowledged("new", None), "new", "here", false),
            Outcome::Unknown
        ));
        assert!(matches!(
            receipt(acknowledged("new", None), "new", "here", true),
            Outcome::Unknown
        ));
        assert!(
            matches!(receipt(acknowledged("new",Some("created")),"new","here",true),Outcome::Accepted(Some(id)) if id == "created")
        );
        let queued = |session: &str| Reply::Receipt {
            intent_id: "new".into(),
            status: RemoteSendStatus::Queued,
            session_id: Some(session.into()),
            turn_id: None,
        };
        assert!(matches!(
            receipt(queued("created"), "new", "here", true),
            Outcome::Unknown
        ));
        assert!(matches!(
            receipt(queued("here"), "new", "here", false),
            Outcome::Accepted(None)
        ));
        assert!(matches!(
            receipt(acknowledged("new", Some("here")), "new", "here", false),
            Outcome::Accepted(None)
        ));
    }
}
