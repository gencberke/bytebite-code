//! Keep a source line across a refresh without retaining the previous file.
use super::{Location, Page};
use crate::inspector::{Screen, source::Source, tabs::FileLink};
use gpui::ScrollStrategy;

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
        if !matches!(self.location, Location::File { .. }) || self.reads_markdown() {
            return;
        }
        // The text can be gone already. Then the line from before stays.
        let Some(row) = self.top_row().filter(|_| self.rows() > 0) else {
            return;
        };
        // A removed line has no number. The next line that is there stands in.
        self.source_anchor = (row..self.rows()).find_map(|row| self.number_at(row));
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
        let Some(source) = page.source.clone() else {
            return;
        };
        let Some(number) = source.last_number() else {
            return;
        };
        let row =
            |source: &Source, number| Some(source.row(source.find(number)?, self.show_changes));
        let last = row(&source, number).unwrap_or_default();
        // Paging moves the viewport, while the original link still owns
        // the highlighted range and the external editor destination.
        let mut reveal = line.and_then(|target| row(&source, target));
        if line.is_some_and(|target| target > number) && page.next.is_none() {
            reveal = Some(last);
            notice(
                page,
                &format!("The requested line is past the end of the file. Showing line {number}."),
            );
        }
        if let Some(start) = link.map(|p| p.line).or(line) {
            let end = link.map_or(end_line, |p| p.end_line).unwrap_or(start);
            page.highlight = if start > number && page.next.is_none() {
                Some(number..=number)
            } else {
                Some(start..=end)
            };
        }
        if page.next.is_none() && anchor.is_some_and(|line| line > number) {
            notice(
                page,
                "The file is shorter now. Moved to the last available line.",
            );
            self.scroll
                .scroll_to_item_strict(last, ScrollStrategy::Center);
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
    fn linked_range_survives_paging() {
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
        assert_eq!(first.highlight, Some(23..=45));
        let mut next = file(Some(44));
        let mut page = source(Page::new("sample"), "a\nb\nc".into(), 44, 46, false, false);
        next.position_source(&mut page, Some(link));
        assert_eq!(page.highlight, Some(23..=45));
        let mut shorter = source(Page::new("sample"), "a\nb".into(), 29, 30, true, false);
        next.position_source(&mut shorter, Some(link));
        assert_eq!(shorter.highlight, Some(23..=45));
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
        // The linked line is further on, so none of these lines is marked.
        let linked = first.highlight.as_ref().unwrap();
        assert!((501..=502).all(|number| !linked.contains(&number)));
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
        assert_eq!(last.highlight, Some(502..=502));
        assert!(last.notice.contains("Only part"));
        assert!(last.notice.contains("Showing line 502."));
    }
}
