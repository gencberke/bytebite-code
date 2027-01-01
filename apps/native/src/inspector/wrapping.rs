//! Soft wraps change layout only. Both lists use the same row indices and
//! selectable text.
use super::{Location, Screen};
use gpui::{ListAlignment, ListOffset, ListState, ScrollStrategy, px};

impl Screen {
    pub(super) fn can_wrap(&self) -> bool {
        matches!(self.location, Location::File { .. }) && self.rows() > 0
    }

    // Preserve the source row, not the pixel offset, when the line height changes.
    // A parked tab only needs the deferred position, never the measured list.
    pub(super) fn release_wrapped(&mut self) {
        if let Some(state) = self.wrapped.take() {
            self.scroll
                .scroll_to_item_strict(state.logical_scroll_top().item_ix, ScrollStrategy::Top);
        }
    }

    /// The first row in sight, or none before the list was laid out.
    pub(super) fn top_row(&self) -> Option<usize> {
        let scroll = self.scroll.0.borrow();
        if let Some(target) = scroll.deferred_scroll_to_item {
            return Some(target.item_index);
        }
        // `item` is the size of the viewport, `contents` of all rows together.
        let height = scroll.last_item_size?.contents.height;
        let row = height / self.rows().max(1) as f32;
        // A row at the very top must not round down to the one before it.
        (row > px(0.)).then(|| (-scroll.base_handle.offset().y / row + 0.01).max(0.) as usize)
    }

    pub(super) fn mount_wrapped(&mut self) {
        let count = self.rows();
        if count == 0 {
            return;
        }
        let index = self.top_row().unwrap_or(0);
        // GPUI measures a row when it is drawn. Until then it is as high as a
        // row that does not wrap, so that a scroll can reach it.
        let row = self.scroll.0.borrow().last_item_size;
        let row = row.map_or(px(20.), |size| size.contents.height / count.max(1) as f32);
        let list = ListState::new(count, ListAlignment::Top, px(80.)).with_uniform_item_height(row);
        list.scroll_to(ListOffset {
            item_ix: index.min(count - 1),
            offset_in_item: px(0.),
        });
        self.wrapped = Some(list);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inspector::{Page, source::Source};
    use gpui::{ItemSize, point, size};

    fn source(text: &str, lines: u32) -> Page {
        let mut page = Page::new("notes.txt");
        let source = Source::new("notes.txt", text.to_owned().into(), (1, lines), false, None);
        page.source = Some(std::sync::Arc::new(source));
        page
    }

    #[test]
    fn wrapping_keeps_the_row_the_reader_scrolled_to() {
        let mut screen = Screen::new(Location::File {
            path: "notes.txt".into(),
            line: None,
            end_line: None,
            column: None,
        });
        screen.page = source(&"text\n".repeat(100), 100);
        screen.wrap = true;
        {
            let mut scroll = screen.scroll.0.borrow_mut();
            scroll.last_item_size = Some(ItemSize {
                item: size(px(400.), px(600.)),
                contents: size(px(400.), px(2000.)),
            });
            scroll.base_handle.set_offset(point(px(0.), px(-1000.)));
        }
        screen.mount_wrapped();
        let list = screen.wrapped.as_ref().unwrap();
        assert_eq!(list.logical_scroll_top().item_ix, 50);
        screen.wrapped = None;
        screen.remember_source_anchor();
        assert_eq!(screen.source_anchor, Some(51));
    }

    #[test]
    fn wrapping_preserves_source_identity_and_restores_the_visible_row_on_return() {
        let mut screen = Screen::new(Location::File {
            path: "notes.txt".into(),
            line: None,
            end_line: None,
            column: None,
        });
        let original = "  e\u{301} 👩‍💻\t漢字 ".repeat(90);
        screen.page = source(&format!("header\n{original}\nfooter"), 3);
        screen.wrap = true;
        screen.scroll.scroll_to_item(1, ScrollStrategy::Center);
        screen.mount_wrapped();
        let list = screen.wrapped.as_ref().unwrap();
        assert_eq!(list.logical_scroll_top().item_ix, 1);
        assert_eq!(list.item_count(), 3);
        list.scroll_to(ListOffset {
            item_ix: 2,
            offset_in_item: px(5.),
        });
        screen.release_wrapped();
        screen.mount_wrapped();
        assert_eq!(
            screen
                .wrapped
                .as_ref()
                .unwrap()
                .logical_scroll_top()
                .item_ix,
            2
        );
        let line = &screen.page.source.as_ref().unwrap().code.lines[1];
        assert_eq!(line.text().as_ref(), original);
        assert_eq!(line.number, Some(2));
    }
}
