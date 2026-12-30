//! One local Find result. The search owns the request. An old history read or
//! a late Markdown parse can never keep it alive.
use super::*;
use bytebite_code_contracts::{HistoryItem, SessionFindTarget};
use gpui::{AppContext, Context};
use gpui_base::text::{RangeHighlight, TextViewState};
use std::{
    ops::Range,
    rc::{Rc, Weak},
};

pub struct Find {
    pub(crate) target: SessionFindTarget,
    pub(crate) query: String,
}

impl Find {
    pub fn matches(&self, item: &HistoryItem) -> bool {
        self.references(&item.turn_id, &item.id, &item.text.text_ref)
    }

    pub fn references(
        &self,
        turn: &str,
        item: &str,
        field: &bytebite_code_contracts::HistoryTextRef,
    ) -> bool {
        self.target.turn_id == turn
            && self.target.position.item_id == item
            && &self.target.text_ref == field
    }

    pub(super) fn view(
        self: &Rc<Self>,
        text: &str,
        p: crate::theme::Palette,
        window: &mut Window,
        cx: &mut App,
    ) -> TextView {
        // The rendered document belongs to this visible text revision.
        // Moving between hits in it need not reparse the Markdown.
        let field = &self.target.text_ref;
        let document = window.use_keyed_state(
            format!("found-{}-{}-{}", field.id.len(), field.id, field.revision),
            cx,
            |_, cx: &mut Context<Document>| {
                let text = cx.new(|cx| TextViewState::markdown(text, cx));
                cx.observe(&text, |doc, _, cx| doc.reveal(cx)).detach();
                Document {
                    text,
                    request: Weak::new(),
                    pending: false,
                    color: p.accent,
                }
            },
        );
        let request = Rc::downgrade(self);
        if !Weak::ptr_eq(&request, &document.read(cx).request) {
            document.update(cx, |doc, _| {
                doc.request = request;
                doc.pending = true;
                doc.color = p.accent.opacity(0.35);
            });
            // Wait until the first layout installs Markdown extensions
            // and gives the containing list a measured row.
            let weak = document.downgrade();
            window.on_next_frame(move |_, cx| {
                let _ = weak.update(cx, |doc, cx| doc.reveal(cx));
            });
        }
        TextView::new(&document.read(cx).text)
    }
}

struct Document {
    text: Entity<TextViewState>,
    request: Weak<Find>,
    pending: bool,
    color: Hsla,
}

impl Document {
    fn reveal(&mut self, cx: &mut Context<Self>) {
        if !self.pending || self.text.read(cx).is_parsing() {
            return;
        }
        self.pending = false;
        let Some(find) = self.request.upgrade() else {
            return;
        };
        self.text.update(cx, |state, cx| {
            let rendered = state.rendered_text();
            let Some(range) = occurrence(
                rendered.as_str(),
                &find.query,
                find.target.position.occurrence,
            ) else {
                state.clear_range_highlights(cx);
                return;
            };
            let mark = RangeHighlight::new(range.clone(), self.color);
            if state.set_range_highlights([mark], cx).is_ok() {
                let _ = state.reveal_range(range, cx);
            }
        });
    }
}

// Mirror session_search/find.rs literal matching, preserving byte boundaries in
// the rendered text even when case conversion changes the UTF-8 width.
fn literal(c: char) -> char {
    match c {
        '‘' | '’' => '\'',
        'ς' => 'σ',
        _ => {
            let mut lower = c.to_lowercase();
            let first = lower.next().unwrap_or(c);
            if lower.next().is_some() { c } else { first }
        }
    }
}

fn normalized(line: &str) -> impl Iterator<Item = (usize, char)> + '_ {
    let mut space = false;
    line.char_indices().filter_map(move |(index, c)| {
        let repeated = space && c.is_whitespace();
        space = c.is_whitespace();
        (!repeated).then(|| (index, if space { ' ' } else { literal(c) }))
    })
}

fn occurrence(rendered: &str, query: &str, mut nth: u32) -> Option<Range<usize>> {
    let needle: String = query.chars().map(literal).collect();
    if needle.is_empty() {
        return None;
    }
    let mut base = 0;
    let mut folded = String::new();
    for line in rendered.split_inclusive('\n') {
        folded.clear();
        folded.extend(normalized(line).map(|(_, c)| c));
        for (index, _) in folded.match_indices(&needle) {
            if nth == 0 {
                // Revisit only the chosen line. A byte-to-byte map would cost
                // several times the message size for a single long paragraph.
                let mut original = normalized(line).map(|(at, _)| at);
                let first = original.nth(folded[..index].chars().count())?;
                let end = original
                    .nth(needle.chars().count() - 1)
                    .unwrap_or(line.len());
                return Some(base + first..base + end);
            }
            nth -= 1;
        }
        base += line.len();
    }
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn exact_displayed_range_after_a_hard_break_and_a_case_width_change() {
        let text = "Doesn’t\nfit\nDOESN’T   fit and K doesn’t fit";
        let range = super::occurrence(text, "doesn't fit", 1).unwrap();
        assert_eq!(&text[range], "doesn’t fit");
        assert!(super::occurrence(text, "doesn't fit", 2).is_none());
    }
}
