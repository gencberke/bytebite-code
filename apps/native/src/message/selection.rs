//! TextView reports its contribution to the window selection. Reject partial
//! selections spanning a second view and stale reports from a previous drag.
use super::{App, TextView, Window};
use gpui_base::TextSelection;
use std::rc::Rc;

pub type Handler = Rc<dyn Fn(&str, Option<&str>, &mut Window, &mut App)>;

fn single_passage<'a>(segment: &'a str, window: &str) -> Option<&'a str> {
    let text = segment.trim();
    (!text.is_empty() && text == window.trim()).then_some(text)
}

pub(super) fn attach(view: TextView, id: &str, handler: Option<Handler>) -> TextView {
    let Some(handler) = handler else { return view };
    let id = id.to_owned();
    view.on_selection_change(move |selection, window, cx| {
        let passage = selection
            .and_then(|s| single_passage(&s.text, &TextSelection::selected_text(window, cx)));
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
