//! The attachment viewer never grants the composer a saved-message handle.
//! A mounted tile owns its thumbnail, while an open modal owns one full sample.
use super::*;
use bytebite_code_contracts::{MessageAttachment, MessageAttachmentKind as Kind};
use bytebite_code_native::{media::viewer::PictureView, tooltip::Tooltip};
use gpui::StyledImage;
mod content;
mod playback;
mod viewer;
use content::{Content, Request, Sample};
mod tile;

/// What holds a file.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Message,
    Queue,
    Draft,
}

#[derive(Clone, PartialEq, Eq)]
struct Target {
    /// Empty for the draft of a new Session.
    session: String,
    /// The sent message, or the queued one. A draft has none.
    item: String,
    place: Place,
    file: MessageAttachment,
}

pub(super) struct Viewer {
    epoch: String,
    generation: u64,
    target: Target,
    sample: Entity<Sample>,
    _observe: Subscription,
    focus: FocusHandle,
    previous: Option<FocusHandle>,
    picture: Entity<PictureView>,
    copied: bool,
}

pub(in crate::desktop) fn size_label(bytes: u32) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{} KB", (bytes + 512) / 1024)
    } else {
        format!("{:.1} MB", f64::from(bytes) / (1024. * 1024.))
    }
}

// Loaded turns define reading order, independent of virtual row mount order.
// A file opened from Session details outside that window remains inspectable.
fn adjacent(history: &History, current: &Target, forward: bool) -> Option<Target> {
    if current.file.kind != Kind::Image
        || current.place == Place::Draft
        || history.control.session_id != current.session
    {
        return None;
    }
    let mut images = Vec::new();
    for turn in &history.turns {
        let entries = history
            .items
            .get(&turn.id)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let first = turn.user_message.as_ref();
        let first = first.map(|first| entries.iter().find(|i| i.id == first.id).unwrap_or(first));
        for item in first.into_iter().chain(
            entries
                .iter()
                .filter(|item| first.is_none_or(|f| f.id != item.id)),
        ) {
            if item.session_id != current.session || item.turn_id != turn.id || !user_words(item) {
                continue;
            }
            for file in item
                .attachments
                .iter()
                .flatten()
                .filter(|f| f.kind == Kind::Image)
            {
                images.push((&item.id, file));
            }
        }
    }
    if images.len() < 2 {
        return None;
    }
    let index = images
        .iter()
        .position(|&(item, file)| item == &current.item && file == &current.file)?;
    let next = if forward {
        (index + 1) % images.len()
    } else {
        (index + images.len() - 1) % images.len()
    };
    let (item, file) = images[next];
    Some(Target {
        session: current.session.clone(),
        item: item.clone(),
        place: Place::Message,
        file: file.clone(),
    })
}

fn queued(row: &SessionSummary, message: &str, file: &MessageAttachment) -> bool {
    row.queue.entries.iter().any(|entry| {
        entry.id == message
            && entry.delivery_turn_id.is_none()
            && entry.attachments.iter().flatten().any(|f| f == file)
    })
}

/// A message or a steer of the user, which both own the files sent with them.
fn user_words(item: &HistoryItem) -> bool {
    (item.kind == ItemKind::UserMessage && item.child_item_id.is_none())
        || steer::read(item).is_some()
}

impl Conversation {
    fn saved_attachment_session(&self, session: &str, cx: &App) -> bool {
        self.local_attachment_session(session, cx) || self.archived_attachment_session(session, cx)
    }

    fn local_attachment_session(&self, session: &str, cx: &App) -> bool {
        self.services.submissions.read(cx).online
            && !self.closing(cx)
            && !self.state(cx).covered()
            && self.visible_conversation(cx)
            && self
                .summary(cx)
                .is_some_and(|s| s.id == session && s.archive.is_none() && s.remote_fork.is_none())
            && self.archive.is_none()
            && self.session.as_deref() == Some(session)
    }

    /// A file of the draft that this window can read.
    fn local_draft_file(&self, id: &str, cx: &App) -> bool {
        !id.is_empty()
            && self.draft.attachment_ids.iter().any(|file| file == id)
            && match &self.session {
                Some(session) => self.local_attachment_session(session, cx),
                None => {
                    self.services.submissions.read(cx).online
                        && !self.closing(cx)
                        && !self.state(cx).covered()
                        && self.visible_conversation(cx)
                        && self.archive.is_none()
                }
            }
    }

