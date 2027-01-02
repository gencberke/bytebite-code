//! The parsed text of one message, and how much of an unfinished reply is
//! shown. New text is parsed when it is revealed, not when the message is
//! drawn, so one step of a stream costs one parse and one frame.

use bytebite_code_contracts::{HistoryTextRef, HistoryTextValue};
use gpui::{App, AppContext, Context, Entity, SharedString, Subscription, Task, Window};
use gpui_base::text::{TextViewMotion, TextViewState};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

/// A reveal advances at most this often (D-61).
pub const STEP: Duration = Duration::from_millis(48);
/// Each step reveals this share of the backlog, so a burst drains quickly.
const CATCH_UP_STEPS: usize = 3;
/// A shorter arrival is not worth splitting over several steps.
const SHORT_ARRIVAL: usize = 32;

/// New words come in faint and take more ink with each step that follows. The
/// older half of a step is ahead, so the edge is a slope and not a block. It is
/// how transparent both halves are. The steps of a stream draw it, which keeps
/// a fade as cheap as the text itself (D-61).
const SOFT_EDGE: &[(f32, f32)] = &[(0.72, 0.88), (0.37, 0.54), (0.08, 0.21)];
/// Text that rests goes on without a step, until it has all its ink. A step can
/// wait for a frame of the caret (`reveal_within`), which is no rest yet.
const REST: Duration = Duration::from_millis(STEP.as_millis() as u64 * 3);

/// The text of a message as its holder has it now.
#[derive(Clone, Copy)]
pub struct Text<'a> {
    text: &'a str,
    run: Option<u64>,
    revision: Option<&'a HistoryTextRef>,
}

impl<'a> Text<'a> {
    /// The loaded part of a saved text. Its revision and its length name its
    /// content. `run` is as in `growing`.
    pub fn of(value: &'a HistoryTextValue, run: Option<u64>) -> Self {
        Self {
            revision: Some(&value.text_ref),
            ..Self::growing(&value.preview, run)
        }
    }

    /// `run` names a series of appends, see `History::text_run`. In one run a
    /// text begins with every earlier one, so the lengths tell what is new.
    pub fn growing(text: &'a str, run: Option<u64>) -> Self {
        Self {
            text,
            run,
            revision: None,
        }
    }

    pub(super) fn as_str(&self) -> &'a str {
        self.text
    }
}

impl<'a> From<&'a str> for Text<'a> {
    fn from(text: &'a str) -> Self {
        Self::growing(text, None)
    }
}

impl<'a> From<&'a String> for Text<'a> {
    fn from(text: &'a String) -> Self {
        Self::growing(text, None)
    }
}

/// A reply that still grows is extended in place.
enum Source {
    Growing(String),
    Whole(SharedString),
}

impl Source {
    fn whole(text: &str) -> Self {
        Self::Whole(text.to_owned().into())
    }

    fn as_str(&self) -> &str {
        match self {
            Self::Growing(text) => text,
            Self::Whole(text) => text,
        }
    }

    /// `text` begins with the known part.
    fn extend(&mut self, text: &str) {
        let known = self.as_str().len();
        if known == text.len() {
            return;
        }
        match self {
            Self::Growing(held) => held.push_str(&text[known..]),
            held => *held = Self::Growing(text.to_owned()),
        }
    }
}

pub struct Document {
    pub(super) view: Entity<TextViewState>,
    text: Source,
    pub(super) tables: bool,
    run: Option<u64>,
    /// What the text is, once it was shown whole.
    revision: Option<HistoryTextRef>,
    /// The view holds exactly this much of the text.
    shown: usize,
    stepped: Option<Instant>,
    next: Option<Task<()>>,
    /// The next step waits for a frame that something else draws.
    held: bool,
    /// New words fade in.
    pub(super) soft: bool,
    /// The window was out of sight after the last frame of this message.
    pub(super) unseen: bool,
    _visibility: Option<Subscription>,
}

impl Document {
    /// Text that was already there when the message appeared is shown whole.
    pub fn new(text: &str, cx: &mut Context<Self>) -> Self {
        Self {
            view: cx.new(|cx| TextViewState::markdown(text, cx).hit_testable(true)),
            text: Source::whole(text),
            tables: text.contains('|'),
            run: None,
            revision: None,
            shown: text.len(),
            stepped: None,
            next: None,
            held: false,
            soft: false,
            unseen: false,
            _visibility: None,
        }
    }

