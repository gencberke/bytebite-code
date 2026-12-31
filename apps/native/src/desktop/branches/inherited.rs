//! A fork reads one visible page of its source at a time. Inherited
//! messages never mount a source composer, control or live event stream.
use super::*;
use crate::desktop::conversation::ViewCx;
use bytebite_code_contracts::{HistoryItemCollection, HistoryWindow, SessionFork};
use bytebite_code_native_client::workspace_access::LocalWorkspace;
use source::{Failure, Page, Place, Source};

mod attachment;
mod source;

pub(in crate::desktop) struct Reading {
    place: Place,
    ticket: String,
    generation: u64,
    content: Option<Result<Page, Failure>>,
    lease: Arc<()>,
    preview: Option<attachment::Preview>,
}

impl Reading {
    pub(super) fn matches(&self, row: &SessionSummary, epoch: &str) -> bool {
        self.place.source.matches(row, epoch)
    }
    pub(super) fn visible(&self, model: &Model) -> bool {
        self.place.source.visible(model)
    }
    fn page(&self) -> Option<&Page> {
        self.content.as_ref()?.as_ref().ok()
    }
}

impl Desktop {
    pub(in crate::desktop) fn forget_inherited_source(&mut self, session: &str, cx: &mut App) {
        if self
            .branches
            .lookup
            .as_ref()
            .is_some_and(|(_, id)| id == session)
        {
            self.branches.lookup = None;
            self.branches.deleted_forks.insert((
                self.model.read(cx).snapshot.epoch.clone(),
                session.to_owned(),
            ));
            self.notices.show("This session was deleted.".into(), cx);
        }
        for view in self.tabs.values() {
            if view
                .read(cx)
                .conversation
                .inherited
                .as_ref()
                .is_some_and(|r| r.place.source.contains(session))
            {
                view.as_mut(cx).conversation.inherited = None;
            }
        }
    }

    pub(in crate::desktop) fn retain_inherited(&mut self, cx: &mut App) {
        let visible = self.state(cx).visible_tabs(&self.tabs).collect::<Vec<_>>();
        let hidden = self.state(cx).covered() || !self.submissions.read(cx).online;
        for (key, view) in &self.tabs {
            let tab = view.read(cx);
            if let Some(r) = &tab.conversation.inherited
                && (hidden || !visible.contains(key) || tab.generation != r.generation)
            {
                view.as_mut(cx).conversation.inherited = None;
            }
        }
    }
}
impl Conversation {
    fn source_current(&self, source: &Source, cx: &App) -> bool {
        self.services.submissions.read(cx).online
            && !self.state(cx).covered()
            // A Side chat may cover this pane while its source is read.
            && self.state(cx).layout.panes.iter().any(|p| p.current == self.key)
            && self.summary(cx).is_some_and(|row| {
                source.matches(row, &self.services.model.read(cx).snapshot.epoch)
            })
            && source.visible(self.services.model.read(cx))
            && (self.opening.is_none()
                && self.history.as_ref().is_some_and(|h| {
                    h.control.epoch == self.services.model.read(cx).snapshot.epoch
                        && source.matches(&h.control.summary, &h.control.epoch)
                        && self.session.as_ref() == Some(&h.control.session_id)
                        && h.before.is_none()
                        && h.turns.first().is_none_or(|t| t.position == 0)
                }))
    }

    fn reading(&self, cx: &App) -> Option<&Reading> {
        let r = self.conversation.inherited.as_ref()?;
        (self.generation == r.generation && self.source_current(&r.place.source, cx)).then_some(r)
    }

