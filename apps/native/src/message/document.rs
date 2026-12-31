//! The parsed text of one message, and how much of an unfinished reply is
//! shown. New text is parsed when it is revealed, not when the message is
//! drawn, so one step of a stream costs one parse and one frame.

use gpui::{App, AppContext, Context, Entity, SharedString, Subscription, Task, Window};
use gpui_base::text::TextViewState;
use std::time::{Duration, Instant};

/// A reveal advances at most this often (D-61).
const STEP: Duration = Duration::from_millis(48);
/// Each step reveals this share of the backlog, so a burst drains quickly.
const CATCH_UP_STEPS: usize = 3;
/// A shorter arrival is not worth splitting over several steps.
const SHORT_ARRIVAL: usize = 32;

/// The text of a message as its holder has it now.
#[derive(Clone, Copy)]
pub struct Text<'a> {
    text: &'a str,
    run: Option<u64>,
    revision: Option<u64>,
    stamp: Option<Stamp>,
}

/// An O(1) identity for a borrowed stored slice: its address, length and a
/// sample of its bytes. Used when the holder has no revision of its own.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    address: usize,
    length: usize,
    sample: u64,
}

impl Stamp {
    fn of(text: &str) -> Self {
        let bytes = text.as_bytes();
        let mut hash = 0xcbf29ce484222325u64;
        let mix = |hash: &mut u64, byte: u8| {
            *hash ^= u64::from(byte);
            *hash = hash.wrapping_mul(0x100000001b3);
        };
        mix(&mut hash, (bytes.len() & 0xff) as u8);
        if bytes.len() <= 128 {
            for &byte in bytes {
                mix(&mut hash, byte);
            }
        } else {
            // The ends and an even spread catch edits anywhere in a long reply.
            for &byte in &bytes[..32] {
                mix(&mut hash, byte);
            }
            for &byte in &bytes[bytes.len() - 32..] {
                mix(&mut hash, byte);
            }
            let range = bytes.len() - 64;
            for index in 0..64 {
                mix(&mut hash, bytes[32 + index * range / 64]);
            }
        }
        Self {
            address: text.as_ptr() as usize,
            length: text.len(),
            sample: hash,
        }
    }
}

impl<'a> Text<'a> {
    /// `run` names a series of appends, see `History::text_run`. In one run a
    /// text begins with every earlier one, so the lengths tell what is new.
    pub fn growing(text: &'a str, run: Option<u64>) -> Self {
        Self {
            text,
            run,
            revision: None,
            stamp: run.is_none().then(|| Stamp::of(text)),
        }
    }

