//! Which message text the last frame of a transcript showed. An engine
//! fragment draws a frame only when the reader can see what it changed.
use super::*;
use crate::message::Document;
use bytebite_code_contracts::ContentField;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Instant,
};

/// Message text that the tabs out of view may keep parsed together. That is
/// the last screen of the tabs a reader goes back and forth between.
const HIDDEN_BYTES: usize = 256 * 1024;

/// What is left of a step that began then, see D-61.
pub(super) fn step_left(began: Option<Instant>, cx: &App) -> Option<Duration> {
    let now = cx.background_executor().now();
    let left = message::STEP.checked_sub(now.saturating_duration_since(began?))?;
    (!left.is_zero()).then_some(left)
}

/// One field that grew in a batch of engine events.
pub(in crate::desktop) struct Arrival {
    session: String,
    item: String,
    field: ContentField,
}

impl Arrival {
    pub(in crate::desktop) fn collect(events: &[EngineEvent]) -> Vec<Self> {
        let mut arrivals = Vec::<Self>::new();
        for event in events {
            if let EngineUpdate::ContentAppended {
                session_id,
                item_id,
                field,
                ..
            } = &event.update
                && !arrivals
                    .iter()
                    .any(|a| a.item == *item_id && a.field == *field && a.session == *session_id)
            {
                arrivals.push(Self {
                    session: session_id.clone(),
                    item: item_id.clone(),
                    field: *field,
                });
            }
        }
        arrivals
    }
}

/// What one arrival asks of the transcript.
enum Effect {
    /// Nothing on screen reads this field.
    Quiet,
    /// The document of the reply draws its own text.
    Reveal(Entity<Document>),
    Draw,
}

/// A drawing of the rows that waits for its step, or for the caret.
struct Late {
    due: Instant,
    _timer: Task<()>,
}

struct Message {
    frame: u64,
    turn: String,
    document: Entity<Document>,
    // A paused reply has no observer and never asks for a frame.
    watch: Option<gpui::Subscription>,
}

struct Cards {
    frame: u64,
    turn: String,
    revision: String,
    workspace: String,
    blocks: Option<Rc<[Block]>>,
}

/// Rows out of the viewport are not drawn. Keep the last screen of a hidden
/// tab and one bounded reply to return to while reading earlier Turns.
#[derive(Default)]
pub(super) struct Shown {
    frame: u64,
    drawn_at: Option<Instant>,
    /// A message drew itself after the last frame.
    drew: Rc<Cell<bool>>,
    messages: HashMap<String, Message>,
    pub(super) live_reply: Option<gpui::EntityId>,
    cards: HashMap<String, Cards>,
    /// Items whose row reads their text or output from History directly.
    items: HashSet<String>,
    /// The last frame, on the clock that the steps follow.
    stepped: Option<Instant>,
    late: Option<Late>,
}

impl Shown {
    fn begin(&mut self, active: Option<&str>, cx: &mut App) {
        // This frame shows what one was still due for.
        self.late = None;
        let last = self.frame;
        let live_reply = self.live_reply.take();
        self.messages.retain(|_, message| {
            let document = &message.document;
            if Some(document.entity_id()) != live_reply
                || Some(message.turn.as_str()) != active
                || document.read(cx).text().len() > HIDDEN_BYTES
            {
                return message.frame == last;
            }
            // A new parse would leave the reply empty for a frame on return.
            // Keep its last layout, without waking this tab or parsing while
            // the reader is elsewhere.
            self.live_reply = live_reply;
            if message.frame != last && message.watch.take().is_some() {
                document.update(cx, |document, _| document.pause_reveal());
            }
            true
        });
        self.cards.retain(|_, cards| cards.frame == last);
        self.items.clear();
        self.frame += 1;
        self.drawn_at = Some(Instant::now());
    }

