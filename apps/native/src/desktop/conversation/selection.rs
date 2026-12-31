//! A selection is scoped to one rendered block of one settled reply. A user
//! editing a comment keeps it even if a different selection is reported.
use super::*;
use bytebite_code_contracts::HistoryTextRef;
use gpui_base::ElementExt as _;

#[derive(Clone, PartialEq, Eq)]
struct Source {
    session: String,
    parent: Option<String>,
    generation: u64,
    turn: String,
    item: String,
    revision: HistoryTextRef,
}

impl Source {
    fn current(&self, tab: &Conversation, cx: &App) -> bool {
        let Some(summary) = tab.summary(cx) else {
            return false;
        };
        if tab.generation != self.generation
            || tab.opening.is_some()
            || tab.session.as_ref() != Some(&self.session)
            || summary.id != self.session
            || summary.side_chat_parent_id != self.parent
            || summary.side_chat_expires_at_ms.is_some()
            || summary.archive.is_some()
        {
            return false;
        }
        let Some(h) = tab
            .history
            .as_ref()
            .filter(|h| h.control.session_id == self.session)
        else {
            return false;
        };
        let Some(turn) = h.turns.iter().find(|turn| turn.id == self.turn) else {
            return false;
        };
        answer(
            turn,
            h.items
                .get(&self.turn)
                .map(Vec::as_slice)
                .unwrap_or_default(),
        )
        .is_some_and(|r| {
            r.id == self.item
                && r.turn_id == self.turn
                && r.session_id == self.session
                && r.completed
                && r.kind == ItemKind::AssistantMessage
                && r.child_item_id.is_none()
                && r.text.complete
                && r.text.text_ref == self.revision
        })
    }
}

struct Editor {
    input: Entity<TextareaState>,
    _listen: Subscription,
}

enum Origin {
    Selection(Source, String),
    Saved(quote::Saved),
}

impl Origin {
    fn current(&self, tab: &Conversation, cx: &App) -> bool {
        match self {
            Self::Selection(source, _) => source.current(tab, cx),
            Self::Saved(saved) => {
                saved.current(tab, cx)
                    && !tab.services.model.read(cx).storage_unavailable()
                    && tab.continuation_block(cx).is_none()
            }
        }
    }

    fn parent(&self) -> Option<&String> {
        match self {
            Self::Selection(source, _) => source.parent.as_ref(),
            Self::Saved(_) => None,
        }
    }
}

pub(super) struct Passage {
    source: Origin,
    text: String,
    token: String,
    editor: Option<Editor>,
}

#[derive(Clone)]
pub(in crate::desktop) enum Choice {
    Edit,
    Save,
    Main,
    Side(Option<String>),
    Cancel,
}

impl Desktop {
    fn passage_ready(&self, key: TabId, cx: &App) -> bool {
        self.active_conversation(key, cx)
            && self.submissions.read(cx).online
            && !self.closing()
            && !self.state(cx).covered()
            && self.state(cx).popover.is_none()
            && !self.state(cx).checkout
    }
}
impl Conversation {
    pub(super) fn passage_handler(
        &self,
        item: &HistoryItem,
        cx: &ViewCx,
    ) -> Option<message::selection::Handler> {
        if self.controls.read_only
            || !item.completed
            || !item.text.complete
            || item.child_item_id.is_some()
            || self.session.as_ref() != Some(&item.session_id)
        {
            return None;
        }
        let source = Source {
            session: item.session_id.clone(),
            parent: self.summary(cx)?.side_chat_parent_id.clone(),
            generation: self.generation,
            item: item.id.clone(),
            turn: item.turn_id.clone(),
            revision: item.text.text_ref.clone(),
        };
        let weak = cx.weak_entity();
        Some(std::rc::Rc::new(move |node, text, _, cx| {
            let _ = weak.update(cx, |this, cx| {
                if !this.active_conversation(cx)
                    || !this.services.submissions.read(cx).online
                    || this.closing(cx)
                    || this.state(cx).covered()
                    || this.state(cx).popover.is_some()
                    || this.state(cx).checkout
                    || this.controls.read_only
                    || !source.current(this, cx)
                {
                    return;
                }
                let slot = &this.conversation.passage;
                if slot.as_ref().is_some_and(|s| s.editor.is_some()) {
                    return;
                }
                if let Some(text) = text.map(str::trim).filter(|s| !s.is_empty()) {
                    if text.encode_utf16().take(32001).count() > 32000 {
                        this.conversation.passage = None;
                        this.services
                            .notices
                            .show("Select a passage of up to 32,000 characters.".into(), cx);
                    } else {
                        this.conversation.passage = Some(Passage {
                            source: Origin::Selection(source.clone(), node.into()),
                            text: text.into(),
                            token: id(),
                            editor: None,
                        });
                    }
                } else if slot.as_ref().is_some_and(|s| {
                    matches!(&s.source,
                        Origin::Selection(reply, id) if reply == &source && id == node)
                }) {
                    this.conversation.passage = None;
                } else {
                    return;
                }
                cx.emit(Event::Changed);
                cx.notify();
            });
        }))
    }
}
impl Desktop {
    pub(in crate::desktop) fn clear_selection_bar(&mut self, key: TabId, cx: &mut Cx) {
        if let Some(view) = self.tabs.get(&key) {
            view.update(cx, |tab, cx| tab.dismiss_selection(cx));
        }
    }
    pub(in crate::desktop) fn allow_passage_close(&mut self, key: TabId, cx: &mut Cx) -> bool {
        self.tabs
            .get(&key)
            .is_none_or(|view| view.update(cx, |tab, cx| tab.can_leave_selection(cx)))
    }
}
impl Conversation {
    pub(super) fn editing_passage(&self) -> bool {
        let passage = self.conversation.passage.as_ref();
        passage.is_some_and(|s| s.editor.is_some())
    }

