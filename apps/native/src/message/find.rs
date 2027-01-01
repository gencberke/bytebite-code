//! One local Find result. The search owns the request. An old history read or
//! a late Markdown parse can never keep it alive.
use super::*;
use crate::links::Block;
use bytebite_code_contracts::{HistoryItem, HistoryTextRef, SessionFindTarget};
use bytebite_code_native_client::history::find_count;
use gpui::{AppContext, Context};
use gpui_base::text::{RangeHighlight, TextViewState};
use std::{
    cell::RefCell,
    ops::Range,
    rc::{Rc, Weak},
};

pub struct Find {
    pub target: SessionFindTarget,
    pub query: String,
    /// The part of a reply with cards that holds the match, for one revision.
    part: RefCell<Option<(HistoryTextRef, Option<Part>)>>,
}

type Part = (usize, Rc<Find>);

impl Find {
    pub fn new(target: SessionFindTarget, query: String) -> Self {
        Self {
            target,
            query,
            part: RefCell::default(),
        }
    }

    /// The match is in this message. Its text can have grown since: the search
    /// runs again after a change, and the mark stays until then.
    pub fn matches(&self, item: &HistoryItem) -> bool {
        self.references(&item.turn_id, &item.id)
    }

    pub fn references(&self, turn: &str, item: &str) -> bool {
        self.target.turn_id == turn && self.target.position.item_id == item
    }

    /// The search read exactly this text.
    pub fn read(&self, item: &HistoryItem) -> bool {
        self.matches(item) && self.target.text_ref == item.text.text_ref
    }

    /// The Markdown between the cards of a reply that holds the match, as a
    /// result of its own. None when the match is the label of a card.
    pub fn part(&self, item: &HistoryItem, blocks: &[Block]) -> Option<(usize, Rc<Self>)> {
        let revision = &item.text.text_ref;
        let mut known = self.part.borrow_mut();
        if let Some((text, part)) = &*known
            && text == revision
        {
            return part.clone();
        }
        let part = part_of(&self.query, self.target.position.occurrence, blocks).map(
            |(index, occurrence)| {
                let mut target = self.target.clone();
                target.position.occurrence = occurrence;
                target.text_ref.id.push_str(&format!("-part-{index}"));
                (index, Rc::new(Self::new(target, self.query.clone())))
            },
        );
        *known = Some((revision.clone(), part.clone()));
        part
    }

    pub(super) fn view(
        self: &Rc<Self>,
        text: &str,
        p: crate::theme::Palette,
        window: &mut Window,
        cx: &mut App,
    ) -> TextView {
        // Moving between hits in a message need not reparse its Markdown, and
        // a reply that grows extends it.
        let field = &self.target.text_ref;
        let document = window.use_keyed_state(
            format!("found-{}-{}", field.id.len(), field.id),
            cx,
            |_, cx: &mut Context<Document>| {
                let view = cx.new(|cx| TextViewState::markdown(text, cx));
                cx.observe(&view, |doc, _, cx| doc.reveal(cx)).detach();
                Document {
                    text: view,
                    source: text.to_owned(),
                    request: Weak::new(),
                    pending: false,
                    scroll: false,
                    colors: (p.foreground, p.background),
                }
            },
        );
        if document.read(cx).source != text {
            document.update(cx, |doc, cx| {
                doc.source.clear();
                doc.source.push_str(text);
                doc.pending = true;
                doc.text.update(cx, |view, cx| view.set_text(text, cx));
            });
        }
        // The theme can change under an open Find.
        let colors = (p.foreground, p.background);
        if document.read(cx).colors != colors {
            document.update(cx, |doc, cx| {
                doc.colors = colors;
                doc.pending = true;
                doc.reveal(cx);
            });
        }
        let request = Rc::downgrade(self);
        if !Weak::ptr_eq(&request, &document.read(cx).request) {
            document.update(cx, |doc, _| {
                doc.request = request;
                doc.pending = true;
                doc.scroll = true;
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
    source: String,
    request: Weak<Find>,
    /// The mark has to be placed in the text shown now.
    pending: bool,
    /// Only a jump scrolls. Later text must not fight the reader.
    scroll: bool,
    /// Behind the match and of its letters, which are inverted as in the beta.
    colors: (Hsla, Hsla),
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
            let (behind, letters) = self.colors;
            let mark = RangeHighlight::new(range.clone(), behind).with_foreground(letters);
            if state.set_range_highlights([mark], cx).is_ok() && std::mem::take(&mut self.scroll) {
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

fn part_of(query: &str, mut nth: u32, blocks: &[Block]) -> Option<(usize, u32)> {
    for (index, block) in blocks.iter().enumerate() {
        let (count, markdown) = match block {
            Block::Markdown(text) => (find_count(text, query), true),
            // The search leaves out the label of a picture.
            Block::Image { .. } => (0, false),
            Block::Page { label, .. } | Block::Audio { label, .. } | Block::File { label, .. } => {
                let found = (0..).take_while(|&n| occurrence(label, query, n).is_some());
                (found.count(), false)
            }
        };
        let count = u32::try_from(count).ok()?;
        if nth < count {
            return markdown.then_some((index, nth));
        }
        nth -= count;
    }
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_match_beside_a_card_belongs_to_its_own_markdown() {
        let text = "Plan the **plan**.\n\n[The plan](docs/plan.md)\n\nThen plan again.";
        let blocks = crate::links::cards(text, "/work").unwrap();
        let part = |nth| super::part_of("plan", nth, &blocks);
        assert_eq!(part(0), Some((0, 0)));
        assert_eq!(part(1), Some((0, 1)));
        // The card draws its label itself.
        assert_eq!(part(2), None);
        assert_eq!(part(3), Some((2, 0)));
        assert_eq!(part(4), None);
    }

    #[test]
    fn exact_displayed_range_after_a_hard_break_and_a_case_width_change() {
        let text = "Doesn’t\nfit\nDOESN’T   fit and K doesn’t fit";
        let range = super::occurrence(text, "doesn't fit", 1).unwrap();
        assert_eq!(&text[range], "doesn’t fit");
        assert!(super::occurrence(text, "doesn't fit", 2).is_none());
    }
}
