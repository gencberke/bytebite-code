use super::*;
use crate::remote::delivery::{Outcome, Submission, matches_review};
use crate::remote::{Choice, Draft};
use bytebite_code_contracts::ApprovalRequest;

pub(super) struct Composer {
    pub(super) key: DraftKey,
    pub(super) input: Entity<TextareaState>,
    pub(super) drop_area: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    pub(super) attachments: attachments::DraftFiles,
    pub(super) picking: Option<(Uuid, Task<()>)>,
    _listener: Subscription,
    pub(super) draft: Draft,
    pub(super) unsaved: Option<&'static str>,
    has_start: bool,
    pub(super) options_open: bool,
    pub(super) model_review: Option<models::Review>,
    pub(super) loading_profiles: Option<Task<()>>,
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

    pub(super) fn ensure_composer(
        &mut self,
        key: &DraftKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), &'static str> {
        if self.composer.as_ref().is_some_and(|c| c.key == *key) {
            return Ok(());
        }
        self.park_composer();
        let (draft, attachments, unsaved) = self
            .retained
            .recover(key, self.remote.composer_draft(key))?;
        let has_start = if key.starting {
            false
        } else {
            self.remote
                .composer_draft(&DraftKey {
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
            composer.unsaved = this.remote.edit_composer(&composer.key, draft).err();
            cx.emit(PeerEvent::Edited);
            cx.notify();
        });
        self.composer = Some(Composer {
            drop_area: Default::default(),
            key,
            input,
            attachments: attachments.unwrap_or_else(|| self.attachment_budget.empty()),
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

    fn switch_draft(&mut self, key: &DraftKey, cx: &mut Context<Self>) {
        if self.draft_key().as_ref() != Some(key) {
            return;
        }
        if self.project_start.is_some() {
            // Only this explicit navigation may load and acknowledge the source.
            self.select(key.session.clone(), cx);
        } else {
            self.park_composer();
            self.starting = !key.starting;
            cx.notify();
        }
    }

    fn send_message(
        &mut self,
        key: &DraftKey,
        shown: &Draft,
        revision: &str,
        queue: bool,
        cx: &mut Context<Self>,
    ) {
        if !self.can_submit()
            || !self.peer.permits(Scope::Operate)
            || self.draft_key().as_ref() != Some(key)
        {
            return;
        }
        let Some(view) = self.session.as_ref().filter(|s| {
            s.revision == revision
                && s.control.summary.archive.is_none()
                && (!key.starting || s.template.is_some())
        }) else {
            return;
        };
        let Some(composer) = self
            .composer
            .as_mut()
            .filter(|c| &c.key == key && c.unsaved.is_none())
        else {
            return;
        };
        let draft = &mut composer.draft;
        if key.starting {
            let review = draft.template_revision.as_deref();
            match Choice::read(review) {
                Some(choice) if self.peer.manage() && view.catalogs.target(&choice).is_some() => {}
                None if review == Some(revision) => {}
                _ => return,
            }
        }
        if draft.pending.is_some()
            || composer.model_review.is_some()
            || composer.loading_profiles.is_some()
            || &*composer.input.read(cx).value() != shown.text.as_str()
            || draft.text != shown.text
            || draft.template_revision != shown.template_revision
            || draft.attachment_set != shown.attachment_set
            || composer.picking.is_some()
            || (!composer.attachments.is_empty()
                && (!view.files_allowed(key.starting, draft.template_revision.as_deref())
                    || !self.peer.manage()))
            || (draft.text.trim().is_empty() && composer.attachments.is_empty())
            || draft.text.len() > 65536
        {
            return;
        }
        let action =
            match self
                .remote
                .prepare_message(key, revision, draft, &composer.attachments, queue)
            {
                Ok(action) => action,
                Err(error) => {
                    composer.unsaved = Some(error);
                    cx.notify();
                    return;
                }
            };
        draft.pending = action.intent().map(str::to_owned);
        self.upload = action.upload();
        self.run_submission(key.clone(), action, false, false, None, cx);
    }

    pub(super) fn submit(
        &mut self,
        call: Call,
        request: Option<ApprovalRequest>,
        revision: &str,
        cx: &mut Context<Self>,
    ) {
        // The next model comes from the catalogs that a refresh may replace.
        let ready = if matches!(call, Call::SetModel { .. }) {
            self.can_act()
        } else {
            self.can_submit()
        };
        if !ready
            || (self.project_start.is_some() && !matches!(call, Call::Receipt { .. }))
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
        let queued = matches!(call, Call::QueueAction { .. });
        let configuring = matches!(call, Call::SetModel { .. });
        let answered = request.as_ref().filter(|r| r.question.is_some()).cloned();
        match &call {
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
            }
            Call::Receipt { intent_id }
                if self.composer.as_ref().is_some_and(|c| {
                    c.key == key && c.draft.pending.as_ref() == Some(intent_id)
                }) => {}
            _ if matches_review(view, &call, request.as_ref()) => {}
            _ => return,
        }
        let action = match call {
            Call::Receipt { intent_id } => self.remote.check_delivery(&key, &intent_id, false),
            other => self.remote.reviewed_action(&key, revision, request, other),
        };
        let Ok(action) = action else {
            self.notice =
                Some("Check the selected computer and its access before continuing.".into());
            cx.notify();
            return;
        };
        self.run_submission(key, action, queued, configuring, answered, cx);
    }

    fn run_submission(
        &mut self,
        key: DraftKey,
        action: Submission,
        queued: bool,
        configuring: bool,
        answered: Option<ApprovalRequest>,
        cx: &mut Context<Self>,
    ) {
        self.deliveries = None;
        // The refresh would replace the view this action was reviewed in. The
        // watch has moved past its change, so read everything afterwards.
        if self.loading.take().is_some() {
            self.due = Some(stream::Change::All);
        }
        self.sending = true;
        self.notice = None;
        let intent = action.intent().map(str::to_owned);
        let job = tokio::spawn(action.run());
        cx.spawn(async move |this,cx| {
            let completion = job.await.ok();
            let outcome = completion.as_ref().map_or(Outcome::Unknown, |v| v.outcome().clone());
            let _ = this.update(cx, |this,cx| {
                this.sending = false;
                this.upload=None;
                if let Some(request)=&answered && matches!(outcome,Outcome::Accepted(_)) {
                    this.accepted_answer(&key,request);
                }
                let current=this.draft_key();
                if this.disconnected || current.as_ref().is_none_or(|k|k.peer!=key.peer || k.epoch!=key.epoch || k.session!=key.session) {
                    if this.due.is_some() {
                        this.reload(None, cx);
                    }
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
                    if completion.is_none_or(|checked| checked.publish().is_err()) {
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
                            if current.as_ref()==Some(&key) && this.claim_session(&id, cx) {this.clear_reader(cx);this.selected = Some(id);None}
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
        let settings = self.composer_settings(cx);
        self.composer_fields(window, cx).children(settings)
    }

    /// The line under the draft, as under a local one: the access the host
    /// gives the agent, the computer it works on, and the next turn's model.
    fn composer_settings(&self, cx: &Context<Self>) -> Option<Div> {
        let view = self.session.as_ref().filter(|_| !self.starting)?;
        let p = self.palette;
        let glyph = |name: &str, color| {
            svg()
                .path(format!("icons/{name}.svg"))
                .size(px(16.))
                .flex_none()
                .text_color(color)
        };
        let part = || div().flex().items_center().min_w_0().gap(px(6.));
        let permission = view.catalogs.source().and_then(|c| c.permission.as_ref());
        let access = permission
            .map(|p| p.label.as_str())
            .or_else(|| view.template.as_ref().map(|t| t.mode.as_str()))
            .map(|label| {
                let (icon, ink) = if permission.is_some_and(|p| p.warning) {
                    ("exclamation-mark-circle", p.warning)
                } else {
                    ("shield-check", p.foreground)
                };
                part()
                    .id("remote-access")
                    .role(Role::Label)
                    .aria_label(format!("Host access, {label}"))
                    .text_color(ink)
                    .child(glyph(icon, ink))
                    .child(div().truncate().child(label.to_owned()))
            });
        let computer = part()
            .id("remote-composer-computer")
            .role(Role::Label)
            .aria_label(format!("Works on {}", self.label))
            .child(glyph("desktop", p.foreground))
            .child(div().truncate().child(self.label.clone()));
        let next = view.next_selection();
        let provider = &view.control.summary.provider;
        let colors = cx
            .global::<crate::appearance::Appearance>()
            .preferences
            .provider_colors;
        let model = part()
            .id("remote-next-model")
            .role(Role::Label)
            .aria_label(format!("Next turn, {}", models::review_label(next)))
            .child(crate::provider_mark::provider_mark(provider, colors, p))
            .child(div().truncate().child(next.model.clone()))
            .children(next.effort.as_ref().map(|effort| {
                div()
                    .min_w_0()
                    .flex_shrink(1000.)
                    .truncate()
                    .text_color(p.muted)
                    .child(format!("· {}", crate::inspector::effort_name(effort)))
            }));
        Some(
            div()
                .flex()
                .items_center()
                .min_h(px(28.))
                .px(px(4.))
                .gap(px(14.))
                .children(access)
                .child(computer)
                .child(div().flex_1())
                .child(model),
        )
    }

    fn composer_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut panel = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .border_t_1()
            .border_color(self.palette.border);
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
                        .label(if self.project_start.is_some() {
                            "Open source session"
                        } else if key.starting {
                            "Back to session"
                        } else {
                            "Resume new session draft"
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.switch_draft(&key, cx);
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
                                    .edit_composer(&composer.key, &composer.draft)
                                    .err();
                                cx.notify();
                            }
                        })),
                );
        }
        let revision = view.revision.clone();
        let disabled = !self.can_act() || composer.picking.is_some();
        let blocked = !self.can_submit() || composer.picking.is_some();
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
                    .label(if self.project_start.is_some() {
                        "Open source session"
                    } else if key.starting {
                        "Back to session"
                    } else {
                        if composer.has_start {
                            "Resume new session draft"
                        } else {
                            "New session here"
                        }
                    })
                    .disabled(
                        composer.picking.is_some()
                            || (disabled
                                && (self.upload.is_none() || self.project_start.is_some())),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.can_act() || this.upload.is_some() {
                            this.switch_draft(&switch_key, cx);
                        }
                    })),
            );
        }
        if let Some(upload) = &self.upload {
            return panel.child(buttons).child(attachments::panel(upload, cx));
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
                        .disabled(blocked)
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
                                        this.remote.edit_composer(&key, &composer.draft).err();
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
                .disabled(blocked || !can_send)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.composer.as_ref().is_some_and(|c| {
                        c.key == key
                            && c.draft.attachment_set == draft.attachment_set
                            && c.draft.template_revision == draft.template_revision
                    }) {
                        return;
                    }
                    this.send_message(&key, &draft, &revision, queue, cx);
                })),
        );
        panel.child(buttons)
    }
}