    /// The draft keeps only names. What the file is comes from the engine.
    pub(in crate::desktop) fn inspect_draft_file(&mut self, id: &str, cx: &mut ViewCx) {
        if !self.local_draft_file(id, cx) {
            return;
        }
        let (engine, session) = (self.workspace.clone(), self.session.clone());
        let (generation, file) = (self.generation, id.to_owned());
        let job = tokio::task::spawn_blocking(move || {
            engine.draft_attachment_metadata(session.as_deref(), &file)
        });
        cx.spawn(async move |this, cx| {
            let file = job.await;
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                match file {
                    Ok(Ok(file)) => cx.emit(Event::DraftAttachment(file)),
                    _ => {
                        let notice = "Could not preview this attachment.";
                        this.services.notices.show(notice.into(), cx);
                    }
                }
            });
        })
        .detach();
    }

    pub(super) fn sent_attachments(
        &self,
        item: &HistoryItem,
        p: Palette,
        w: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<Div> {
        let key = self.key;
        let files = item.attachments.as_ref().filter(|f| !f.is_empty())?;
        let mut group = row()
            .flex_wrap()
            .items_end()
            .justify_end()
            .max_w_full()
            .gap(px(8.));
        let local = user_words(item)
            && self.saved_attachment_session(&item.session_id, cx)
            && self.history.as_ref().is_some_and(|h| {
                h.control.session_id == item.session_id
                    && h.control.epoch == self.services.model.read(cx).snapshot.epoch
            });
        for file in files {
            if !local {
                group = group.child(caption(file.name.clone(), p).truncate());
                continue;
            }
            let target = Target {
                session: item.session_id.clone(),
                item: item.id.clone(),
                place: Place::Message,
                file: file.clone(),
            };
            let epoch = self.services.model.read(cx).snapshot.epoch.clone();
            let generation = self.generation;
            let name = format!("sent-{key}-{generation}-{}-{}", item.id, file.id);
            let detail = format!("{} · {}", file.name, size_label(file.size_bytes));
            let open = target.clone();
            let mut card = action(
                name.clone(),
                format!("Inspect {}", file.name),
                p,
                cx,
                move |this, _, cx| {
                    if this.services.model.read(cx).snapshot.epoch == epoch
                        && this.generation == generation
                    {
                        cx.emit(Event::Attachment(
                            open.session.clone(),
                            open.item.clone(),
                            open.file.clone(),
                        ));
                    }
                },
            )
            .max_w_full()
            .overflow_hidden()
            .rounded(px(12.))
            .gap(px(8.))
            .bg(p.user_message)
            .tooltip(move |w, cx| Tooltip::new(detail.clone()).build(w, cx));
            if file.kind == Kind::Image {
                card = card.w(px(224.)).h(px(144.)).justify_center();
                let fallback = row()
                    .px(px(12.))
                    .gap(px(8.))
                    .child(mark("image-square", 16., p.muted))
                    .child(caption(file.name.clone(), p).truncate());
                if w.visibility() == WindowVisibility::Visible && !self.state(cx).attachment {
                    card =
                        card.child(self.image_tile(Request::Message(target), fallback, None, cx));
                } else {
                    card = card.child(fallback);
                }
            } else {
                card = card
                    .h(px(48.))
                    .px(px(12.))
                    .child(mark("file-document", 16., p.foreground))
                    .child(
                        column()
                            .line_height(px(16.))
                            .child(
                                caption(file.name.clone(), p)
                                    .text_color(p.foreground)
                                    .truncate(),
                            )
                            .child(caption(size_label(file.size_bytes), p)),
                    );
            }
            group = group.child(card);
        }
        Some(group)
    }

    fn load_attachment(&mut self, target: Target, w: &mut Window, cx: &mut ViewCx) {
        let (previous, focus, picture) = match self.conversation.attachment.take() {
            Some(view) => {
                view.picture.update(cx, |picture, cx| picture.turn(cx));
                (view.previous, view.focus, view.picture)
            }
            None => {
                let this = cx.weak_entity();
                let close = move |w: &mut Window, cx: &mut App| {
                    let _ = this.update(cx, |this, cx| this.attachment_command("escape", w, cx));
                };
                let picture = cx.new(|_| PictureView::new(close));
                (w.focused(cx), cx.focus_handle(), picture)
            }
        };
        let engine = self.workspace.clone();
        let sample = cx.new(|cx| {
            let mut sample = Sample::empty(w, cx);
            sample.mount(engine, Request::Viewer(target.clone()), w, cx);
            sample
        });
        let observe = cx.observe(&sample, |this, _, cx| this.changed(cx));
        focus.focus(w, cx);
        self.conversation.attachment = Some(Viewer {
            epoch: self.services.model.read(cx).snapshot.epoch.clone(),
            generation: self.generation,
            target,
            sample,
            _observe: observe,
            focus,
            previous,
            picture,
            copied: false,
        });
        self.changed(cx);
    }

    fn current_attachment(&self, view: &Viewer, cx: &App) -> bool {
        self.state(cx).popover.is_none()
            && self.active_conversation(cx)
            && self.services.model.read(cx).snapshot.epoch == view.epoch
            && self.generation == view.generation
            && match view.target.place {
                Place::Message => self.saved_attachment_session(&view.target.session, cx),
                // A queued message takes its files along when it is sent or removed.
                Place::Queue => {
                    self.local_attachment_session(&view.target.session, cx)
                        && self
                            .summary(cx)
                            .is_some_and(|row| queued(row, &view.target.item, &view.target.file))
                }
                Place::Draft => {
                    self.session.as_deref().unwrap_or_default() == view.target.session
                        && self.local_draft_file(&view.target.file.id, cx)
                }
            }
    }

    fn dismiss_attachment(&mut self, cx: &mut ViewCx) {
        if self.conversation.attachment.take().is_some() {
            self.changed(cx);
        }
    }

    fn attachment_command(&mut self, key: &str, w: &mut Window, cx: &mut ViewCx) {
        let Some(view) = &self.conversation.attachment else {
            return;
        };
        if !self.current_attachment(view, cx) || w.visibility() != WindowVisibility::Visible {
            self.dismiss_attachment(cx);
            return;
        }
        match key {
            "escape" => {
                let previous = view.previous.clone();
                self.dismiss_attachment(cx);
                if let Some(previous) = previous.filter(|focus| focus.is_rendered(w)) {
                    previous.focus(w, cx)
                } else {
                    cx.emit(Event::FocusEditor)
                }
            }
            "left" | "right" => {
                if let Some(next) = self
                    .history
                    .as_ref()
                    .and_then(|h| adjacent(h, &view.target, key == "right"))
                {
                    self.load_attachment(next, w, cx);
                }
            }
            "retry" => self.load_attachment(view.target.clone(), w, cx),
            "copy" => {
                if let Content::Text(text) = &view.sample.read(cx).content {
                    let text = text.to_string();
                    crate::clipboard::write(text, cx);
                    if let Some(view) = &mut self.conversation.attachment {
                        view.copied = true;
                    }
                    self.changed(cx);
                }
            }
            _ => {
                let picture = view.picture.clone();
                picture.update(cx, |picture, cx| picture.key(key, w, cx));
            }
        }
    }

    fn attachment_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut ViewCx) -> bool {
        let Some(view) = &self.conversation.attachment else {
            return false;
        };
        let mods = &event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();
        if !mods.platform && !mods.control && !mods.alt {
            if matches!(key, "enter" | "space")
                && view.focus.contains_focused(w, cx)
                && !view.focus.is_focused(w)
            {
                return true;
            }
            self.attachment_command(key, w, cx);
        } else if (mods.platform || mods.control) && key == "c" {
            self.attachment_command("copy", w, cx);
        } else if (mods.platform || mods.control) && key == "w" {
            self.attachment_command("escape", w, cx);
        }
        cx.stop_propagation();
        w.prevent_default();
        true
    }
}
impl Desktop {
    pub(in crate::desktop) fn inspect_attachment(
        &mut self,
        key: TabId,
        session: &str,
        item: &str,
        file: &MessageAttachment,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if session.is_empty() || item.is_empty() || file.id.is_empty() {
            return;
        }
        let waits = self
            .summary(key, cx)
            .is_some_and(|row| queued(row, item, file));
        let target = Target {
            session: session.into(),
            item: item.into(),
            place: if waits { Place::Queue } else { Place::Message },
            file: file.clone(),
        };
        self.show_attachment(key, target, w, cx);
    }