    pub(in crate::desktop) fn editing_saved_comment(&self) -> bool {
        let passage = self.conversation.passage.as_ref();
        passage.is_some_and(|s| matches!(&s.source, Origin::Saved(_)))
    }
}
impl Conversation {
    pub(super) fn dismiss_selection(&mut self, cx: &mut ViewCx) {
        if self
            .conversation
            .passage
            .as_ref()
            .is_some_and(|s| s.editor.is_none())
        {
            self.conversation.passage = None;
            cx.emit(Event::Changed);
        }
    }
    pub(super) fn can_leave_selection(&self, cx: &mut ViewCx) -> bool {
        if self.conversation.passage.as_ref().is_some_and(|s| {
            s.editor.as_ref().is_some_and(|e| {
                let original = match &s.source {
                    Origin::Selection(..) => "",
                    Origin::Saved(saved) => saved.comment(),
                };
                e.input.read(cx).value().as_ref() != original || e.input.read(cx).is_composing()
            })
        }) {
            let title = self
                .summary(cx)
                .map_or("this session", |s| s.title.as_str());
            self.services.notices.show(
                format!("Save or cancel your comment in {title} before closing."),
                cx,
            );
            cx.notify();
            return false;
        }
        true
    }
}
impl Desktop {
    pub(in crate::desktop) fn escape_passage(&mut self, w: &mut Window, cx: &mut Cx) -> bool {
        let Some(s) = self
            .tab(self.state(cx).active, cx)
            .and_then(|t| t.conversation.passage.as_ref())
        else {
            return false;
        };
        if !s
            .editor
            .as_ref()
            .is_some_and(|e| e.input.read(cx).is_composing())
        {
            self.tabs
                .get(&self.state(cx).active)
                .map(|view| view.as_mut(cx))
                .unwrap()
                .conversation
                .passage = None;
            self.focus_editor(w, cx);
            cx.notify();
        }
        true
    }

