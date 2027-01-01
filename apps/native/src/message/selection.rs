//! TextView reports its contribution to the window selection. Reject partial
//! selections spanning a second view and stale reports from a previous drag.
use super::{App, TextView, Window};
use gpui::{Bounds, Pixels, WeakEntity, point, size};
use gpui_base::{
    TextSelection,
    text::{CaretAffinity, TextViewState},
};
use std::{ops::Range, rc::Rc};

/// A settled selection inside one reply.
#[derive(Clone)]
pub struct Passage {
    pub text: String,
    shown: Option<(WeakEntity<TextViewState>, Range<usize>)>,
    settled: Bounds<Pixels>,
}

impl Passage {
    /// Where the passage was painted last, in the window. A passage that
    /// cannot be found in its source stays where its selection ended.
    pub fn bounds(&self, cx: &App) -> Option<Bounds<Pixels>> {
        let Some((view, range)) = &self.shown else {
            return Some(self.settled);
        };
        let view = view.upgrade()?;
        let view = view.read(cx);
        let start = view.bounds_for_source_offset(range.start, CaretAffinity::Downstream)?;
        let end = view.bounds_for_source_offset(range.end, CaretAffinity::Upstream)?;
        // Later lines begin at the edge of the text.
        let left = if end.top() >= start.bottom() {
            start.left().min(view.bounds().left())
        } else {
            start.left()
        };
        let right = end.right().max(left);
        Some(Bounds::from_corners(
            point(left, start.top()),
            point(right, end.bottom()),
        ))
    }

    /// Whether `bounds` can change, because the passage is found in its text.
    pub fn moves(&self) -> bool {
        self.shown.is_some()
    }
}

pub type Handler = Rc<dyn Fn(&str, Option<Passage>, &mut Window, &mut App)>;

fn single_passage<'a>(segment: &'a str, window: &str) -> Option<&'a str> {
    let text = segment.trim();
    (!text.is_empty() && text == window.trim()).then_some(text)
}

pub(super) fn attach(
    view: TextView,
    id: &str,
    shown: Option<WeakEntity<TextViewState>>,
    handler: Option<Handler>,
) -> TextView {
    let Some(handler) = handler else { return view };
    let id = id.to_owned();
    view.on_selection_change(move |selection, window, cx| {
        let passage = selection.and_then(|s| {
            let all = TextSelection::selected_text(window, cx);
            let text = single_passage(&s.text, &all)?.to_owned();
            let end = s.position.unwrap_or_else(|| window.mouse_position());
            Some(Passage {
                text,
                shown: shown.clone().zip(s.source_range.clone()),
                settled: Bounds::new(end, size(Pixels::ZERO, Pixels::ZERO)),
            })
        });
        handler(&id, passage, window, cx)
    })
}

#[cfg(test)]
mod tests {
    use super::single_passage;

    #[test]
    fn never_quote_one_end_of_a_cross_reply_drag_or_replace_a_more_recent_selection() {
        assert_eq!(single_passage("one", "one\ntwo"), None);
        assert_eq!(single_passage("two", "one\ntwo"), None);
        assert_eq!(single_passage("one", "two"), None);
        assert_eq!(single_passage(" ", "\n"), None);
        assert_eq!(single_passage("one\ntwo", "  one\ntwo\n"), Some("one\ntwo"));
    }
}