    fn mount(&mut self, id: &str, turn: &str, text: &str, cx: &mut App) -> Entity<Document> {
        let frame = self.frame;
        if let Some(message) = self.messages.get_mut(id)
            && (message.watch.is_some()
                || (message.turn == turn && text.starts_with(message.document.read(cx).text())))
        {
            if message.watch.is_none() {
                message.watch = Some(message.document.update(cx, |document, cx| {
                    document.returned(cx);
                    document.show(text, cx);
                    document.watch(self.drew.clone(), cx)
                }));
            }
            message.frame = frame;
            return message.document.clone();
        }
        let document = cx.new(|cx| Document::new(text, cx));
        let watch = document.update(cx, |document, cx| document.watch(self.drew.clone(), cx));
        self.messages.insert(
            id.to_owned(),
            Message {
                frame,
                turn: turn.to_owned(),
                document: document.clone(),
                watch: Some(watch),
            },
        );
        document
    }

    /// The document of a row that this frame may leave out. Returns whether it
    /// has the height it will keep.
    pub(super) fn keep(&mut self, id: &str, cx: &App) -> bool {
        let frame = self.frame;
        self.messages
            .get_mut(id)
            .filter(|message| message.watch.is_some())
            .is_some_and(|message| {
                message.frame = frame;
                !message.document.read(cx).is_parsing(cx)
            })
    }

    /// The same for everything that a settled Turn holds.
    pub(super) fn keep_turn(&mut self, turn: &str, cx: &App) -> bool {
        let (last, frame) = (self.frame - 1, self.frame);
        let mut ready = true;
        for message in self.messages.values_mut() {
            if message.turn == turn && message.frame >= last {
                message.frame = frame;
                ready &= !message.document.read(cx).is_parsing(cx);
            }
        }
        for cards in self.cards.values_mut() {
            if cards.turn == turn && cards.frame >= last {
                cards.frame = frame;
            }
        }
        ready
    }

    /// Whether a message drew itself since this was asked last.
    pub(super) fn take_drew(&self) -> bool {
        self.drew.take()
    }

    fn drawn(&self, id: &str) -> Option<&Entity<Document>> {
        self.messages
            .get(id)
            .filter(|message| message.frame == self.frame)
            .map(|message| &message.document)
    }

    /// Whether a row reads an item's text directly is known from its last
    /// frame, see `reads_item`.
    fn effect(&self, row: &str, item: &HistoryItem, field: ContentField) -> Effect {
        let document = self.drawn(row);
        if let Some(document) = document
            && field == ContentField::Text
            && matches!(
                item.kind,
                ItemKind::AssistantMessage | ItemKind::Plan | ItemKind::Reasoning
            )
            && item.text.complete
        {
            return Effect::Reveal(document.clone());
        }
        // Other kinds always show their text.
        let registers = matches!(item.kind, ItemKind::AssistantMessage | ItemKind::Reasoning)
            || work::tool(item);
        if !registers || document.is_some() || self.items.contains(&item.id) {
            Effect::Draw
        } else {
            Effect::Quiet
        }
    }

    fn bytes(&self, cx: &App) -> usize {
        self.messages
            .values()
            .map(|message| message.document.read(cx).text().len())
            .sum()
    }

    #[cfg(all(test, feature = "driver", target_os = "macos"))]
    pub(super) fn documents(&self) -> Vec<gpui::EntityId> {
        let mut ids: Vec<_> = self
            .messages
            .values()
            .map(|m| m.document.entity_id())
            .collect();
        ids.sort();
        ids
    }

    fn clear(&mut self) {
        self.messages.clear();
        self.live_reply = None;
        self.cards.clear();
        self.items.clear();
    }

    fn mounted(&self) -> impl Iterator<Item = &Message> {
        self.messages
            .values()
            .filter(|message| message.watch.is_some())
    }

    /// Show all text waiting in a paced reveal and drop its timer.
    fn settle(&self, cx: &mut App) {
        for message in self.mounted() {
            message
                .document
                .update(cx, |document, cx| document.show_rest(cx));
        }
    }

    /// Show what waited for a frame in the one that is due now.
    pub(super) fn release(&self, cx: &mut App) {
        for message in self.mounted() {
            message
                .document
                .update(cx, |document, cx| document.release(cx));
        }
    }