    /// `revision` names a monotonic content revision. The same revision must
    /// describe the same content; a changed text needs a new revision.
    pub fn settled(text: &'a str, revision: u64) -> Self {
        Self {
            text,
            run: None,
            revision: Some(revision),
            stamp: None,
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
    run: Option<u64>,
    revision: Option<u64>,
    stamp: Option<Stamp>,
    /// The view holds exactly this much of the text.
    shown: usize,
    stepped: Option<Instant>,
    next: Option<Task<()>>,
    /// The window was out of sight after the last frame of this message.
    pub(super) unseen: bool,
    #[cfg(test)]
    compares: std::cell::Cell<usize>,
    _visibility: Option<Subscription>,
}

impl Document {
    /// Text that was already there when the message appeared is shown whole.
    pub fn new(text: &str, cx: &mut Context<Self>) -> Self {
        Self {
            view: cx.new(|cx| TextViewState::markdown(text, cx)),
            text: Source::whole(text),
            run: None,
            revision: None,
            stamp: Some(Stamp::of(text)),
            shown: text.len(),
            stepped: None,
            next: None,
            unseen: false,
            #[cfg(test)]
            compares: std::cell::Cell::new(0),
            _visibility: None,
        }
    }

    /// For a message whose caller only draws it. A hidden window draws no
    /// frame, so the document itself has to know about one.
    pub(super) fn watching(text: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let visibility = cx.observe_window_visibility(window, |document, visibility, _, _| {
            document.unseen |= !visibility.is_visible();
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

    /// A message that left the window keeps its parsed text, not a selection.
    pub fn returned(&self, cx: &mut App) {
        self.view.update(cx, |view, cx| view.clear_selection(cx));
    }

    /// Whether `new` begins with the known text. Reads it only when the run of
    /// appends, revision or slice identity does not tell.
    fn continues(&self, new: Text<'_>) -> bool {
        let known = self.text();
        if new.run.is_some() && new.run == self.run {
            return new.text.is_char_boundary(known.len());
        }
        if new.revision.is_some() && new.revision == self.revision && new.text.len() == known.len()
        {
            return new.text.is_char_boundary(known.len());
        }
        if new.stamp.is_some() && new.stamp == self.stamp && new.text.len() == known.len() {
            return new.text.is_char_boundary(known.len());
        }
        #[cfg(test)]
        self.compares.set(self.compares.get() + 1);
        new.text.starts_with(known)
    }

    fn remember(&mut self, new: Text<'_>) {
        self.run = new.run;
        self.revision = new.revision;
        self.stamp = new.stamp;
    }

    pub(super) fn holds(&self, new: Text<'_>) -> bool {
        new.text.len() == self.text().len() && self.continues(new)
    }

    /// Show the whole text now.
    pub fn show<'a>(&mut self, text: impl Into<Text<'a>>, cx: &mut Context<Self>) {
        let new = text.into();
        let continues = self.continues(new);
        self.remember(new);
        if continues {
            self.text.extend(new.text);
        } else {
            self.text = Source::whole(new.text);
        }
        if continues && self.shown == new.text.len() {
            return;
        }
        self.next = None;
        if continues {
            self.reveal_to(new.text.len(), cx);
        } else {
            self.shown = new.text.len();
            self.view.update(cx, |view, cx| view.set_text(new.text, cx));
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
        let new = text.into();
        if !self.continues(new) {
            return self.show(new, cx);
        }
        self.remember(new);
        self.text.extend(new.text);
        if self.next.is_none() {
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
            self.next = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, |document, cx| {
                    document.next = None;
                    document.advance(cx);
                });
            }));
        }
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
        // Nothing keeps drawing after the last word.
        cx.executor().advance_clock(Duration::from_secs(2));
        cx.run_until_parked();
        assert_eq!(state(&row, cx).0, frames);
        let streamed_height = height(cx);

        row.update(cx, |row, cx| {
            row.document = cx.new(|cx| Document::new(&source, cx));
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(state(&row, cx).2, streamed);
        assert_eq!(height(cx), streamed_height);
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
    fn a_settled_reply_skips_byte_comparison_on_repeat_frames(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let text = "a settled reply with many words ".repeat(2000);
        let document = cx.update(|cx| cx.new(|cx| Document::new(&text, cx)));
        document.update(cx, |document, cx| {
            document.settle();
            let before = document.compares.get();
            document.show(text.as_str(), cx);
            document.show(&text, cx);
            assert_eq!(document.compares.get(), before);
            assert_eq!(document.text(), text);

            // A changed same-length text is still noticed, also in the same buffer.
            let mut changing = String::from("first version");
            document.show(changing.as_str(), cx);
            let compared = document.compares.get();
            changing.replace_range(..5, "other");
            document.show(changing.as_str(), cx);
            assert_eq!(document.text(), changing);
            assert_eq!(document.compares.get(), compared + 1);
        });
    }

    #[gpui::test]
    fn settled_revisions_identify_unchanged_text(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let document = cx.update(|cx| cx.new(|cx| Document::new("one", cx)));
        document.update(cx, |document, cx| {
            document.show(Text::settled("one", 1), cx);
            let compared = document.compares.get();
            document.show(Text::settled("two", 2), cx);
            assert_eq!(document.compares.get(), compared + 1);
            assert_eq!(document.text(), "two");
            document.show(Text::settled("two", 2), cx);
            assert_eq!(document.compares.get(), compared + 1);
            // A changed text with the same length and a new revision replaces it.
            document.show(Text::settled("six", 3), cx);
            assert_eq!(document.text(), "six");
        });
    }

    #[gpui::test]
    fn a_growing_code_block_keeps_its_copy_notice(cx: &mut TestAppContext) {
        let (row, cx) = row("```\nfirst line\n", cx);
        let bounds = cx.debug_bounds("row").unwrap();
        let copy = gpui::point(bounds.right() - px(30.), bounds.top() + px(20.));
        cx.simulate_click(copy, Default::default());
        assert!(cx.read_from_clipboard().is_some(), "no Copy at {copy:?}");
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().as_deref(),
            Some("first line")
        );
        cx.run_until_parked();
        cx.executor().advance_clock(STEP);
        arrive(&row, "second line\n", cx);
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
