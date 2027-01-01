//! Soft wraps change layout only. Both lists use the same row indices,
//! selectable text and copy actions.
use super::{Inspector, Location, Screen};
#[cfg(feature = "driver")]
use gpui::InteractiveElement;
use gpui::{Context, ListAlignment, ListOffset, ListState, ScrollStrategy, px};
use gpui_component::{
    Selectable, Sizable,
    button::{Button, ButtonVariants},
};

impl Screen {
    pub(super) fn can_wrap(&self) -> bool {
        let page = &self.page;
        matches!(self.location, Location::File { .. })
            && page.code
            && page.document.is_none()
            && page.rows.first().is_some_and(|row| row.cells.is_none())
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
        let row = height / self.page.rows.len().max(1) as f32;
        // A row at the very top must not round down to the one before it.
        (row > px(0.)).then(|| (-scroll.base_handle.offset().y / row + 0.01).max(0.) as usize)
    }

    pub(super) fn mount_wrapped(&mut self) {
        if !self.wrap || !self.can_wrap() {
            return;
        }
        let index = self.top_row().unwrap_or(0);
        let count = self.page.rows.len();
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

impl Inspector {
    pub(super) fn wrap_button(&self, cx: &Context<Self>) -> Button {
        let generation = self.generation;
        let button = Button::new("wrap-lines");
        #[cfg(feature = "driver")]
        let button = button.key_context("DriverWrapLines");
        button
            .small()
            .ghost()
            .label("Wrap lines")
            .selected(self.screen.wrap)
            .toggled(self.screen.wrap)
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.generation != generation || !this.screen.can_wrap() {
                    return;
                }
                let screen = &mut this.screen;
                screen.wrap = !screen.wrap;
                if screen.wrap {
                    screen.mount_wrapped();
                } else {
                    screen.release_wrapped();
                }
                cx.notify();
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inspector::{Action, Page};
    use gpui::{ItemSize, point, size};

    #[test]
    fn wrapping_keeps_the_row_the_reader_scrolled_to() {
        let mut screen = Screen::new(Location::File {
            path: "notes.txt".into(),
            line: None,
            end_line: None,
            column: None,
        });
        let mut page = Page::new("notes.txt");
        page.code = true;
        for line in 1..=100 {
            page.source_line("text", line.to_string());
        }
        screen.page = page;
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
        let mut page = Page::new("notes.txt");
        page.code = true;
        let original = "  e\u{301} 👩‍💻\t漢字 ".repeat(90);
        page.source_line("header", "1".into());
        page.source_line(&original, "2".into());
        page.source_line("footer", "3".into());
        screen.page = page;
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
        let row = &screen.page.rows[1];
        assert_eq!(row.text, original);
        assert_eq!(row.note, "2");
        assert!(matches!(row.action, Some(Action::Copy)));
    }
}