    /// For a message whose caller only draws it. A hidden window draws no
    /// frame, so the document itself has to know about one.
    pub(super) fn watching(text: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let visibility = cx.observe_window_visibility(window, |document, visibility, _, cx| {
            if !visibility.is_visible() {
                document.unseen = true;
                document.show_rest(cx);
            }
        });
        Self {
            _visibility: Some(visibility),
            ..Self::new(text, cx)
        }
    }

    /// The whole message, including the part that is not revealed yet.
    pub fn text(&self) -> &str {
        self.text.as_str()
    }

    /// The same allocation until the text changes. Settled messages only.
    pub(super) fn shared(&self) -> SharedString {
        match &self.text {
            Source::Growing(text) => text.clone().into(),
            Source::Whole(text) => text.clone(),
        }
    }

    #[cfg(feature = "driver")]
    pub fn shown(&self) -> &str {
        &self.text()[..self.shown]
    }

    /// Whether a long text has not produced its first layout yet.
    pub fn is_parsing(&self, cx: &App) -> bool {
        self.view.read(cx).is_parsing()
    }

    /// Tells when the message draws itself: a step, a parsed text, a selection.
    pub fn watch(&self, drew: Rc<Cell<bool>>, cx: &mut App) -> Subscription {
        cx.observe(&self.view, move |_, _| drew.set(true))
    }

    /// A message that left the window keeps its parsed text, not a selection.
    pub fn returned(&self, cx: &mut App) {
        self.view.update(cx, |view, cx| view.clear_selection(cx));
    }

    /// Whether `new` begins with the known text. Reads it only when neither
    /// its revision nor the run of appends tells.
    fn continues(&self, new: Text<'_>) -> bool {
        let known = self.text();
        if new.revision.is_some()
            && new.revision == self.revision.as_ref()
            && new.text.len() == known.len()
        {
            return true;
        }
        let told = new.run.is_some() && new.run == self.run;
        (told && new.text.is_char_boundary(known.len())) || new.text.starts_with(known)
    }

    pub(super) fn revealing(&self) -> bool {
        self.shown < self.text().len()
    }

    pub(super) fn holds(&self, new: Text<'_>) -> bool {
        new.text.len() == self.text().len() && self.continues(new)
    }

    fn extend(&mut self, text: &str) {
        self.tables |= text[self.text().len()..].contains('|');
        self.text.extend(text);
    }