    pub(in crate::desktop) fn selection_controls(&self, key: TabId, cx: &mut Cx) -> Option<Div> {
        if !self.active_conversation(key, cx) {
            return None;
        }
        let s = self.tab(key, cx)?.conversation.passage.as_ref()?;
        let current = s.source.current(self.tabs[&key].read(cx), cx);
        if s.editor.is_none()
            && (!current
                || self.tab(key, cx).is_none_or(|t| t.composer_read_only(cx))
                || self.tab(key, cx).is_some_and(|t| t.editing_queue()))
        {
            return None;
        }
        let side = self.quote_side_target(key, cx);
        self.tabs[&key].update(cx, |tab, cx| tab.passage_bar(current, side, cx))
    }
}
impl Conversation {
    fn passage_bar(&self, current: bool, side: Option<Option<String>>, cx: &ViewCx) -> Option<Div> {
        let key = self.key;
        let s = self.conversation.passage.as_ref()?;
        let p = transcript(Palette::current(cx));
        let control = |label: &'static str, choice: Choice| {
            let token = s.token.clone();
            button(
                format!("passage-{key}-{label}"),
                label,
                p,
                cx,
                move |_, _, cx| cx.emit(Event::Passage(token.clone(), choice.clone())),
            )
            .on_mouse_down(MouseButton::Left, |_, w, cx| {
                w.prevent_default();
                cx.stop_propagation()
            })
        };
        let mut actions = row()
            .flex_wrap()
            .gap(px(2.))
            .keep_text_selection("passage-actions");
        let preview = s
            .text
            .chars()
            .take(180)
            .collect::<String>()
            .replace(['\n', '\r'], " ");
        let mut bar = column()
            .w_full()
            .bg(p.panel)
            .border_1()
            .border_color(p.border)
            .rounded(px(10.))
            .p(px(6.))
            .gap(px(4.))
            .child(caption(preview, p).truncate().w_full());
        if let Some(edit) = &s.editor {
            let label = match &s.source {
                Origin::Saved(saved) if saved.is_diff() => {
                    format!("Draft comment on {}", s.text)
                }
                _ => "Draft comment".to_owned(),
            };
            bar = bar.child(
                div()
                    .w_full()
                    .on_action(|_: &gpui_component::input::Enter, _, cx| cx.stop_propagation())
                    .child(Textarea::new(&edit.input).aria_label(label)),
            );
            if current {
                let label = match &s.source {
                    Origin::Selection(..) => "Add to draft",
                    Origin::Saved(_) => "Save changes",
                };
                actions = actions.child(control(label, Choice::Save));
            } else {
                actions = actions.child(
                    caption("The target changed. Copy your comment before canceling.", p)
                        .text_color(p.warning),
                );
            }
        } else if s.source.parent().is_some() {
            actions = actions.child(control("Add to main draft", Choice::Main));
        } else {
            actions = actions.child(control("Ask in chat", Choice::Edit));
            if let Some(target) = side {
                actions = actions.child(control("Ask in side chat", Choice::Side(target)));
            }
        }
        Some(bar.child(actions.child(control("Cancel", Choice::Cancel))))
    }
}
impl Desktop {
    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn driver_saved_review_bytes(
        &self,
        w: &Window,
        cx: &App,
    ) -> Option<usize> {
        let passage = self
            .tab(self.state(cx).active, cx)?
            .conversation
            .passage
            .as_ref()?;
        let Origin::Saved(saved) = &passage.source else {
            return None;
        };
        let input = &passage.editor.as_ref()?.input;
        (saved.is_diff() && input.focus_handle(cx).is_focused(w))
            .then(|| input.read(cx).value().len())
    }

    pub(super) fn saved_comment(
        &mut self,
        key: TabId,
        saved: quote::Saved,
        remove: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if !self.passage_ready(key, cx)
            || self.tab(key, cx).is_none_or(|t| t.composer_read_only(cx))
            || self.tab(key, cx).is_some_and(|t| t.editing_passage())
            || !saved.current(self.tabs[&key].read(cx), cx)
        {
            return;
        }
        if remove {
            match self.tabs[&key].update(cx, |tab, cx| {
                tab.edit_comments(cx, |draft| saved.apply(draft, None))
            }) {
                Ok(()) => self.focus_editor(w, cx),
                Err(error) => self.notices.show(error, cx),
            }
            cx.notify();
            return;
        }
        if self.tab(key, cx).is_some_and(|t| t.editing_queue())
            || self.tabs[&key].read(cx).sending.is_some()
            || self.tabs[&key].read(cx).uncertain
        {
            return;
        }
        let token = id();
        let editor = Self::comment_editor(key, token.clone(), saved.comment(), w, cx);
        let input = editor.input.clone();
        self.tabs[&key].as_mut(cx).conversation.passage = Some(Passage {
            text: saved.label().into_owned(),
            source: Origin::Saved(saved),
            token,
            editor: Some(editor),
        });
        input.update(cx, |field, cx| field.focus(w, cx));
        cx.notify();
    }

