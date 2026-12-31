//! The attachment viewer never grants the composer a saved-message handle.
//! A mounted tile owns its thumbnail, while an open modal owns one full sample.
use super::*;
use bytebite_code_contracts::{MessageAttachment, MessageAttachmentKind as Kind};
use gpui::StyledImage;
use gpui_component::tooltip::Tooltip;
mod content;
mod viewer;
use content::{Content, Request, Sample};
mod tile;

#[derive(Clone, PartialEq, Eq)]
struct Target {
    session: String,
    item: String,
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
    picture: viewer::Picture,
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
    if current.file.kind != Kind::Image || history.control.session_id != current.session {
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
            if item.session_id != current.session
                || item.turn_id != turn.id
                || item.kind != ItemKind::UserMessage
                || item.child_item_id.is_some()
            {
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
        file: file.clone(),
    })
}

impl Conversation {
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
        let local = item.kind == ItemKind::UserMessage
            && item.child_item_id.is_none()
            && self.local_attachment_session(&item.session_id, cx)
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
        if session.is_empty()
            || item.is_empty()
            || file.id.is_empty()
            || w.visibility() != WindowVisibility::Visible
            || !self
                .tab(key, cx)
                .is_some_and(|t| t.local_attachment_session(session, cx))
            || !self.dismiss(cx)
        {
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
        if !self.active_conversation(key, cx)
            || !self
                .tab(key, cx)
                .is_some_and(|t| t.local_attachment_session(session, cx))
        {
            return;
        }
        self.pages.update(cx, |pages, _| pages.cover());
        self.suggestions.update(cx, |v, cx| v.hide(cx));
        self.escape = None;
        let target = Target {
            session: session.into(),
            item: item.into(),
            file: file.clone(),
        };
        self.load_attachment(key, target, w, cx);
    }

    fn load_attachment(&mut self, key: TabId, target: Target, w: &mut Window, cx: &mut Cx) {
        let Some(view) = self.tabs.get(&key) else {
            return;
        };
        let (previous, focus) = match view.update(cx, |tab, _| tab.conversation.attachment.take()) {
            Some(view) => (view.previous, view.focus),
            None => (w.focused(cx), cx.focus_handle()),
        };
        let engine = self.host.workspace.clone();
        let sample = cx.new(|cx| {
            let mut sample = Sample::empty(w, cx);
            sample.mount(engine, Request::Viewer(target.clone()), w, cx);
            sample
        });
        let observe = cx.observe(&sample, |_, _, cx| cx.notify());
        focus.focus(w, cx);
        view.update(cx, |tab, cx| {
            tab.conversation.attachment = Some(Viewer {
                epoch: self.model.read(cx).snapshot.epoch.clone(),
                generation: tab.generation,
                target,
                sample,
                _observe: observe,
                focus,
                previous,
                picture: Default::default(),
                copied: false,
            });
        });

        cx.notify();
    }

    fn viewing<'a>(&self, cx: &'a App) -> Option<(TabId, &'a Viewer)> {
        let main = self.tab(self.state(cx).active, cx)?;
        if let Some(view) = main.conversation.attachment.as_ref() {
            return Some((self.state(cx).active, view));
        }
        let side = self.side_of(self.state(cx).active, cx)?;
        Some((side, self.tab(side, cx)?.conversation.attachment.as_ref()?))
    }

    pub(in crate::desktop) fn attachment_open(&self, cx: &App) -> bool {
        self.viewing(cx).is_some()
    }

    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn attachment_content(&self, cx: &App) -> Option<&'static str> {
        let (_, v) = self.viewing(cx)?;
        Some(match &v.sample.read(cx).content {
            Content::Loading => "loading",
            Content::Picture(..) => "image",
            Content::Text(_) => "text",
            Content::Empty => "empty",
            Content::Failed => "failed",
        })
    }

    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn driver_saved_image(&self, cx: &App, state: &mut serde_json::Value) {
        let Some((key, view)) = self.viewing(cx) else {
            return;
        };
        let Some(item) = self
            .tab(key, cx)
            .and_then(|t| t.control())
            .and_then(|c| c.latest_turn.as_ref())
            .and_then(|t| t.user_message.as_ref())
        else {
            return;
        };
        let target = &view.target;
        if !self.current_attachment(key, view, cx)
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

    fn current_attachment(&self, key: TabId, view: &Viewer, cx: &App) -> bool {
        self.state(cx).popover.is_none()
            && self.active_conversation(key, cx)
            && self.model.read(cx).snapshot.epoch == view.epoch
            && self
                .tab(key, cx)
                .is_some_and(|tab| tab.generation == view.generation)
            && self
                .tab(key, cx)
                .is_some_and(|t| t.local_attachment_session(&view.target.session, cx))
    }

    pub(in crate::desktop) fn sync_attachments(&mut self, w: &mut Window, cx: &mut Cx) {
        if self
            .tabs
            .iter()
            .map(|(key, view)| (key, view.read(cx)))
            .any(|(&key, tab)| {
                tab.conversation.attachment.as_ref().is_some_and(|view| {
                    w.visibility() != WindowVisibility::Visible
                        || !self.current_attachment(key, view, cx)
                })
            })
        {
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

    fn attachment_command(&mut self, key: &str, w: &mut Window, cx: &mut Cx) {
        let Some((tab, view)) = self.viewing(cx) else {
            return;
        };
        if !self.current_attachment(tab, view, cx) || w.visibility() != WindowVisibility::Visible {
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
                    self.focus_editor(w, cx)
                }
            }
            "left" | "right" => {
                if let Some(next) = self.tabs[&tab]
                    .read(cx)
                    .history
                    .as_ref()
                    .and_then(|h| adjacent(h, &view.target, key == "right"))
                {
                    self.load_attachment(tab, next, w, cx);
                }
            }
            "retry" => self.load_attachment(tab, view.target.clone(), w, cx),
            "copy" => {
                if let Content::Text(text) = &view.sample.read(cx).content {
                    crate::clipboard::write(text.to_string(), cx);
                    if let Some(view) = self.tabs[&tab].as_mut(cx).conversation.attachment.as_mut()
                    {
                        view.copied = true;
                    }
                    cx.notify();
                }
            }
            "+" | "=" | "-" | "0" => {
                let factor = match key {
                    "-" => 0.8,
                    "0" => 0.,
                    _ => 1.25,
                };
                self.adjust_picture(w, cx, |pic| pic.scale(factor));
            }
            _ => {}
        }
    }

    pub(in crate::desktop) fn attachment_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Cx,
    ) -> bool {
        let Some((_, view)) = self.viewing(cx) else {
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
