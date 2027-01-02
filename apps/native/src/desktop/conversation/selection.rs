//! A selection is scoped to one rendered block of one settled reply. A user
//! editing a comment keeps it even if a different selection is reported.
use super::*;
use bytebite_code_contracts::HistoryTextRef;
use gpui_base::{ElementExt as _, TextSelection};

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
    /// The card stays where it opened.
    at: Point<Pixels>,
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
    balloon: Option<Balloon>,
}

/// The actions beside a selected passage.
struct Balloon {
    passage: message::selection::Passage,
    bounds: Bounds<Pixels>,
    group: FocusHandle,
    first: FocusHandle,
    _watch: [Subscription; 2],
}

/// Room for the two actions side by side, so they never leave the window.
const ACTIONS_WIDTH: f32 = 296.;

/// Above the passage, or below it where the window has no room above.
fn beside(passage: Bounds<Pixels>, window: Size<Pixels>) -> Point<Pixels> {
    let top = if passage.top() < px(52.) {
        passage.bottom() + px(4.)
    } else {
        passage.top() - px(44.)
    };
    point(
        passage
            .left()
            .min(window.width - px(ACTIONS_WIDTH))
            .max(px(8.)),
        top.min(window.height - px(48.)).max(px(8.)),
    )
}

#[derive(Clone)]
pub(in crate::desktop) enum Choice {
    Edit,
    Save,
    Main,
    Side(Option<String>),
    Cancel,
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
        Some(std::rc::Rc::new(move |node, passage, w, cx| {
            let _ = weak.update(cx, |this, cx| {
                if !this.passage_ready(cx) || this.controls.read_only || !source.current(this, cx) {
                    return;
                }
                let slot = &this.conversation.passage;
                if slot.as_ref().is_some_and(|s| s.editor.is_some()) {
                    return;
                }
                let shown = passage.and_then(|p| Some((p.bounds(cx)?, p)));
                if let Some((bounds, passage)) = shown {
                    if !this.in_view(bounds) {
                        return;
                    }
                    let text = passage.text.clone();
                    if text.encode_utf16().take(32001).count() > 32000 {
                        this.conversation.passage = None;
                        this.services
                            .notices
                            .show("Select a passage of up to 32,000 characters.".into(), cx);
                    } else {
                        this.conversation.passage = Some(Passage {
                            source: Origin::Selection(source.clone(), node.into()),
                            text,
                            token: id(),
                            editor: None,
                            balloon: Some(Balloon::watch(passage, bounds, w, cx)),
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
    pub(in crate::desktop) fn can_leave_edits(&self, key: TabId, cx: &mut Cx) -> bool {
        self.tabs
            .get(&key)
            .is_none_or(|view| view.update(cx, |tab, cx| tab.can_leave_edits(cx)))
    }

    pub(in crate::desktop) fn allow_passage_close(&mut self, key: TabId, cx: &mut Cx) -> bool {
        self.tabs
            .get(&key)
            .is_none_or(|view| view.update(cx, |tab, cx| tab.can_leave_selection(cx)))
    }
}
impl Conversation {
    /// Nothing lies over the conversation that the passage belongs to.
    fn passage_uncovered(&self, cx: &App) -> bool {
        self.active_conversation(cx)
            && !self.state(cx).covered()
            && self.state(cx).popover.is_none()
            && !self.state(cx).checkout
            && !self.pages.read(cx).is_expanded()
    }

    fn passage_ready(&self, cx: &App) -> bool {
        self.passage_uncovered(cx) && self.services.submissions.read(cx).online && !self.closing(cx)
    }

    /// The passage a click named, if its source still allows the choice.
    fn ready_passage(&self, token: &str, cx: &App) -> Option<&Passage> {
        let passage = self.conversation.passage.as_ref()?;
        (passage.token == token
            && self.passage_ready(cx)
            && passage.source.current(self, cx)
            && (matches!(&passage.source, Origin::Saved(_))
                || !(self.composer_read_only(cx) || self.editing_queue())))
        .then_some(passage)
    }

    pub(in crate::desktop) fn escape_passage(&mut self, w: &mut Window, cx: &mut ViewCx) -> bool {
        let Some(s) = &self.conversation.passage else {
            return false;
        };
        let composing = |e: &Editor| e.input.read(cx).is_composing();
        if !s.editor.as_ref().is_some_and(composing) {
            self.close_passage(w, cx);
            cx.emit(Event::FocusEditor);
        }
        true
    }

    fn close_passage(&mut self, w: &mut Window, cx: &mut ViewCx) {
        self.conversation.passage = None;
        TextSelection::clear(w, cx);
        self.changed(cx);
    }

    pub(super) fn saved_comment(
        &mut self,
        saved: quote::Saved,
        edit: Option<Bounds<Pixels>>,
        w: &mut Window,
        cx: &mut ViewCx,
    ) {
        if !self.passage_ready(cx)
            || self.composer_read_only(cx)
            || self.editing_passage()
            || !saved.current(self, cx)
        {
            return;
        }
        let Some(pill) = edit else {
            match self.edit_comments(cx, |draft| saved.apply(draft, None)) {
                Ok(()) => cx.emit(Event::FocusEditor),
                Err(error) => self.services.notices.show(error, cx),
            }
            self.changed(cx);
            return;
        };
        if self.editing_queue() || self.sending.is_some() || self.uncertain {
            return;
        }
        let token = id();
        let editor = Self::comment_editor(token.clone(), saved.comment(), pill.origin, w, cx);
        self.conversation.passage = Some(Passage {
            text: saved.label().into_owned(),
            source: Origin::Saved(saved),
            token,
            editor: Some(editor),
            balloon: None,
        });
        self.changed(cx);
    }

    /// Open a focused field for the comment on one passage.
    fn comment_editor(
        token: String,
        initial: &str,
        at: Point<Pixels>,
        w: &mut Window,
        cx: &mut ViewCx,
    ) -> Editor {
        let input = cx.new(|cx| {
            TextareaState::new(w, cx)
                .auto_grow(1, 7)
                .submit_on_enter(true)
                .placeholder("Ask about this…")
                .default_value(initial.to_owned())
        });
        let listen = cx.subscribe_in(&input, w, move |this, _, event: &InputEvent, w, cx| {
            if matches!(event, InputEvent::PressEnter { shift: false, .. }) {
                this.choose_passage(&token, Choice::Save, w, cx);
            }
        });
        input.update(cx, |field, cx| field.focus(w, cx));
        Editor {
            input,
            at,
            _listen: listen,
        }
    }

    fn choose_passage(&mut self, token: &str, choice: Choice, w: &mut Window, cx: &mut ViewCx) {
        if matches!(choice, Choice::Cancel) {
            let passage = self.conversation.passage.as_ref();
            if self.active_conversation(cx) && passage.is_some_and(|s| s.token == token) {
                self.escape_passage(w, cx);
            }
            return;
        }
        let Some(s) = self.ready_passage(token, cx) else {
            return;
        };
        match (choice, &s.editor) {
            (Choice::Edit, None) if s.source.parent().is_none() => {
                let Some(balloon) = &s.balloon else { return };
                let at = beside(balloon.bounds, w.viewport_size());
                let editor = Self::comment_editor(token.to_owned(), "", at, w, cx);
                if let Some(passage) = &mut self.conversation.passage {
                    passage.editor = Some(editor);
                    passage.balloon = None;
                }
            }
            (Choice::Save, Some(editor)) if s.source.parent().is_none() => {
                let input = editor.input.read(cx);
                if input.is_composing() {
                    return;
                }
                let comment = input.value().to_string();
                let result = match &s.source {
                    Origin::Selection(..) => {
                        let text = s.text.clone();
                        self.edit_comments(cx, |draft| quote::append(draft, &text, &comment))
                    }
                    Origin::Saved(saved) => {
                        let saved = saved.clone();
                        self.edit_comments(cx, |draft| saved.apply(draft, Some(&comment)))
                    }
                };
                match result {
                    Ok(()) => {
                        self.conversation.passage = None;
                        TextSelection::clear(w, cx);
                        cx.emit(Event::CommentSaved);
                    }
                    Err(error) => self.services.notices.show(error, cx),
                }
            }
            (choice @ (Choice::Main | Choice::Side(_)), None) => {
                cx.emit(Event::Passage(token.to_owned(), choice))
            }
            _ => return,
        }
        self.changed(cx);
    }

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
    /// The comment holds words that closing it would lose.
    fn passage_changed(&self, cx: &App) -> bool {
        self.conversation.passage.as_ref().is_some_and(|s| {
            s.editor.as_ref().is_some_and(|e| {
                let original = match &s.source {
                    Origin::Selection(..) => "",
                    Origin::Saved(saved) => saved.comment(),
                };
                e.input.read(cx).value().as_ref() != original || e.input.read(cx).is_composing()
            })
        })
    }

    pub(super) fn can_leave_selection(&self, cx: &mut ViewCx) -> bool {
        if self.passage_changed(cx) {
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
impl Balloon {
    fn watch(
        passage: message::selection::Passage,
        bounds: Bounds<Pixels>,
        w: &mut Window,
        cx: &mut ViewCx,
    ) -> Self {
        let group = cx.focus_handle();
        let weak = cx.weak_entity();
        let owner = w.window_handle();
        // Ahead of what the focused control does with the same keys.
        let keys = cx.intercept_keystrokes(move |event, w, cx| {
            if w.window_handle() == owner {
                let _ = weak.update(cx, |this, cx| this.balloon_key(event, w, cx));
            }
        });
        let left = cx.on_focus_out(&group, w, |this, _, _, cx| this.dismiss_selection(cx));
        Self {
            passage,
            bounds,
            group,
            first: cx.focus_handle(),
            _watch: [keys, left],
        }
    }
}

impl Conversation {
    fn in_view(&self, passage: Bounds<Pixels>) -> bool {
        let view = self.list.viewport_bounds();
        passage.bottom() >= view.top() && passage.top() <= view.bottom()
    }

    /// The balloon, while its source still allows what it offers.
    fn balloon(&self, cx: &App) -> Option<(&Passage, &Balloon)> {
        let passage = self.conversation.passage.as_ref()?;
        let balloon = passage.balloon.as_ref()?;
        self.ready_passage(&passage.token, cx)?;
        Some((passage, balloon))
    }

    #[cfg(all(test, feature = "driver", target_os = "macos"))]
    pub(super) fn shown_passage(&self, cx: &App) -> Option<(&str, Bounds<Pixels>)> {
        let (passage, balloon) = self.balloon(cx)?;
        Some((&passage.text, balloon.bounds))
    }

    fn balloon_key(&mut self, event: &KeystrokeEvent, w: &mut Window, cx: &mut ViewCx) {
        let Some((_, balloon)) = self.balloon(cx) else {
            return;
        };
        if event.keystroke.modifiers.modified() || chrome::composing(w, cx) {
            return;
        }
        let inside = balloon.group.contains_focused(w, cx);
        match event.keystroke.key.as_str() {
            "escape" => {
                self.dismiss_selection(cx);
                if inside {
                    cx.emit(Event::FocusEditor);
                }
            }
            "tab" if !inside => balloon.first.clone().focus(w, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// The balloon follows its passage, and goes when that leaves the view.
    fn follow_passage(&mut self, view: EntityId, cx: &mut ViewCx) {
        let Some(balloon) = self
            .conversation
            .passage
            .as_mut()
            .and_then(|passage| passage.balloon.as_mut())
        else {
            return;
        };
        let bounds = balloon.passage.bounds(cx);
        if let Some(bounds) = bounds {
            balloon.bounds = bounds;
        }
        if bounds.is_some_and(|bounds| self.in_view(bounds)) {
            App::notify(cx, view);
        } else {
            self.dismiss_selection(cx);
        }
    }

    /// The balloon or the comment card, over everything else in the window.
    fn passage_view(&self, w: &Window, cx: &mut ViewCx) -> Option<AnyElement> {
        if let Some((passage, balloon)) = self.balloon(cx) {
            return Some(self.balloon_view(passage, balloon, w, cx));
        }
        let passage = self.conversation.passage.as_ref()?;
        let editor = passage.editor.as_ref()?;
        self.passage_uncovered(cx)
            .then(|| self.comment_card(passage, editor, cx))
    }

    fn balloon_view(
        &self,
        passage: &Passage,
        balloon: &Balloon,
        w: &Window,
        cx: &ViewCx,
    ) -> AnyElement {
        let p = Palette::current(cx);
        let at = beside(balloon.bounds, w.viewport_size());
        let control = |label: &'static str, glyph: &'static str, choice: Choice| {
            let token = passage.token.clone();
            action(
                format!("passage-{}-{label}", self.key),
                label,
                p,
                cx,
                move |this, w, cx| this.choose_passage(&token, choice.clone(), w, cx),
            )
            .px(px(8.))
            .text_size(px(p.ui_size))
            .font_weight(FontWeight::MEDIUM)
            .child(mark(glyph, 16., p.foreground))
            .child(label)
        };
        let mut actions = row()
            .id("passage-actions")
            .role(Role::Group)
            .aria_label("Selected passage")
            .track_focus(&balloon.group)
            .absolute()
            .left(at.x)
            .top(at.y)
            .occlude()
            .gap(px(4.))
            .p(px(4.))
            .rounded(px(12.))
            .border_1()
            .border_color(p.border)
            .bg(p.popover)
            .text_color(p.foreground)
            .shadow(p.floating_shadow())
            .keep_text_selection("passage-actions")
            .on_mouse_down(MouseButton::Left, |_, w, cx| {
                w.prevent_default();
                cx.stop_propagation()
            })
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.dismiss_selection(cx)));
        if passage.source.parent().is_some() {
            actions = actions.child(
                control("Add to main draft", "followup", Choice::Main).track_focus(&balloon.first),
            );
        } else {
            actions = actions.child(
                control("Ask in chat", "followup", Choice::Edit).track_focus(&balloon.first),
            );
            if let Some(target) = self.controls.side.clone() {
                actions = actions.child(control("Ask in side chat", "chats", Choice::Side(target)));
            }
        }
        if balloon.passage.moves() {
            let weak = cx.weak_entity();
            let found = balloon.passage.clone();
            let drawn = balloon.bounds;
            // Painted after the transcript, so the passage is where it is now.
            actions = actions.child(
                canvas(
                    |_, _, _| (),
                    move |_, _, w, cx| {
                        if found.bounds(cx) == Some(drawn) {
                            return;
                        }
                        let view = w.current_view();
                        w.defer(cx, move |_, cx| {
                            let _ = weak.update(cx, |this, cx| this.follow_passage(view, cx));
                        });
                    },
                )
                .absolute()
                .size_0(),
            );
        }
        actions.into_any_element()
    }

    /// A small composer over the passage. The card itself is the field.
    fn comment_card(&self, passage: &Passage, editor: &Editor, cx: &ViewCx) -> AnyElement {
        let p = Palette::current(cx);
        let current = passage.source.current(self, cx);
        let (adding, diff) = match &passage.source {
            Origin::Selection(..) => (true, false),
            Origin::Saved(saved) => (false, saved.is_diff()),
        };
        let choose = |choice: Choice| {
            let token = passage.token.clone();
            move |this: &mut Self, w: &mut Window, cx: &mut ViewCx| {
                this.choose_passage(&token, choice.clone(), w, cx)
            }
        };
        let quote = div()
            .id("passage-quote")
            .flex_1()
            .min_w_0()
            .py(px(2.))
            .text_size(px((p.ui_size - 2.).max(10.)))
            .text_color(p.muted)
            .map(|quote| {
                if adding {
                    quote.line_clamp(2)
                } else {
                    quote.max_h(px(112.)).overflow_y_scroll()
                }
            })
            .child(passage.text.clone());
        let (save, glyph) = if adding {
            ("Add to draft", "plus")
        } else {
            ("Save changes", "check")
        };
        let label = if diff {
            format!("Draft comment on {}", passage.text)
        } else {
            "Quote comment".to_owned()
        };
        let field = row()
            .items_end()
            .gap(px(4.))
            .pl(px(4.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .on_action(|_: &gpui_component::input::Enter, _, cx| cx.stop_propagation())
                    .child(
                        composer::field_text(&editor.input, p, cx)
                            .text_size(px(p.ui_size))
                            .line_height(px(p.ui_size * 20. / 14.))
                            .aria_label(label),
                    ),
            )
            .when(current, |field| {
                field.child(
                    composer::round_button(
                        format!("passage-save-{}", self.key),
                        save,
                        glyph,
                        true,
                        p,
                        cx,
                        choose(Choice::Save),
                    )
                    .size(px(28.))
                    .tooltip(move |w, cx| {
                        bytebite_code_native::tooltip::Tooltip::new(save).build(w, cx)
                    }),
                )
            });
        let card = column()
            .id("passage-comment")
            .role(Role::Dialog)
            .aria_label(if adding { "Ask in chat" } else { "Edit quote" })
            .tab_group()
            .occlude()
            .w(px(320.))
            .gap(px(4.))
            .p(px(8.))
            .rounded(px(12.))
            .border_1()
            .border_color(p.border)
            .bg(p.popover)
            .text_color(p.foreground)
            .shadow(p.floating_shadow())
            .keep_text_selection("passage-comment")
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(|this, _, w, cx| {
                // What was pressed takes the keyboard, not the composer.
                if !this.passage_changed(cx) {
                    this.close_passage(w, cx);
                }
            }))
            .child(
                row()
                    .items_start()
                    .gap(px(8.))
                    .pl(px(4.))
                    .child(quote)
                    .child(
                        icon(
                            format!("passage-cancel-{}", self.key),
                            "Cancel",
                            "x",
                            p,
                            cx,
                            choose(Choice::Cancel),
                        )
                        .size(px(20.)),
                    ),
            )
            .child(field)
            .when(!current, |card| {
                card.child(
                    caption("The target changed. Copy your comment before canceling.", p)
                        .text_color(p.warning),
                )
            });
        anchored()
            .anchor(Anchor::BottomLeft)
            .position(editor.at - point(px(0.), px(4.)))
            .snap_to_window_with_margin(px(8.))
            .child(card)
            .into_any_element()
    }
}

impl Desktop {
    pub(in crate::desktop) fn passage_overlay(
        &self,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Option<AnyElement> {
        let active = self.state(cx).active;
        let shown = [Some(active), self.side_of(active, cx)];
        shown.into_iter().flatten().find_map(|key| {
            let view = self.tabs.get(&key)?;
            view.update(cx, |tab, cx| tab.passage_view(w, cx))
        })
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
}

impl Desktop {
    /// Add a passage to another conversation: the main draft or the Side chat.
    pub(super) fn quote_passage(
        &mut self,
        key: TabId,
        token: &str,
        choice: &Choice,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(s) = self.tab(key, cx).and_then(|t| t.ready_passage(token, cx)) else {
            return;
        };
        let text = s.text.clone();
        let parent = s.source.parent().cloned();
        let destination = match choice {
            Choice::Main => parent.filter(|id| {
                self.model
                    .read(cx)
                    .session(id)
                    .is_some_and(|row| row.archive.is_none() && row.side_chat_parent_id.is_none())
            }),
            Choice::Side(expected) => {
                if parent.is_none()
                    && self.quote_side_target(key, cx).as_ref() == Some(expected)
                    && self.start_side_quote(key, &text, w, cx)
                {
                    self.clear_selection_bar(key, cx);
                    TextSelection::clear(w, cx);
                }
                return;
            }
            _ => return,
        };
        let Some(destination) = destination else {
            return;
        };
        let find = |this: &Self, cx: &App| {
            let mut tabs = this.tabs.iter();
            tabs.find_map(|(key, tab)| {
                (tab.read(cx).session.as_ref() == Some(&destination)).then_some(*key)
            })
        };
        let target = find(self, cx).or_else(|| {
            self.open(Some(destination.clone()), true, w, cx);
            find(self, cx).filter(|key| self.state(cx).active == *key)
        });
        let Some(target) = target else {
            return;
        };
        match self.tabs[&target].update(cx, |tab, cx| tab.save_quote(&text, "", cx)) {
            Ok(()) => {
                self.clear_selection_bar(key, cx);
                TextSelection::clear(w, cx);
                self.focus_main_after_quote(target, w, cx);
            }
            Err(error) => self.notices.show(error, cx),
        }
        cx.notify();
    }
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod window {
    use super::*;
    use crate::desktop::test_window::on_a_window;
    // The gpui glob otherwise shadows the standard test attribute.
    use ::core::prelude::v1::test;

    fn comment(tab: &mut Conversation, initial: &str, window: &mut Window, cx: &mut ViewCx) {
        let source = Source {
            session: "one".into(),
            parent: None,
            generation: tab.generation,
            turn: "turn".into(),
            item: "reply".into(),
            revision: HistoryTextRef {
                id: "field".into(),
                revision: "1".into(),
            },
        };
        let at = point(px(500.), px(500.));
        tab.conversation.passage = Some(Passage {
            source: Origin::Selection(source, "node".into()),
            text: "A reply.".into(),
            token: "token".into(),
            editor: Some(Conversation::comment_editor(
                "token".into(),
                initial,
                at,
                window,
                cx,
            )),
            balloon: None,
        });
        tab.changed(cx);
    }

    #[test]
    fn a_jump_cannot_replace_the_source_of_an_unsaved_comment() {
        let name = "desktop::conversation::selection::window::a_jump_cannot_replace_the_source_of_an_unsaved_comment";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            shown.act(|this, window, cx| {
                let active = this.state(cx).active;
                this.tabs[&active].update(cx, |tab, cx| {
                    tab.history.as_mut().unwrap().has_newer = true;
                    comment(tab, "Keep my comment", window, cx);
                    tab.jump_latest(window, cx);
                    assert!(tab.opening.is_none());
                    assert!(tab.passage_changed(cx));
                    let editor = tab
                        .conversation
                        .passage
                        .as_ref()
                        .unwrap()
                        .editor
                        .as_ref()
                        .unwrap();
                    assert_eq!(editor.input.read(cx).value().as_ref(), "Keep my comment");
                });
            });
        });
    }

    #[test]
    fn a_press_outside_an_empty_comment_leaves_the_keyboard_to_what_was_pressed() {
        let name = "desktop::conversation::selection::window::a_press_outside_an_empty_comment_leaves_the_keyboard_to_what_was_pressed";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            shown.act(|this, window, cx| {
                let active = this.state(cx).active;
                this.tabs[&active].update(cx, |tab, cx| {
                    comment(tab, "", window, cx);
                });
            });
            let state = |shown: &mut crate::desktop::test_window::Shown| {
                let mut state = (false, false);
                shown.act(|this, window, cx| {
                    let tab = this.tabs[&this.state(cx).active].read(cx);
                    let focused = tab.input.focus_handle(cx).is_focused(window);
                    state = (tab.editing_passage(), focused);
                });
                state
            };
            assert_eq!(state(shown), (true, false));
            shown
                .window
                .update(&mut shown.cx, |_, window, cx| {
                    let press = MouseDownEvent {
                        position: point(px(600.), px(150.)),
                        click_count: 1,
                        ..Default::default()
                    };
                    window.dispatch_event(PlatformInput::MouseDown(press), cx);
                })
                .unwrap();
            shown.settle();
            assert_eq!(state(shown), (false, false));
        });
    }
}