    fn read_inherited(&mut self, place: Place, expected: Option<&str>, cx: &mut ViewCx) {
        if !self.source_current(&place.source, cx)
            || place.position > place.source.anchor().position
            || self.reading(cx).map(|r| r.ticket.as_str()) != expected
        {
            return;
        }
        let ticket = id();
        let lease = Arc::new(());
        let weak = Arc::downgrade(&lease);
        let listed = place.source.listed(self.services.model.read(cx));
        let engine = self.workspace.clone();
        self.conversation.inherited = Some(Reading {
            place: place.clone(),
            ticket: ticket.clone(),
            generation: self.generation,
            content: None,
            lease,
            preview: None,
        });
        let job = tokio::task::spawn_blocking(move || place.read(&engine, listed, weak));
        cx.spawn(async move |this, cx| {
            let result = job.await.unwrap_or(Err(Failure::Unavailable));
            let _ = this.update(cx, |this, cx| {
                if this.reading(cx).is_some_and(|r| r.ticket == ticket) {
                    this.conversation.inherited.as_mut().unwrap().content = Some(result);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(in crate::desktop) fn inherited_view(
        &self,

        p: Palette,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<Div> {
        let key = self.key;
        let root = self.summary(cx)?;
        let first = Source::start(root, self.services.model.read(cx))?;
        if !first.visible(self.services.model.read(cx)) {
            return Some(caption("The original fork point could not be verified.", p));
        }
        if !self.source_current(&first, cx) {
            return None;
        }
        let Some(reading) = self.reading(cx) else {
            // A virtual list may lay out earlier turns beyond its viewport.
            // Start only after the first own turn's marker is actually painted.
            let weak = cx.weak_entity();
            let generation = self.generation;
            return Some(
                caption("Loading source turn…", p).relative().child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, cx| {
                            if !window.is_visible()
                                || bounds.intersect(&window.content_mask().bounds).is_empty()
                            {
                                return;
                            }
                            window.defer(cx, move |_, cx| {
                                let _ = weak.update(cx, |s, cx| {
                                    if s.generation == generation {
                                        s.read_inherited(first.first_page(), None, cx);
                                    }
                                });
                            });
                        },
                    )
                    .absolute()
                    .inset_0()
                    .size_full(),
                ),
            );
        };
        let place = &reading.place;
        let source = &place.source;
        let anchor = source.anchor();
        let page = reading.page();
        let ancestor = page
            .and_then(|page| page.relative.parent.as_deref())
            .and_then(|parent| {
                source.parent(
                    parent,
                    self.services
                        .model
                        .read(cx)
                        .session(&parent.source_id)
                        .is_some(),
                )
            });
        let action_for = |name: &'static str, glyph: &'static str, step: Place| {
            let ticket = reading.ticket.clone();
            icon(
                format!("inherited-{key}-{name}"),
                name,
                glyph,
                p,
                cx,
                move |s, _, cx| {
                    s.read_inherited(step.clone(), Some(&ticket), cx);
                },
            )
        };
        let navigate = |cx: &ViewCx, name: &'static str, step: Place| {
            let ticket = reading.ticket.clone();
            button(
                format!("source-{key}-{name}"),
                name,
                p,
                cx,
                move |s, _, cx| {
                    s.read_inherited(step.clone(), Some(&ticket), cx);
                },
            )
        };
        let mut view = column().w_full().min_h_0().gap(px(5.)).px(px(10.));
        if let Some(page) = page {
            let mut controls = row().flex_wrap().w_full().gap(px(4.));
            if let Some(previous) = place.previous(ancestor.as_ref()) {
                controls = controls.child(action_for("Previous turn", "chevron-left", previous));
            }
            controls = controls.child(caption(
                format!(
                    "Turn {} of {}",
                    u64::from(place.position) + 1,
                    u64::from(anchor.position) + 1
                ),
                p,
            ));
            if let Some(next) = place.next() {
                controls = controls.child(action_for("Next turn", "chevron-right", next));
            }
            if let Some(ancestor) = ancestor.filter(|_| place.position > 0) {
                controls = controls.child(navigate(cx, "Earlier session", ancestor.first_page()));
            }
            if let Some(child) = source.child().filter(|_| place.position != anchor.position) {
                controls = controls.child(navigate(cx, "Later session", child));
            }
            if place.position != anchor.position {
                controls =
                    controls
                        .child(fill())
                        .child(navigate(cx, "Fork point", source.first_page()));
            }
            let mut body = column()
                .id(format!("source-page-{key}-{}", reading.ticket))
                .w_full()
                .max_h(px(320.))
                .overflow_y_scroll()
                .gap(px(8.))
                .px(px(8.))
                .py(px(4.))
                .text_size(px(p.chat_size));
            if let Some(cursor) = page.older.clone() {
                body = body.child(
                    navigate(
                        cx,
                        "Earlier activity",
                        place.with_window(HistoryWindow::Before { cursor }),
                    )
                    .self_start(),
                );
            }
            for item in &page.items {
                let text = &item.text.preview;
                match item.kind {
                    ItemKind::UserMessage => {
                        let mut bubble = column()
                            .rounded(px(9.))
                            .bg(p.user_message)
                            .p(px(8.))
                            .child(text.clone());
                        for attachment in item.attachments.iter().flatten() {
                            bubble = bubble
                                .child(self.inherited_attachment(reading, item, attachment, p, cx));
                        }
                        for skill in item.skills.iter().flatten() {
                            bubble = bubble.child(caption(skill.name.clone(), p));
                        }
                        body = body.child(bubble);
                    }
                    ItemKind::AssistantMessage if item.text.complete && item.completed => {
                        body = body.child(message::assistant(
                            &format!("inherited-{key}-{}-{}", reading.ticket, item.id),
                            text,
                            true,
                            p,
                            window,
                            cx,
                        ));
                    }
                    _ => {
                        if let Some(work) = &item.work {
                            body = body.child(caption(work.title.preview.clone(), p));
                        } else if !text.is_empty() {
                            body = body.child(div().child(text.clone()));
                        }
                    }
                }
                if !item.text.complete {
                    body = body.child(caption("Partial message preview", p));
                }
            }
            if let Some(cursor) = page.newer.clone() {
                body = body.child(
                    navigate(
                        cx,
                        "Later activity",
                        place.with_window(HistoryWindow::After { cursor }),
                    )
                    .self_start(),
                );
            }
            let mut marker = row().gap(px(6.)).child(mark("git-fork", 14., p.muted));
            let listed = self.services.model.read(cx).session(&anchor.source_id);
            let title = listed.map_or(&page.relative.title, |s| &s.title);
            marker = marker.child(caption(format!("Forked from {title}"), p).truncate());
            let ticket = reading.ticket.clone();
            let dest = anchor.source_id.clone();
            marker = marker.child(button(
                format!("source-open-{key}"),
                "Open",
                p,
                cx,
                move |_, _, cx| {
                    cx.emit(conversation::Event::OpenSource(
                        ticket.clone(),
                        dest.clone(),
                    ))
                },
            ));

            view = view.child(controls).child(body).child(marker);
        } else {
            let mut line = row().gap(px(5.));
            line = match &reading.content {
                Some(Err(Failure::Deleted)) => {
                    line.child(caption("Forked from a deleted session", p))
                }
                Some(Err(Failure::Invalid)) => {
                    line.child(caption("The original fork point could not be verified.", p))
                }
                Some(Err(_)) => line
                    .child(caption("Could not read the original session.", p))
                    .child(navigate(cx, "Retry", place.clone())),
                _ => line.child(caption("Loading source turn…", p)),
            };
            if place.position != anchor.position {
                line = line.child(navigate(cx, "Fork point", source.first_page()));
            }
            if let Some(child) = source.child() {
                line = line.child(navigate(cx, "Later session", child));
            }
            view = view.child(line);
        }
        Some(view.child(separator(p)))
    }
}
impl Desktop {
    pub(in crate::desktop) fn open_source(
        &mut self,
        key: TabId,
        ticket: String,
        dest: String,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let s = self;
        let Some(reading) = s.tab(key, cx).and_then(|t| t.reading(cx)).filter(|r| {
            r.ticket == ticket && r.page().is_some() && r.place.source.anchor().source_id == dest
        }) else {
            return;
        };
        if let Some(row) = s.model.read(cx).session(&dest) {
            if row.archive.is_none() {
                s.open(Some(dest.clone()), true, w, cx);
            }
            return;
        }
        let ticket = reading.ticket.clone();
        s.read_branch(dest.clone(), w, cx, move |s, control, w, cx| {
            let Some(reading) = s
                .tab(key, cx)
                .and_then(|t| t.reading(cx))
                .filter(|r| r.ticket == ticket)
            else {
                return;
            };
            let source = &reading.place.source;
            if source.accepts(source.anchor(), &control.summary) {
                s.open_archived_relative(&control, w, cx);
            } else {
                s.notices
                    .show("Could not verify the original session.".into(), cx);
            }
        });
    }
}