    /// Keep the transcripts that were left last, up to the limit. The others
    /// parse their text again when they return.
    fn release_oldest(hidden: &mut [&RefCell<Self>], limit: usize, cx: &App) {
        let total: usize = hidden.iter().map(|shown| shown.borrow().bytes(cx)).sum();
        if total <= limit {
            return;
        }
        hidden.sort_by_key(|shown| std::cmp::Reverse(shown.borrow().drawn_at));
        let mut held = 0;
        for shown in hidden {
            held += shown.borrow().bytes(cx);
            if held > limit {
                shown.borrow_mut().clear();
            }
        }
    }

    /// Whether every long text in a Turn has the height it will keep.
    fn measured(&self, turn: &str, cx: &App) -> bool {
        !self.messages.values().any(|message| {
            message.frame == self.frame
                && message.turn == turn
                && message.document.read(cx).is_parsing(cx)
        })
    }
}

impl Conversation {
    pub(super) fn begin_frame(&self, window: &mut Window, cx: &mut ViewCx) {
        {
            let mut shown = self.conversation.shown.borrow_mut();
            shown.begin(self.active_turn().map(|t| t.id.as_str()), cx);
            shown.stepped = Some(cx.background_executor().now());
        }
        let mut returned = false;
        window.use_keyed_state(("transcript-frames", self.key), cx, |_, _| returned = true);
        if returned {
            let shown = self.conversation.shown.borrow();
            for message in shown.mounted() {
                message
                    .document
                    .update(cx, |document, cx| document.returned(cx));
            }
        }
    }

    /// Losing activation or visibility stops paced reveals: show all text now
    /// and drop the reveal timer. Returning notifies the transcript again.
    pub(in crate::desktop) fn settle_reveals(&mut self, cx: &mut ViewCx) {
        // Returning draws the rows again.
        self.conversation.shown.borrow_mut().late = None;
        self.conversation.shown.borrow().settle(cx);
    }

    /// The next frame parses what it shows.
    pub(in crate::desktop) fn forget_documents(&self) {
        self.conversation.shown.borrow_mut().clear();
    }

    /// The parsed text of one message, or of one part of it, in this frame.
    pub(super) fn document(
        &self,
        id: &str,
        turn: &str,
        text: &str,
        cx: &mut ViewCx,
    ) -> Entity<Document> {
        self.conversation
            .shown
            .borrow_mut()
            .mount(id, turn, text, cx)
    }

    /// What a proof may claim is on screen.
    #[cfg(feature = "driver")]
    pub(super) fn revealed(&self, id: &str, text: &str, cx: &App) -> String {
        let shown = self.conversation.shown.borrow();
        shown
            .messages
            .get(id)
            .map(|message| message.document.read(cx))
            .filter(|document| document.text() == text)
            .map_or(text, |document| document.shown())
            .to_owned()
    }

    /// The parts of a settled reply that holds workspace links, or None when
    /// all of it is Markdown.
    pub(super) fn reply_cards(&self, item: &HistoryItem, workspace: &str) -> Option<Rc<[Block]>> {
        let mut shown = self.conversation.shown.borrow_mut();
        let frame = shown.frame;
        let revision = &item.text.text_ref.revision;
        if let Some(cards) = shown.cards.get_mut(&item.id)
            && cards.revision == *revision
            && cards.workspace == workspace
        {
            cards.frame = frame;
            return cards.blocks.clone();
        }
        let blocks = links::cards(&item.text.preview, workspace).map(Rc::from);
        shown.cards.insert(
            item.id.clone(),
            Cards {
                frame,
                turn: item.turn_id.clone(),
                revision: revision.clone(),
                workspace: workspace.to_owned(),
                blocks: blocks.clone(),
            },
        );
        blocks
    }

    /// This row changes with every fragment of the item.
    pub(super) fn reads_item(&self, id: &str) {
        self.conversation
            .shown
            .borrow_mut()
            .items
            .insert(id.to_owned());
    }

