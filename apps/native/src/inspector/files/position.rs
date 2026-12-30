//! Keep a source line across a refresh without retaining the previous file.
use super::{Location, Page};
use crate::inspector::{Screen, tabs::FileLink};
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

    pub(in crate::inspector) fn position_source(
        &mut self,
        page: &mut Page,
        link: Option<FileLink>,
    ) {
        let anchor = self.source_anchor.take();
        let Location::File { line, end_line, .. } = self.location else {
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
        // Paging moves the viewport, while the original link still owns
        // the highlighted range and the external editor destination.
        let mut reveal = line.and_then(|target| {
            page.rows
                .iter()
                .position(|r| r.note.parse::<u32>().ok() == Some(target))
        });
        if line.is_some_and(|target| target > number) && page.next.is_none() {
            reveal = Some(index);
            notice(
                page,
                &format!("The requested line is past the end of the file. Showing line {number}."),
            );
        }
        if let Some(start) = link.map(|p| p.line).or(line) {
            let end = link.map_or(end_line, |p| p.end_line).unwrap_or(start);
            if start > number && page.next.is_none() {
                page.highlight = Some(index..page.rows.len());
            } else if let Some(first) = page.rows.iter().position(|row| {
                row.note
                    .parse::<u32>()
                    .is_ok_and(|n| (start..=end).contains(&n))
            }) {
                // Continuation rows of a long source line have no number.
                let count = page.rows[first..]
                    .iter()
                    .take_while(|row| row.note.parse::<u32>().map_or(true, |n| n <= end))
                    .count();
                page.highlight = Some(first..first + count);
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
            && let Some(target) = reveal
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
            end_line: None,
            column: None,
        })
    }

    #[test]
    fn linked_range_survives_paging_and_covers_continuations_up_to_eof() {
        let link = FileLink {
            line: 23,
            column: None,
            end_line: Some(45),
        };
        let mut screen = file(Some(23));
        let mut first = source(
            Page::new("sample"),
            format!("before\n{}\nafter", "x".repeat(5000)),
            22,
            24,
            false,
            false,
        );
        screen.position_source(&mut first, Some(link));
        assert_eq!(first.highlight, Some(1..4));
        let mut next = file(Some(44));
        let mut page = source(Page::new("sample"), "a\nb\nc".into(), 44, 46, false, false);
        next.position_source(&mut page, Some(link));
        assert_eq!(page.highlight, Some(0..2));
        let mut shorter = source(Page::new("sample"), "a\nb".into(), 29, 30, true, false);
        next.position_source(&mut shorter, Some(link));
        assert_eq!(shorter.highlight, Some(0..2));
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
        screen.position_source(&mut page, None);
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
        screen.position_source(&mut first, None);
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
        screen.position_source(&mut last, None);
        assert_eq!(last.highlight, Some(1..3));
        assert!(last.notice.contains("Only part"));
        assert!(last.notice.contains("Showing line 502."));
    }
}