    fn comment_editor(
        key: TabId,
        token: String,
        initial: &str,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Editor {
        let input = cx.new(|cx| {
            TextareaState::new(w, cx)
                .auto_grow(1, 4)
                .submit_on_enter(true)
                .placeholder("Add a comment")
                .default_value(initial.to_owned())
        });
        let listen = cx.subscribe_in(&input, w, move |this, _, event: &InputEvent, w, cx| {
            if matches!(event, InputEvent::PressEnter { shift: false, .. }) {
                this.choose_passage(key, &token, Choice::Save, w, cx);
            }
        });
        Editor {
            input,
            _listen: listen,
        }
    }

    pub(super) fn choose_passage(
        &mut self,
        key: TabId,
        token: &str,
        choice: Choice,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if !self.active_conversation(key, cx) {
            return;
        }
        let Some(s) = self
            .tab(key, cx)
            .and_then(|t| t.conversation.passage.as_ref())
            .filter(|s| s.token == token)
        else {
            return;
        };
        if matches!(choice, Choice::Cancel) {
            if self.tab(key, cx).is_some_and(|t| t.is_side(cx)) {
                self.clear_selection_bar(key, cx);
            } else {
                self.escape_passage(w, cx);
            }
            return;
        }
        if !self.passage_ready(key, cx)
            || !s.source.current(self.tabs[&key].read(cx), cx)
            || (matches!(&s.source, Origin::Selection(..))
                && (self.tab(key, cx).is_none_or(|t| t.composer_read_only(cx))
                    || self.tab(key, cx).is_some_and(|t| t.editing_queue())))
        {
            return;
        }
        let text = s.text.clone();
        let mut target = key;
        let result = match choice {
            Choice::Edit if s.editor.is_none() && s.source.parent().is_none() => {
                let editor = Self::comment_editor(key, token.to_owned(), "", w, cx);
                let input = editor.input.clone();
                self.tabs[&key]
                    .as_mut(cx)
                    .conversation
                    .passage
                    .as_mut()
                    .unwrap()
                    .editor = Some(editor);
                input.update(cx, |field, cx| field.focus(w, cx));
                cx.notify();
                return;
            }
            Choice::Save if s.source.parent().is_none() => {
                let Some(editor) = &s.editor else { return };
                if editor.input.read(cx).is_composing() {
                    return;
                }
                let comment = editor.input.read(cx).value().to_string();
                match &s.source {
                    Origin::Selection(..) => self.tabs[&key].update(cx, |tab, cx| {
                        tab.edit_comments(cx, |draft| quote::append(draft, &text, &comment))
                    }),
                    Origin::Saved(saved) => {
                        let saved = saved.clone();
                        self.tabs[&key].update(cx, |tab, cx| {
                            tab.edit_comments(cx, |draft| saved.apply(draft, Some(&comment)))
                        })
                    }
                }
            }
            Choice::Main | Choice::Side(_) if s.editor.is_none() => {
                let destination = match choice {
                    Choice::Main => {
                        let Some(parent) = s.source.parent().filter(|id| {
                            self.model.read(cx).session(id).is_some_and(|row| {
                                row.archive.is_none() && row.side_chat_parent_id.is_none()
                            })
                        }) else {
                            return;
                        };
                        parent.clone()
                    }
                    Choice::Side(expected)
                        if s.source.parent().is_none()
                            && self.quote_side_target(key, cx).as_ref() == Some(&expected) =>
                    {
                        if self.start_side_quote(key, &text, w, cx) {
                            self.clear_selection_bar(key, cx);
                        }
                        return;
                    }
                    _ => return,
                };
                if let Some(&existing) = self
                    .tabs
                    .keys()
                    .find(|&&id| self.tabs[&id].read(cx).session.as_ref() == Some(&destination))
                {
                    target = existing;
                } else {
                    self.open(Some(destination.clone()), true, w, cx);
                    if self
                        .tab(self.state(cx).active, cx)
                        .and_then(|tab| tab.session.as_ref())
                        != Some(&destination)
                    {
                        return;
                    }
                    target = self.state(cx).active;
                }
                self.tabs[&target].update(cx, |tab, cx| tab.save_quote(&text, "", cx))
            }
            _ => return,
        };
        if let Err(err) = result {
            self.notices.show(err, cx);
        } else {
            self.tabs[&key].as_mut(cx).conversation.passage = None;
            self.focus_main_after_quote(target, w, cx);
        }
        cx.notify();
    }
}
