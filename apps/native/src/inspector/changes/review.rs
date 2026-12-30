use super::{Action, Page, Point, Row, Selection, Style};
use crate::inspector::{Inspector, Location};
use gpui::{Context, KeyDownEvent, Window, prelude::*};

#[derive(Clone, Copy)]
pub(in crate::inspector) struct Range {
    anchor: usize,
    pub head: usize,
    pub dragging: bool,
}

impl Range {
    pub(in crate::inspector) fn contains(self, index: usize) -> bool {
        (self.anchor.min(self.head)..=self.anchor.max(self.head)).contains(&index)
    }
}

impl Row {
    fn point(&self) -> Option<Point> {
        match self.action {
            Some(Action::Comment(point)) => Some(point),
            _ => None,
        }
    }
}

impl Point {
    fn label(self) -> String {
        match (self.old, self.next) {
            (Some(old), None) => format!("−{old}"),
            (None, Some(next)) => format!("+{next}"),
            (_, Some(next)) => next.to_string(),
            _ => unreachable!(),
        }
    }
}

impl Page {
    pub(in crate::inspector) fn select_diff(&mut self, head: usize, extend: bool, dragging: bool) {
        let anchor = self
            .diff_range
            .filter(|_| extend)
            .map_or(head, |r| r.anchor);
        self.diff_range = Some(Range {
            anchor,
            head,
            dragging,
        });
        self.notice.clear();
    }

    // Resolve only displayed rows of this page. A refresh replaces the entire
    // page, while an open editor owns its excerpt independently.
    pub(in crate::inspector) fn excerpt(&self, index: usize) -> Result<Selection, &'static str> {
        const INVALID: &str = "Select lines in one patch section.";
        let range = self.diff_range.filter(|r| r.contains(index));
        let (start, end) = range.map_or((index, index), |r| {
            (r.anchor.min(r.head), r.anchor.max(r.head))
        });
        let rows = self.rows.get(start..=end).ok_or(INVALID)?;
        let first = rows[0].point().ok_or(INVALID)?;
        let last = rows[rows.len() - 1].point().ok_or(INVALID)?;
        if first.section != last.section
            || self.title.encode_utf16().count() > 2048
            || self.title.contains(['\n', '\r', '\0'])
        {
            return Err(INVALID);
        }
        let mut diff = String::new();
        for part in rows.split(|r| matches!(r.style, Style::Hunk)) {
            let Some(point) = part.iter().find_map(Row::point) else {
                continue;
            };
            let mut old = None;
            let mut next = None;
            let mut old_count = 0;
            let mut next_count = 0;
            for p in part.iter().filter_map(Row::point) {
                if let Some(n) = p.old {
                    old.get_or_insert(n);
                    old_count += 1;
                }
                if let Some(n) = p.next {
                    next.get_or_insert(n);
                    next_count += 1;
                }
            }
            if !diff.is_empty() {
                diff.push('\n');
            }
            diff.push_str(&format!(
                "@@ -{},{old_count} +{},{next_count} @@",
                old.unwrap_or(point.anchors.0),
                next.unwrap_or(point.anchors.1)
            ));
            for row in part.iter().filter(|r| r.point().is_some()) {
                diff.push('\n');
                diff.push_str(&row.text);
            }
        }
        if diff.encode_utf16().count() > 32_000 {
            return Err("Select a shorter excerpt (up to 32,000 characters).");
        }
        Ok(Selection {
            path: self.title.clone(),
            layer: self.subtitle.clone(),
            section: first.section,
            label: if start == end {
                first.label()
            } else {
                format!("{}–{}", first.label(), last.label())
            },
            diff,
            patch_id: self.patch_id.ok_or(INVALID)?,
        })
    }
}

impl Selection {
    pub(in crate::inspector) fn matches_page(&self, page: &Page) -> bool {
        page.title == self.path
            && page.subtitle == self.layer
            && page.patch_id == Some(self.patch_id)
    }
}

impl Inspector {
    pub(in crate::inspector) fn can_review_diff(&self) -> bool {
        !self.loading
            && self.error.is_none()
            && self.screen.page.patch_id.is_some()
            && self.editor.is_none()
            && self
                .session
                .as_ref()
                .is_some_and(|session| !session.archived)
    }

    pub(in crate::inspector) fn focus_diff(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = &mut self.screen.page;
        if page.diff_range.is_none()
            && let Some(first) = page.rows.iter().position(|r| r.point().is_some())
        {
            page.select_diff(first, false, false);
            self.reveal_diff(first);
        }
        self.diff_focus.focus(window, cx);
        cx.notify();
    }

    fn reveal_diff(&self, index: usize) {
        if let Some(list) = &self.screen.wrapped {
            list.scroll_to_reveal_item(index);
        } else {
            self.screen
                .scroll
                .scroll_to_item(index, gpui::ScrollStrategy::Nearest);
        }
    }

    pub(in crate::inspector) fn diff_body(
        &self,
        body: gpui::Div,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        if !self.can_review_diff() {
            return body.into_any_element();
        }
        let stop =
            |this: &mut Self, _: &gpui::MouseUpEvent, _: &mut Window, _: &mut Context<Self>| {
                if let Some(range) = &mut this.screen.page.diff_range {
                    range.dragging = false;
                }
            };
        body.id("review-diff")
            .track_focus(&self.diff_focus)
            .aria_label("Diff lines. Shift and arrow keys select a range. Enter to comment.")
            .on_key_down(cx.listener(Self::diff_key_down))
            .on_mouse_up(gpui::MouseButton::Left, cx.listener(stop))
            .on_mouse_up_out(gpui::MouseButton::Left, cx.listener(stop))
            .into_any_element()
    }

    pub(in crate::inspector) fn diff_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mods = event.keystroke.modifiers;
        if mods.platform
            || mods.control
            || mods.alt
            || !self.can_review_diff()
            || !matches!(self.screen.location, Location::Diff(_))
        {
            return;
        }
        let page = &mut self.screen.page;
        let rows = &page.rows;
        let Some(first) = rows.iter().position(|row| row.point().is_some()) else {
            return;
        };
        let current = page.diff_range.map_or(first, |r| r.head);
        let key = event.keystroke.key.as_str();
        let target = match key {
            "home" => first,
            "end" => rows
                .iter()
                .rposition(|row| row.point().is_some())
                .unwrap_or(current),
            "up" => rows[..current]
                .iter()
                .rposition(|row| row.point().is_some())
                .unwrap_or(current),
            "down" => rows
                .iter()
                .enumerate()
                .skip(current + 1)
                .find(|(_, row)| row.point().is_some())
                .map_or(current, |(i, _)| i),
            "escape" | "enter" => current,
            _ => return,
        };
        cx.stop_propagation();
        window.prevent_default();
        match key {
            "escape" => {
                page.diff_range = None;
                page.notice.clear();
            }
            "enter" if page.diff_range.is_none() => self.focus_diff(window, cx),
            "enter" => {
                if !event.is_held {
                    self.activate(current, window, cx);
                }
            }
            _ => {
                if mods.shift && page.diff_range.is_none() {
                    page.select_diff(first, false, false);
                }
                page.select_diff(target, mods.shift, false);
                self.reveal_diff(target);
            }
        }
        cx.notify();
    }
}