    /// Show the whole text now.
    pub fn show<'a>(&mut self, text: impl Into<Text<'a>>, cx: &mut Context<Self>) {
        let new = text.into();
        let continues = self.continues(new);
        self.run = new.run;
        if continues {
            self.extend(new.text);
        } else {
            self.text = Source::whole(new.text);
            self.tables = new.text.contains('|');
        }
        if self.revision.as_ref() != new.revision {
            self.revision = new.revision.cloned();
        }
        if continues && self.shown == new.text.len() {
            return;
        }
        self.pause_reveal();
        // It did not arrive in sight, so it has no edge either.
        self.soften(false, cx);
        if continues {
            self.reveal_to(new.text.len(), cx);
        } else {
            self.shown = new.text.len();
            self.view.update(cx, |view, cx| view.set_text(new.text, cx));
        }
    }

    /// Whether the words that arrive from now on fade in.
    pub(super) fn soften(&mut self, soft: bool, cx: &mut App) {
        if std::mem::replace(&mut self.soft, soft) == soft {
            return;
        }
        let motion = if soft {
            TextViewMotion::default().with_stepped_fade(SOFT_EDGE, REST, STEP)
        } else {
            TextViewMotion::default()
        };
        self.view.update(cx, |view, _| view.set_motion(motion));
    }

    /// Keep the last visible prefix until the owner calls `show` on return.
    pub fn pause_reveal(&mut self) {
        self.next = None;
        self.held = false;
    }

    /// Show what is known but not revealed yet, and wait for no step.
    pub fn show_rest(&mut self, cx: &mut Context<Self>) {
        self.pause_reveal();
        self.soften(false, cx);
        if self.shown < self.text().len() {
            self.reveal_to(self.text().len(), cx);
        }
    }

    /// The message is finished. Give its text one allocation to share.
    pub(super) fn settle(&mut self) {
        if let Source::Growing(text) = &mut self.text {
            self.text = Source::Whole(std::mem::take(text).into());
        }
    }

    /// Show an unfinished reply at a steady pace instead of in the bursts it
    /// arrives in. Text that does not continue what is shown replaces it.
    pub fn reveal<'a>(&mut self, text: impl Into<Text<'a>>, cx: &mut Context<Self>) {
        self.reveal_within(text, Duration::ZERO, cx);
    }

    /// The same, but the next step may wait this long for `release`. The first
    /// words of a reply never wait.
    pub fn reveal_within<'a>(
        &mut self,
        text: impl Into<Text<'a>>,
        wait: Duration,
        cx: &mut Context<Self>,
    ) {
        let new = text.into();
        if cx.reduce_motion() || !self.continues(new) {
            return self.show(new, cx);
        }
        self.run = new.run;
        self.revision = None;
        self.extend(new.text);
        if self.next.is_some() {
            return;
        }
        if wait.is_zero() || self.shown == 0 {
            return self.advance(cx);
        }
        self.held = true;
        self.advance_after(wait, cx);
    }

    /// A frame is due now. Show in it what waited for one.
    pub fn release(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.held) {
            self.next = None;
            self.advance(cx);
        }
    }

    /// Hand over only the new part. `set_text` would compare what it holds.
    fn reveal_to(&mut self, end: usize, cx: &mut Context<Self>) {
        let (text, shown) = (self.text.as_str(), self.shown);
        self.view.update(cx, |view, cx| {
            if shown == 0 {
                view.set_text(&text[..end], cx);
            } else {
                view.push_str(&text[shown..end], cx);
            }
        });
        self.shown = end;
    }

    fn advance(&mut self, cx: &mut Context<Self>) {
        if cx.reduce_motion() {
            return self.show_rest(cx);
        }
        let text = self.text.as_str();
        if self.shown == text.len() {
            return;
        }
        let now = cx.background_executor().now();
        let mut wait = self.stepped.map_or(Duration::ZERO, |last| {
            STEP.saturating_sub(now.saturating_duration_since(last))
        });
        if wait.is_zero() {
            self.stepped = Some(now);
            self.reveal_to(step_end(text, self.shown), cx);
            wait = STEP;
        }
        if self.shown < self.text().len() {
            self.advance_after(wait, cx);
        }
    }

    fn advance_after(&mut self, wait: Duration, cx: &mut Context<Self>) {
        self.next = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |document, cx| {
                document.next = None;
                document.held = false;
                document.advance(cx);
            });
        }));
    }
}

fn step_end(text: &str, shown: usize) -> usize {
    let backlog = &text[shown..];
    let step = backlog
        .chars()
        .count()
        .div_ceil(CATCH_UP_STEPS)
        .max(SHORT_ARRIVAL);
    let Some((target, _)) = backlog.char_indices().nth(step) else {
        return text.len();
    };
    backlog[target..]
        .find(char::is_whitespace)
        .map_or(text.len(), |end| shown + target + end)
}

#[cfg(all(test, feature = "driver"))]
mod tests {
    use super::*;
    use crate::theme::Palette;
    use gpui::{
        InteractiveElement, IntoElement, ParentElement, Pixels, Render, Styled, TestAppContext,
        VisualTestContext, Window, WindowVisibility, div, px,
    };

    struct Row {
        document: Entity<Document>,
        text: String,
        completed: bool,
        owned: bool,
        frames: usize,
    }

