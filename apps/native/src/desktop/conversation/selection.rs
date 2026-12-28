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
    fn current(&self, desktop: &Desktop, key: TabId) -> bool {
        let Some(tab) = desktop.tabs.get(&key) else {
            return false;
        };
        let Some(summary) = desktop.summary(key) else {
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

pub(super) struct Passage {
    source: Source,
    node: String,
    text: String,
    token: String,
    editor: Option<Editor>,
}

#[derive(Clone)]
enum Choice {
    Edit,
    Save,
    Main,
    Side(Option<String>),
    Cancel,
}

impl Desktop {
    fn passage_ready(&self, key: TabId) -> bool {
        self.active_conversation(key)
            && self.online
            && !self.closing()
            && !self.covered()
            && self.popover.is_none()
            && self.checkout.is_none()
    }

    pub(super) fn passage_handler(
        &self,
        key: TabId,
        item: &HistoryItem,
        cx: &Cx,
    ) -> Option<message::selection::Handler> {
        if !item.completed
            || !item.text.complete
            || item.child_item_id.is_some()
            || self.tabs[&key].session.as_ref() != Some(&item.session_id)
        {
            return None;
        }
        let source = Source {
            session: item.session_id.clone(),
            parent: self.summary(key)?.side_chat_parent_id.clone(),
            generation: self.tabs[&key].generation,
            item: item.id.clone(),
            turn: item.turn_id.clone(),
            revision: item.text.text_ref.clone(),
        };
        let weak = cx.weak_entity();
        Some(std::rc::Rc::new(move |node, text, _, cx| {
            let _ = weak.update(cx, |this, cx| {
                if !this.passage_ready(key) || !source.current(this, key) {
                    return;
                }
                let slot = &mut this.tabs.get_mut(&key).unwrap().conversation.passage;
                if slot.as_ref().is_some_and(|s| s.editor.is_some()) {
                    return;
                }
                if let Some(text) = text.map(str::trim).filter(|s| !s.is_empty()) {
                    if text.encode_utf16().take(32001).count() > 32000 {
                        *slot = None;
                        this.notice = Some("Select a passage of up to 32,000 characters.".into());
                    } else {
                        *slot = Some(Passage {
                            source: source.clone(),
                            node: node.into(),
                            text: text.into(),
                            token: id(),
                            editor: None,
                        });
                    }
                } else if slot
                    .as_ref()
                    .is_some_and(|s| s.source == source && s.node == node)
                {
                    *slot = None;
                } else {
                    return;
                }
                cx.notify();
            });
        }))
    }

    pub(in crate::desktop) fn clear_selection_bar(&mut self, key: TabId, cx: &mut Cx) {
        if let Some(tab) = self.tabs.get_mut(&key)
            && tab
                .conversation
                .passage
                .as_ref()
                .is_some_and(|s| s.editor.is_none())
        {
            tab.conversation.passage = None;
            cx.notify();
        }
    }

    pub(in crate::desktop) fn allow_passage_close(&mut self, key: TabId, cx: &mut Cx) -> bool {
        if self
            .tabs
            .get(&key)
            .and_then(|t| t.conversation.passage.as_ref())
            .and_then(|s| s.editor.as_ref())
            .is_some_and(|e| !e.input.read(cx).value().is_empty())
        {
            let title = self
                .summary(key)
                .map_or("this session", |s| s.title.as_str());
            self.notice = Some(format!(
                "Add the quote to the draft in {title} or cancel it before closing."
            ));
            cx.notify();
            return false;
        }
        true
    }

    pub(in crate::desktop) fn escape_passage(&mut self, w: &mut Window, cx: &mut Cx) -> bool {
        let Some(s) = self
            .tabs
            .get(&self.active)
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
                .get_mut(&self.active)
                .unwrap()
                .conversation
                .passage = None;
            self.focus_editor(w, cx);
            cx.notify();
        }
        true
    }

    pub(super) fn passage_bar(&self, key: TabId, cx: &Cx) -> Option<Div> {
        if !self.active_conversation(key) {
            return None;
        }
        let s = self.tabs.get(&key)?.conversation.passage.as_ref()?;
        let current = s.source.current(self, key);
        if !current && s.editor.is_none() {
            return None;
        }
        let p = transcript(self.palette);
        let control = |label: &'static str, choice: Choice| {
            let token = s.token.clone();
            button(
                format!("passage-{key}-{label}"),
                label,
                p,
                cx,
                move |this, w, cx| this.choose_passage(key, &token, choice.clone(), w, cx),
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
            bar = bar.child(
                div()
                    .w_full()
                    .on_action(|_: &gpui_component::input::Enter, _, cx| cx.stop_propagation())
                    .child(Textarea::new(&edit.input).aria_label("Quote comment")),
            );
            if current {
                actions = actions.child(control("Add to draft", Choice::Save));
            } else {
                actions = actions.child(
                    caption("The reply changed. Copy your comment before canceling.", p)
                        .text_color(p.warning),
                );
            }
        } else if s.source.parent.is_some() {
            actions = actions.child(control("Add to main draft", Choice::Main));
        } else {
            actions = actions.child(control("Ask in chat", Choice::Edit));
            if let Some(target) = self.quote_side_target(key) {
                actions = actions.child(control("Ask in side chat", Choice::Side(target)));
            }
        }
        Some(bar.child(actions.child(control("Cancel", Choice::Cancel))))
    }

    fn choose_passage(
        &mut self,
        key: TabId,
        token: &str,
        choice: Choice,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if !self.active_conversation(key) {
            return;
        }
        let Some(s) = self
            .tabs
            .get(&key)
            .and_then(|t| t.conversation.passage.as_ref())
            .filter(|s| s.token == token)
        else {
            return;
        };
        if matches!(choice, Choice::Cancel) {
            if self.is_side(key) {
                self.clear_selection_bar(key, cx);
            } else {
                self.escape_passage(w, cx);
            }
            return;
        }
        if !self.passage_ready(key) || !s.source.current(self, key) {
            return;
        }
        let text = s.text.clone();
        let mut target = key;
        let mut comment = String::new();
        match choice {
            Choice::Edit if s.editor.is_none() && s.source.parent.is_none() => {
                let input = cx.new(|cx| {
                    TextareaState::new(w, cx)
                        .auto_grow(1, 4)
                        .submit_on_enter(true)
                        .placeholder("Add a comment")
                });
                let token = token.to_owned();
                let listen =
                    cx.subscribe_in(&input, w, move |this, _, event: &InputEvent, w, cx| {
                        if matches!(event, InputEvent::PressEnter { shift: false, .. }) {
                            this.choose_passage(key, &token, Choice::Save, w, cx);
                        }
                    });
                let s = self
                    .tabs
                    .get_mut(&key)
                    .unwrap()
                    .conversation
                    .passage
                    .as_mut()
                    .unwrap();
                s.editor = Some(Editor {
                    input: input.clone(),
                    _listen: listen,
                });
                input.update(cx, |field, cx| field.focus(w, cx));
                cx.notify();
                return;
            }
            Choice::Save if s.source.parent.is_none() => {
                let Some(editor) = &s.editor else { return };
                if editor.input.read(cx).is_composing() {
                    return;
                }
                comment = editor.input.read(cx).value().to_string();
            }
            Choice::Main | Choice::Side(_) if s.editor.is_none() => {
                let destination = match choice {
                    Choice::Main => {
                        let Some(parent) = s.source.parent.as_ref().filter(|id| {
                            self.model.session(id).is_some_and(|row| {
                                row.archive.is_none() && row.side_chat_parent_id.is_none()
                            })
                        }) else {
                            return;
                        };
                        parent.clone()
                    }
                    Choice::Side(expected)
                        if s.source.parent.is_none()
                            && self.quote_side_target(key).as_ref() == Some(&expected) =>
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
                    .find(|&&id| self.tabs[&id].session.as_ref() == Some(&destination))
                {
                    target = existing;
                } else {
                    self.open(Some(destination.clone()), true, w, cx);
                    if self
                        .tabs
                        .get(&self.active)
                        .and_then(|tab| tab.session.as_ref())
                        != Some(&destination)
                    {
                        return;
                    }
                    target = self.active;
                }
            }
            _ => return,
        }
        if let Err(err) = self.save_quote(target, &text, &comment, cx) {
            self.notice = Some(err);
        } else {
            self.tabs.get_mut(&key).unwrap().conversation.passage = None;
            self.focus_main_after_quote(target, w, cx);
        }
        cx.notify();
    }
}