    pub(in crate::desktop) fn inspect_draft_attachment(
        &mut self,
        key: TabId,
        file: &MessageAttachment,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let session = self.tab(key, cx).and_then(|tab| tab.session.clone());
        let target = Target {
            session: session.unwrap_or_default(),
            item: String::new(),
            place: Place::Draft,
            file: file.clone(),
        };
        self.show_attachment(key, target, w, cx);
    }

    fn show_attachment(&mut self, key: TabId, target: Target, w: &mut Window, cx: &mut Cx) {
        let readable = |this: &Self, cx: &App| {
            this.tab(key, cx).is_some_and(|tab| match target.place {
                Place::Draft => tab.local_draft_file(&target.file.id, cx),
                Place::Message => tab.saved_attachment_session(&target.session, cx),
                Place::Queue => tab.local_attachment_session(&target.session, cx),
            })
        };
        if w.visibility() != WindowVisibility::Visible || !readable(self, cx) || !self.dismiss(cx) {
            return;
        }
        if !self.active_conversation(key, cx) {
            let parent = self
                .state(cx)
                .visible_tabs(&self.tabs)
                .find(|k| *k == key || self.side_of(*k, cx) == Some(key));
            if let Some(parent) = parent {
                self.activate(parent, w, cx);
            }
        }
        if !self.active_conversation(key, cx) || !readable(self, cx) {
            return;
        }
        self.pages.update(cx, |pages, _| pages.cover());
        self.suggestions.update(cx, |v, cx| v.hide(cx));
        self.escape = None;
        self.tabs[&key].update(cx, |tab, cx| tab.load_attachment(target, w, cx));
    }