    /// Read by the list while it lays its rows out.
    pub(super) fn measured(&self, index: usize, cx: &App) -> bool {
        self.history
            .as_ref()
            .and_then(|history| history.turns.get(index))
            .is_none_or(|turn| self.conversation.shown.borrow().measured(&turn.id, cx))
    }

    /// Text that a row reads from History keeps the pace of a reply: one
    /// drawing for each step, and the first at once.
    fn draw_rows(&self, wait: Duration, cx: &mut ViewCx) {
        let mut shown = self.conversation.shown.borrow_mut();
        if shown.late.is_some() {
            return;
        }
        let step = step_left(shown.stepped, cx).unwrap_or_default();
        let wait = wait.max(step);
        if wait.is_zero() {
            App::notify(cx, self.body.entity_id());
            return;
        }
        shown.late = Some(Late {
            due: cx.background_executor().now() + step,
            _timer: cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, |this, cx| {
                    this.conversation.shown.borrow_mut().late = None;
                    App::notify(cx, this.body.entity_id());
                });
            }),
        });
    }

    /// The caret draws a frame now, which can show them too.
    pub(super) fn release_rows(&self, cx: &mut ViewCx) {
        let mut shown = self.conversation.shown.borrow_mut();
        let now = cx.background_executor().now();
        if shown.late.as_ref().is_some_and(|late| late.due <= now) {
            shown.late = None;
            App::notify(cx, self.body.entity_id());
        }
    }

    /// Reveals new text, once the whole batch is in History.
    fn text_arrived(&self, arrivals: &[Arrival], cx: &mut ViewCx) {
        let Some(history) = self.history.as_ref() else {
            return;
        };
        let wait = self.caret_wait(cx);
        let mut draw = false;
        for arrival in arrivals {
            if self.session.as_ref() != Some(&arrival.session) {
                continue;
            }
            let Some(item) = history.item(&arrival.item) else {
                // A subagent's text, or an item outside the loaded page.
                continue;
            };
            let row = format!("item-{}-{}", self.key, item.id);
            let effect = self
                .conversation
                .shown
                .borrow()
                .effect(&row, item, arrival.field);
            match effect {
                Effect::Quiet => {}
                Effect::Draw => draw = true,
                Effect::Reveal(document) => {
                    let text = message::Text::of(&item.text, history.text_run(item));
                    let motion = Palette::current(cx).motion;
                    let reduced = crate::theme::motion_reduced(motion, cx.reduce_motion());
                    document.update(cx, |document, cx| {
                        if reduced || item.completed {
                            document.show(text, cx)
                        } else {
                            document.reveal_within(text, wait, cx)
                        }
                    });
                }
            }
        }
        if draw {
            self.draw_rows(wait, cx);
        }
    }
}

fn transcripts_visible(window: &Window, workspace_hidden: bool) -> bool {
    window.is_visible() && !workspace_hidden
}

impl Desktop {
    pub(in crate::desktop) fn limit_hidden_documents(&self, cx: &App) {
        let shown = self.shown_tabs(cx);
        let mut hidden = Vec::new();
        for (key, view) in &self.tabs {
            let tab = view.read(cx);
            if !shown.contains(key) {
                hidden.push(&tab.conversation.shown);
            }
        }
        Shown::release_oldest(&mut hidden, HIDDEN_BYTES, cx);
    }

    /// Text that arrives out of sight waits in History. The frame that
    /// uncovers it shows all of it at once.
    pub(in crate::desktop) fn notify_transcripts(
        &self,
        arrivals: &[Arrival],
        window: &Window,
        cx: &mut App,
    ) {
        if arrivals.is_empty() || !transcripts_visible(window, self.workspace_hidden(cx)) {
            return;
        }
        for key in self.shown_tabs(cx) {
            self.tabs[&key].update(cx, |tab, cx| tab.text_arrived(arrivals, cx));
        }
    }
}