    impl Render for Row {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.frames += 1;
            let palette = Palette::from_preferences(&Default::default(), false);
            if !self.owned {
                return div().child(crate::message::assistant(
                    "row",
                    &self.text,
                    self.completed,
                    palette,
                    window,
                    cx,
                ));
            }
            div().child(div().debug_selector(|| "row".into()).w(px(600.)).child(
                crate::message::owned(
                    "row",
                    &self.document,
                    &self.text,
                    self.completed,
                    None,
                    palette,
                    window,
                    cx,
                ),
            ))
        }
    }

    fn row<'a>(text: &str, cx: &'a mut TestAppContext) -> (Entity<Row>, &'a mut VisualTestContext) {
        cx.update(gpui_component::init);
        let text = text.to_owned();
        let (row, cx) = cx.add_window_view(|_, cx| Row {
            document: cx.new(|cx| Document::new(&text, cx)),
            text,
            completed: false,
            owned: true,
            frames: 0,
        });
        cx.run_until_parked();
        (row, cx)
    }

    /// The host puts text in History and then tells only the document.
    fn arrive(row: &Entity<Row>, text: &str, cx: &mut VisualTestContext) {
        row.update(cx, |row, cx| {
            row.text.push_str(text);
            let all = row.text.clone();
            row.document
                .update(cx, |document, cx| document.reveal(&all, cx));
        });
        cx.run_until_parked();
    }

    fn state(row: &Entity<Row>, cx: &mut VisualTestContext) -> (usize, usize, String) {
        row.read_with(cx, |row, cx| {
            let document = row.document.read(cx);
            let text = document.view.read(cx).rendered_text();
            (row.frames, document.shown, text.as_str().to_owned())
        })
    }

    fn height(cx: &mut VisualTestContext) -> Pixels {
        cx.debug_bounds("row").unwrap().size.height
    }

    const REPLY: &str = "# Plan\n\nThe **first** step reads `main.rs`, then:\n\n- one item\n- another item with [a link](https://example.com)\n\n```rust\nfn main() {}\n```\n\n| A | B |\n| - | - |\n| 1 | 2 |\n\nThat is all of it.\n";

    #[gpui::test]
    fn a_fragment_costs_one_frame_and_settles_like_a_loaded_reply(cx: &mut TestAppContext) {
        let source = REPLY.repeat(4);
        let (row, cx) = row("", cx);
        let start = state(&row, cx).0;
        let bytes: Vec<char> = source.chars().collect();
        let fragments: Vec<String> = bytes.chunks(9).map(|c| c.iter().collect()).collect();
        for fragment in &fragments {
            arrive(&row, fragment, cx);
            cx.executor().advance_clock(STEP);
            cx.run_until_parked();
        }
        let (frames, revealed, streamed) = state(&row, cx);
        assert_eq!(revealed, source.len());
        assert_eq!(frames - start, fragments.len());
        // The last words take their ink, and then nothing keeps drawing.
        let rest = |cx: &mut VisualTestContext| {
            for _ in 0..8 {
                cx.executor().advance_clock(REST);
                cx.run_until_parked();
            }
            state(&row, cx).0
        };
        let rested = rest(cx);
        assert!(rested - frames <= 3, "{} more frames", rested - frames);
        assert_eq!(rest(cx), rested);
        let streamed_height = height(cx);

        row.update(cx, |row, cx| {
            row.document = cx.new(|cx| Document::new(&source, cx));
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(state(&row, cx).2, streamed);
        assert_eq!(height(cx), streamed_height);
    }

    /// What a reader has on screen stays where it is when the reply ends, and
    /// when the same reply is opened again.
    #[gpui::test]
    fn the_end_of_a_reply_moves_nothing(cx: &mut TestAppContext) {
        let pieces = [
            ("table", "| A | B |\n| - | - |\n| 1 | 2 |\n"),
            (
                "two tables",
                "| A |\n| - |\n| 1 |\n\nAnd:\n\n| B |\n| - |\n| 2 |\n",
            ),
            ("code", "```rust\nfn main() {}\n```\n"),
            (
                "long code",
                "```rust\nfn a() {}\nfn b() {}\nfn c() {}\n\nfn d() {}\n```\n",
            ),
            ("list", "- one\n- two\n  - three\n\n1. four\n2. five\n"),
            ("tasks", "- [ ] open\n- [x] done\n"),
            ("quote", "> A line that somebody said.\n"),
            ("heading", "## Result\n"),
            ("rule", "---\n"),
            (
                "link",
                "See [the page](https://example.com) and `src/main.rs`.\n",
            ),
            ("formula", "$$\nx^2 + y^2\n$$\n"),
        ];
        let (row, cx) = row("", cx);
        let mut moved = Vec::new();
        for (name, piece) in pieces {
            let text = format!("Before it.\n\n{piece}\nAfter it.\n");
            row.update(cx, |row, cx| {
                row.document = cx.new(|cx| Document::new("", cx));
                (row.text, row.completed) = (String::new(), false);
                cx.notify();
            });
            arrive(&row, &text, cx);
            cx.executor().advance_clock(STEP * 20);
            cx.run_until_parked();
            let streamed = height(cx);
            row.update(cx, |row, cx| {
                row.completed = true;
                cx.notify();
            });
            cx.run_until_parked();
            let ended = height(cx);
            row.update(cx, |row, cx| {
                row.document = cx.new(|cx| Document::new(&text, cx));
                cx.notify();
            });
            cx.run_until_parked();
            let opened = height(cx);
            if streamed != ended || ended != opened {
                moved.push((name, streamed, ended, opened));
            }
        }
        assert!(moved.is_empty(), "{moved:#?}");
    }

    #[gpui::test]
    fn reduced_motion_displays_a_burst_without_waiting_for_a_step(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let document = cx.new(|cx| Document::new("One", cx));
        let burst = "One more word.".repeat(100);
        cx.update(|cx| cx.set_reduce_motion(true));
        document.update(cx, |document, cx| {
            document.reveal_within(&burst, Duration::from_millis(50), cx);
            assert_eq!(document.shown(), burst);
        });
    }

    #[gpui::test]
    fn a_burst_is_revealed_in_steps_and_an_uncovered_reply_at_once(cx: &mut TestAppContext) {
        let (row, cx) = row("", cx);
        let start = state(&row, cx).0;
        // Sixty small fragments inside one step.
        for _ in 0..60 {
            arrive(&row, "some words ", cx);
        }
        assert_eq!(state(&row, cx).0 - start, 1);
        let mut last = state(&row, cx).1;
        let mut steps = 1;
        while last < 660 {
            cx.executor().advance_clock(STEP);
            cx.run_until_parked();
            let (frames, shown, text) = state(&row, cx);
            assert!(shown > last);
            assert!(text.trim_end().ends_with("some") || text.trim_end().ends_with("words"));
            (last, steps) = (shown, steps + 1);
            assert_eq!(frames - start, steps);
        }
        assert!((4..=12).contains(&steps), "{steps} steps");

        // The row is drawn again after text it was not told about.
        row.update(cx, |row, cx| {
            row.text.push_str(&"behind settings ".repeat(40));
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(state(&row, cx).1, 1300);

        // Settlement does not wait for the pace either.
        arrive(&row, &"late ".repeat(200), cx);
        row.update(cx, |row, cx| {
            row.completed = true;
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(state(&row, cx).1, 2300);
    }

    #[gpui::test]
    fn a_reply_without_an_owner_is_paced_only_while_in_sight(cx: &mut TestAppContext) {
        let (row, cx) = row("", cx);
        row.update(cx, |row, cx| {
            row.owned = false;
            cx.notify();
        });
        cx.run_until_parked();
        // The view keeps no handle to this document, so follow its frames.
        let grow = |cx: &mut VisualTestContext| {
            row.update(cx, |row, _| row.text.push_str(&"some words ".repeat(60)));
        };
        let steps = |cx: &mut VisualTestContext| {
            let before = state(&row, cx).0;
            row.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
            cx.executor().advance_clock(Duration::from_secs(2));
            cx.run_until_parked();
            state(&row, cx).0 - before
        };
        let settled = steps(cx);
        grow(cx);
        assert!(steps(cx) > settled + 3, "the reveal is not paced");

        cx.simulate_visibility_change(WindowVisibility::Hidden);
        grow(cx);
        cx.simulate_visibility_change(WindowVisibility::Visible);
        assert!(steps(cx) <= settled + 1, "history was replayed");

        grow(cx);
        assert!(steps(cx) > settled + 3, "the pace did not come back");
    }

    #[gpui::test]
    fn a_replaced_reply_of_the_same_length_is_shown(cx: &mut TestAppContext) {
        let (row, cx) = row("", cx);
        let mut reveal = |text: &str, run| {
            row.update(cx, |row, cx| {
                row.text = text.into();
                row.document.update(cx, |document, cx| {
                    document.reveal(Text::growing(text, run), cx)
                });
            });
            cx.run_until_parked();
            cx.executor().advance_clock(STEP);
            cx.run_until_parked();
            state(&row, cx).2.trim().to_owned()
        };
        assert_eq!(reveal("One", Some(1)), "One");
        assert_eq!(reveal("One two", Some(1)), "One two");
        assert_eq!(reveal("Ten six", Some(2)), "Ten six");
        assert_eq!(reveal("Ten six!", Some(2)), "Ten six!");
        assert_eq!(reveal("New six!", None), "New six!");
    }

    #[gpui::test]
    fn a_saved_text_is_known_by_its_revision_and_length(cx: &mut TestAppContext) {
        let document = cx.update(|cx| cx.new(|cx| Document::new("", cx)));
        let mut show = |text: &str, revision: &str| {
            let value = HistoryTextValue {
                preview: text.into(),
                complete: true,
                byte_length: text.len().to_string(),
                text_ref: HistoryTextRef {
                    id: "text".into(),
                    revision: revision.into(),
                },
            };
            document.update(cx, |document, cx| {
                document.show(Text::of(&value, None), cx);
                document.shown().to_owned()
            })
        };
        assert_eq!(show("One", "1"), "One");
        // The bytes are not read again. A revision never changes its text.
        assert_eq!(show("Two", "1"), "One");
        assert_eq!(show("Two", "2"), "Two");
        assert_eq!(show("Two and more", "2"), "Two and more");
        assert_eq!(show("Six", "3"), "Six");
    }

    #[gpui::test]
    fn a_held_step_joins_the_next_frame_or_follows_its_limit(cx: &mut TestAppContext) {
        let (row, cx) = row("A reply.", cx);
        let limit = Duration::from_millis(60);
        let arrive = |text: &str, cx: &mut VisualTestContext| {
            row.update(cx, |row, cx| {
                row.text.push_str(text);
                let all = row.text.clone();
                row.document
                    .update(cx, |document, cx| document.reveal_within(&all, limit, cx));
            });
            cx.run_until_parked();
        };
        let shown = |cx: &mut VisualTestContext| state(&row, cx).1;
        arrive(" One", cx);
        arrive(" two", cx);
        assert_eq!(shown(cx), 8);
        row.update(cx, |row, cx| {
            row.document.update(cx, |document, cx| document.release(cx))
        });
        assert_eq!(shown(cx), 16);
        // The frame that it waits for does not come.
        cx.executor().advance_clock(STEP);
        arrive(" three", cx);
        assert_eq!(shown(cx), 16);
        cx.executor().advance_clock(limit);
        cx.run_until_parked();
        assert_eq!(shown(cx), 22);
    }

    #[gpui::test]
    fn a_long_text_edited_in_place_is_shown(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        // History reuses the allocation when an item is replaced.
        let mut text = "a step of a long plan ".repeat(100);
        let document = cx.update(|cx| cx.new(|cx| Document::new(&text, cx)));
        for at in (0..text.len()).step_by(97) {
            text.replace_range(at..at + 1, "#");
            document.update(cx, |document, cx| {
                document.show(&text, cx);
                assert_eq!(document.text(), text);
            });
        }
    }

    #[gpui::test]
    fn a_growing_code_block_keeps_its_copy_notice(cx: &mut TestAppContext) {
        let (row, cx) = row("```\nfirst line\n", cx);
        let bounds = cx.debug_bounds("row").unwrap();
        let copy = gpui::point(bounds.right() - px(16.), bounds.top() + px(20.));
        cx.simulate_click(copy, Default::default());
        assert!(cx.read_from_clipboard().is_some(), "no Copy at {copy:?}");
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().as_deref(),
            Some("first line")
        );
        cx.run_until_parked();
        cx.executor().advance_clock(STEP);
        arrive(&row, "second line\n", cx);
        // The line takes its ink.
        for _ in SOFT_EDGE {
            cx.executor().advance_clock(REST);
            cx.run_until_parked();
        }
        let before = state(&row, cx).0;
        // The notice still belongs to the button on screen and can end there.
        cx.executor().advance_clock(Duration::from_secs(2));
        cx.run_until_parked();
        assert_eq!(state(&row, cx).0, before + 1);
        cx.simulate_click(copy, Default::default());
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().as_deref(),
            Some("first line\nsecond line")
        );
    }
}