    fn viewing(&self, cx: &App) -> Option<&Entity<Conversation>> {
        let active = self.state(cx).active;
        [Some(active), self.side_of(active, cx)]
            .into_iter()
            .flatten()
            .filter_map(|key| self.tabs.get(&key))
            .find(|view| view.read(cx).conversation.attachment.is_some())
    }

    pub(in crate::desktop) fn attachment_open(&self, cx: &App) -> bool {
        self.viewing(cx).is_some()
    }

    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn attachment_content(&self, cx: &App) -> Option<&'static str> {
        let view = self.viewing(cx)?.read(cx);
        let view = view.conversation.attachment.as_ref()?;
        Some(match &view.sample.read(cx).content {
            Content::Loading => "loading",
            Content::Picture(..) => "image",
            Content::Text(_) => "text",
            Content::Empty => "empty",
            Content::Failed => "failed",
        })
    }

    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn driver_saved_image(&self, cx: &App, state: &mut serde_json::Value) {
        let Some(tab) = self.viewing(cx).map(|view| view.read(cx)) else {
            return;
        };
        let Some(view) = &tab.conversation.attachment else {
            return;
        };
        let Some(item) = tab
            .control()
            .and_then(|c| c.latest_turn.as_ref())
            .and_then(|t| t.user_message.as_ref())
        else {
            return;
        };
        let target = &view.target;
        if !tab.current_attachment(view, cx)
            || item.id != target.item
            || item.session_id != target.session
            || target.file.name != "Chart.png"
            || !item
                .attachments
                .as_ref()
                .is_some_and(|files| files.contains(&target.file))
        {
            return;
        }
        state["saved_image_id"] = serde_json::json!(target.file.id);
        // Sample inside the first bar of the driver's 240 × 120 chart, from the decoded BGRA frame.
        if let Content::Picture(image, _) = &view.sample.read(cx).content
            && let Some(frame) = image.as_bytes(0).filter(|b| b.len() == 240 * 120 * 4)
        {
            let at = (100 * 240 + 1) * 4;
            state["saved_image_bgr"] = serde_json::json!(&frame[at..at + 3]);
        }
    }

    pub(in crate::desktop) fn sync_attachments(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.tabs.values().any(|view| {
            let tab = view.read(cx);
            tab.conversation.attachment.as_ref().is_some_and(|view| {
                w.visibility() != WindowVisibility::Visible || !tab.current_attachment(view, cx)
            })
        }) {
            self.dismiss_attachment(cx);
        }
    }

    pub(in crate::desktop) fn dismiss_attachment(&mut self, cx: &mut Cx) -> bool {
        let mut closed = false;
        for view in self.tabs.values() {
            let mut tab = view.as_mut(cx);
            closed |= tab.conversation.attachment.take().is_some();
        }
        if closed {
            cx.notify();
        }
        closed
    }

    pub(in crate::desktop) fn attachment_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Cx,
    ) -> bool {
        self.viewing(cx)
            .cloned()
            .is_some_and(|view| view.update(cx, |tab, cx| tab.attachment_key(event, w, cx)))
    }

    pub(in crate::desktop) fn attachment_overlay(
        &self,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Option<AnyElement> {
        let view = self.viewing(cx)?.clone();
        view.update(cx, |tab, cx| tab.attachment_overlay(w, cx))
    }
}