#[cfg(all(test, feature = "driver"))]
mod tests {
    // A glob would also import GPUI's own test attribute.
    use super::{
        ContentField, Document, Effect, HistoryItem, Palette, Shown, message, transcripts_visible,
    };
    use gpui::{
        Context, Entity, IntoElement, ListAlignment, ListOffset, ListState, ParentElement, Render,
        Styled, TestAppContext, VisualTestContext, Window, div, list, px,
    };
    use std::cell::RefCell;

    struct Transcript {
        list: ListState,
        shown: RefCell<Shown>,
        reply: String,
        away: bool,
        empty_frames: usize,
    }

    impl Render for Transcript {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            if self.away {
                return div().size_full();
            }
            self.shown.borrow_mut().begin(None, cx);
            let weak = cx.weak_entity();
            div().size_full().child(
                list(self.list.clone(), move |index, window, cx| {
                    let Ok((id, document, text)) = weak.update(cx, |this, cx| {
                        let id = format!("turn-{index}");
                        let document = this.shown.borrow_mut().mount(&id, &id, &this.reply, cx);
                        this.empty_frames += usize::from(document.read(cx).is_parsing(cx));
                        (id, document, this.reply.clone())
                    }) else {
                        return div().into_any_element();
                    };
                    let palette = Palette::from_preferences(&Default::default(), false);
                    message::owned(&id, &document, &text, true, None, palette, window, cx)
                })
                .size_full(),
            )
        }
    }

    fn transcript(cx: &mut TestAppContext) -> (Entity<Transcript>, &mut VisualTestContext) {
        cx.update(gpui_component::init);
        cx.add_window_view(|_, cx: &mut Context<Transcript>| {
            let list = ListState::new(4, ListAlignment::Top, px(200.));
            let rows = cx.weak_entity();
            list.set_item_measurement_readiness(move |index, cx| {
                rows.upgrade().is_none_or(|view| {
                    let view = view.read(cx);
                    let shown = view.shown.borrow();
                    shown.measured(&format!("turn-{index}"), cx)
                })
            });
            list.scroll_to(ListOffset {
                item_ix: 2,
                offset_in_item: px(900.),
            });
            Transcript {
                list,
                shown: Default::default(),
                reply: "A paragraph that is long enough to wrap.\n\n".repeat(200),
                away: false,
                empty_frames: 0,
            }
        })
    }

    #[gpui::test]
    fn a_long_reply_neither_moves_the_reader_nor_comes_back_empty(cx: &mut TestAppContext) {
        let (view, cx) = transcript(cx);
        cx.run_until_parked();
        let position = |cx: &mut VisualTestContext| {
            view.read_with(cx, |view, _| {
                let top = view.list.logical_scroll_top();
                let earlier = view.shown.borrow().messages.contains_key("turn-1");
                (top.item_ix, top.offset_in_item, earlier)
            })
        };
        // Its first, empty layout did not pull in the reply above it.
        assert_eq!(position(cx), (2, px(900.), false));

        view.update(cx, |view, cx| {
            view.away = true;
            cx.notify();
        });
        cx.run_until_parked();
        view.update(cx, |view, cx| {
            view.away = false;
            view.empty_frames = 0;
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(position(cx), (2, px(900.), false));
        view.read_with(cx, |view, _| assert_eq!(view.empty_frames, 0));
    }

    fn item(kind: &str, complete: bool) -> HistoryItem {
        let text = |preview: &str| {
            serde_json::json!({
                "textRef": {"id": preview, "revision": "1"},
                "preview": preview,
                "byteLength": preview.len().to_string(),
                "complete": complete,
            })
        };
        let work = (kind == "commandExecution").then(|| {
            serde_json::json!({
                "title": text("cargo test"), "output": text("running"),
                "status": "running", "outputDroppedBytes": 0, "changeCount": 0,
            })
        });
        serde_json::from_value(serde_json::json!({
            "id": "a", "sessionId": "s", "turnId": "t", "position": 0, "kind": kind,
            "completed": false, "createdAtMs": 0, "text": text("words"), "work": work,
        }))
        .unwrap()
    }

    #[gpui::test]
    fn an_arrival_draws_only_a_row_that_reads_it(cx: &mut TestAppContext) {
        let mut shown = Shown::default();
        let draws = |shown: &Shown, item: &HistoryItem, field| {
            matches!(shown.effect("row", item, field), Effect::Draw)
        };
        let (call, thought) = (item("commandExecution", true), item("reasoning", true));
        // Folded rows, or rows out of the viewport.
        cx.update(|cx| shown.begin(None, cx));
        assert!(!draws(&shown, &call, ContentField::Output));
        assert!(!draws(&shown, &thought, ContentField::Text));
        // An open row, or a call without output yet, reads the item.
        shown.items.insert("a".into());
        assert!(draws(&shown, &call, ContentField::Output));
        assert!(draws(&shown, &thought, ContentField::Text));
        // Every frame asks again.
        cx.update(|cx| shown.begin(None, cx));
        assert!(!draws(&shown, &call, ContentField::Output));
        // Kinds that never fold do not register.
        assert!(draws(&shown, &item("plan", true), ContentField::Text));

        // A reply on screen reveals its own text until it outgrows the page.
        let reply = |complete| item("assistantMessage", complete);
        assert!(!draws(&shown, &reply(true), ContentField::Text));
        cx.update(|cx| shown.mount("row", "t", "words", cx));
        assert!(matches!(
            shown.effect("row", &reply(true), ContentField::Text),
            Effect::Reveal(_)
        ));
        assert!(draws(&shown, &reply(false), ContentField::Text));
        // So does a plan.
        assert!(matches!(
            shown.effect("row", &item("plan", true), ContentField::Text),
            Effect::Reveal(_)
        ));
    }

    #[gpui::test]
    fn hidden_tabs_keep_only_the_text_left_last(cx: &mut TestAppContext) {
        let tabs: Vec<_> = (0..3).map(|_| RefCell::new(Shown::default())).collect();
        let mut documents: Vec<gpui::WeakEntity<Document>> = Vec::new();
        for shown in &tabs {
            cx.update(|cx| shown.borrow_mut().begin(None, cx));
            let document = cx.update(|cx| shown.borrow_mut().mount("row", "t", "0123456789", cx));
            documents.push(document.downgrade());
        }
        cx.update(|cx| Shown::release_oldest(&mut tabs.iter().collect::<Vec<_>>(), 20, cx));
        cx.run_until_parked();
        let kept: Vec<_> = documents.iter().map(|d| d.upgrade().is_some()).collect();
        assert_eq!(kept, [false, true, true]);
    }
    #[gpui::test]
    fn text_waits_for_a_visible_window(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        assert!(cx.update(|window, _| transcripts_visible(window, false)));
        // A visible unfocused window still shows streaming replies.
        cx.deactivate_window();
        assert!(cx.update(|window, _| transcripts_visible(window, false)));
        cx.simulate_visibility_change(gpui::WindowVisibility::Hidden);
        assert!(!cx.update(|window, _| transcripts_visible(window, false)));
        cx.simulate_visibility_change(gpui::WindowVisibility::Visible);
        assert!(cx.update(|window, _| transcripts_visible(window, false)));
        assert!(!cx.update(|window, _| transcripts_visible(window, true)));
    }

    #[gpui::test]
    fn a_reply_out_of_sight_pauses_until_the_reader_returns(cx: &mut TestAppContext) {
        let mut shown = Shown::default();
        let document = cx.update(|cx| {
            shown.begin(Some("t"), cx);
            let document = shown.mount("row", "t", "First.", cx);
            shown.live_reply = Some(document.entity_id());
            document
        });
        let text = "First. A new sentence arrives during the current frame.";
        document.update(cx, |document, cx| {
            document.reveal_within(text, std::time::Duration::from_millis(45), cx);
        });
        cx.run_until_parked();
        shown.take_drew();
        cx.update(|cx| {
            shown.begin(Some("t"), cx);
            shown.begin(Some("t"), cx);
        });
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(100));
        cx.run_until_parked();
        assert_eq!(
            document.read_with(cx, |document, _| document.shown().to_owned()),
            "First."
        );
        assert!(!shown.take_drew(), "no work for an offscreen reveal");
        assert!(matches!(
            shown.effect("row", &item("assistantMessage", true), ContentField::Text),
            Effect::Quiet
        ));
        let returned = cx.update(|cx| shown.mount("row", "t", text, cx));
        assert_eq!(
            returned.read_with(cx, |document, _| document.shown().to_owned()),
            text
        );
    }

    #[gpui::test]
    fn settling_a_reveal_shows_all_its_text_at_once(cx: &mut TestAppContext) {
        let mut shown = Shown::default();
        cx.update(|cx| shown.begin(None, cx));
        let text = "A paragraph that is long enough to wrap.\n\n".repeat(100);
        let document = cx.update(|cx| shown.mount("row", "t", "", cx));
        document.update(cx, |document, cx| document.reveal(text.as_str(), cx));
        assert!(document.read_with(cx, |document, _| document.shown().len()) < text.len());
        cx.update(|cx| shown.settle(cx));
        assert_eq!(
            document.read_with(cx, |document, _| document.shown().to_owned()),
            text
        );
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(200));
        cx.run_until_parked();
        assert_eq!(
            document.read_with(cx, |document, _| document.shown().to_owned()),
            text
        );
    }
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod pace {
    use super::super::super::test_window::{Shown, on_a_window};
    use core::prelude::v1::test;
    use serde_json::json;
    use std::time::Duration;

    #[test]
    fn open_output_keeps_the_pace_of_a_reply() {
        let name = "desktop::conversation::shown::pace::open_output_keeps_the_pace_of_a_reply";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            let value = |text: &str, id: &str, revision: usize| {
                json!({
                    "preview":text,"complete":true,"byteLength":text.len().to_string(),
                    "textRef":{"id":id,"revision":revision.to_string()}
                })
            };
            let mut text = "line\n".to_owned();
            shown.event(json!({"kind":"itemChanged","sessionId":"one","item":{
                "id":"call","sessionId":"one","turnId":"turn","position":2,
                "kind":"commandExecution","completed":false,"createdAtMs":1,
                "text":value("", "words", 1),
                "work":{
                    "title":value("cargo test", "title", 1),"output":value(&text, "output", 1),
                    "status":"running","outputDroppedBytes":0,"changeCount":0
                }
            }}));
            shown.act(|this, _, cx| {
                let active = this.state(cx).active;
                this.tabs[&active].update(cx, |tab, cx| {
                    let id = format!("item-{}-call", tab.key);
                    tab.conversation.details.insert(id, true);
                    tab.conversation.runs.set("turn", 2..=2, Some(true));
                    cx.notify();
                });
            });
            for _ in 0..10 {
                shown.settle();
            }
            let drawn = |shown: &mut Shown| {
                shown.read(|this, cx| {
                    let tab = this.tabs[&this.state(cx).active].read(cx);
                    tab.body.read(cx).renders
                })
            };
            let start = drawn(shown);
            for revision in 1..=20 {
                text.push_str("line\n");
                shown.apply(json!({
                    "kind":"contentAppended","sessionId":"one","itemId":"call","field":"output",
                    "previousRevision":revision.to_string(),
                    "value":value(&text, "output", revision + 1),
                    "fragment":"line\n","trimStartBytes":0,"outputDroppedBytes":0
                }));
            }
            let burst = drawn(shown) - start;
            assert!(burst <= 1, "{burst} frames for one step");
            shown.cx.advance_clock(Duration::from_millis(80));
            shown.cx.run_until_parked();
            // The last piece shows after one step, and nothing more is due.
            assert!((1..=2).contains(&(drawn(shown) - start)));
            let last = drawn(shown);
            shown.cx.advance_clock(Duration::from_millis(200));
            shown.cx.run_until_parked();
            assert_eq!(drawn(shown), last);
        });
    }
}
