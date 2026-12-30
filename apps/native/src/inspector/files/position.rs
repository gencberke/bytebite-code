//! Keep a source line across a refresh without retaining the previous file.
use super::{Location, Page};
use crate::inspector::Screen;
use gpui::{ScrollStrategy, px};

fn source_page(page: &Page) -> bool {
    page.code && page.document.is_none() && page.rows.first().is_some_and(|row| row.cells.is_none())
}

fn notice(page: &mut Page, message: &str) {
    if !page.notice.is_empty() {
        page.notice.push(' ');
    }
    page.notice.push_str(message);
}

impl Screen {
    // release_wrapped has already transferred the visible row to the scroll
    // handle. A parked tab may be cleared twice before its next successful read.
    pub(in crate::inspector) fn remember_source_anchor(&mut self) {
        if !matches!(self.location, Location::File { .. })
            || !source_page(&self.page)
            || self.page.preview_markdown
        {
            return;
        }
        let scroll = self.scroll.0.borrow();
        let index = if let Some(target) = scroll.deferred_scroll_to_item {
            target.item_index
        } else if let Some(size) = scroll.last_item_size.filter(|s| s.item.height > px(0.)) {
            (-scroll.base_handle.offset().y / size.item.height).floor() as usize
        } else {
            return;
        };
        // A long line may span several rows. Only its first row has a number.
        self.source_anchor = self.page.rows[..=index.min(self.page.rows.len() - 1)]
            .iter()
            .rev()
            .find_map(|r| r.note.parse().ok());
    }

    pub(in crate::inspector) fn position_source(&mut self, page: &mut Page) {
        let anchor = self.source_anchor.take();
        let Location::File { line, .. } = self.location else {
            return;
        };
        if !source_page(page) {
            return;
        }
        let last = page
            .rows
            .iter()
            .enumerate()
            .rev()
            .find_map(|(i, row)| row.note.parse::<u32>().ok().map(|n| (i, n)));
        let Some((index, number)) = last else { return };
        if let Some(target) = line {
            if target > number && page.next.is_none() {
                page.highlight = Some(index);
                notice(
                    page,
                    &format!(
                        "The requested line is past the end of the file. Showing line {number}."
                    ),
                );
            } else {
                page.highlight = page
                    .rows
                    .iter()
                    .position(|row| row.note.parse::<u32>().ok() == Some(target));
            }
        }
        if page.next.is_none() && anchor.is_some_and(|line| line > number) {
            notice(
                page,
                "The file is shorter now. Moved to the last available line.",
            );
            self.scroll
                .scroll_to_item_strict(index, ScrollStrategy::Center);
        } else if self.reveal
            && let Some(target) = page.highlight
        {
            self.scroll.scroll_to_item(target, ScrollStrategy::Center);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inspector::{files::source, tabs::clear_body};

    fn file(line: Option<u32>) -> Screen {
        Screen::new(Location::File {
            path: "sample".into(),
            line,
            column: None,
        })
    }

    #[test]
    fn refresh_recovers_a_wrapped_continuation_after_the_file_shrinks() {
        let mut screen = file(None);
        screen.wrap = true;
        screen.page = source(
            Page::new("sample"),
            format!("first\nsecond\n{}", "x".repeat(5000)),
            1,
            3,
            true,
            false,
        );
        screen.scroll.scroll_to_item(3, ScrollStrategy::Top);
        screen.mount_wrapped();
        clear_body(&mut screen);
        clear_body(&mut screen);
        let mut page = source(
            Page::new("sample"),
            "first\nsecond".into(),
            1,
            2,
            true,
            false,
        );
        screen.position_source(&mut page);
        assert!(page.notice.contains("shorter now"));
        screen.page = page;
        screen.mount_wrapped();
        assert_eq!(
            screen
                .wrapped
                .as_ref()
                .unwrap()
                .logical_scroll_top()
                .item_ix,
            1
        );
    }

    #[test]
    fn a_window_boundary_is_not_eof_and_clamping_preserves_the_partial_line_warning() {
        let mut screen = file(Some(900));
        screen.reveal = true;
        let mut first = source(Page::new("sample"), "a\nb".into(), 501, 502, false, false);
        screen.position_source(&mut first);
        assert_eq!(first.highlight, None);
        assert_eq!(first.next, Some(503));
        assert!(first.notice.is_empty());
        let mut last = source(
            Page::new("sample"),
            format!("a\n{}", "b".repeat(5000)),
            501,
            502,
            true,
            true,
        );
        last.notice = "Only part of a long line is shown.".into();
        screen.position_source(&mut last);
        assert_eq!(last.highlight, Some(1));
        assert!(last.notice.contains("Only part"));
        assert!(last.notice.contains("Showing line 502."));
    }
}
