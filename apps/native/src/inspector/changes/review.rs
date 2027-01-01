//! Selecting lines of a diff with the pointer or the keyboard.
use super::{patch::Excerpt, sections::Body};
use crate::inspector::Inspector;
use gpui::{Context, KeyDownEvent, Window};

#[derive(Clone, Copy)]
pub(super) struct Range {
    anchor: usize,
    head: usize,
    dragging: bool,
}

impl Range {
    pub fn contains(self, index: usize) -> bool {
        (self.anchor.min(self.head)..=self.anchor.max(self.head)).contains(&index)
    }
}

impl Body {
    pub fn select(&mut self, head: usize, extend: bool, dragging: bool) {
        let anchor = self.range.filter(|_| extend).map_or(head, |r| r.anchor);
        self.range = Some(Range {
            anchor,
            head,
            dragging,
        });
    }

    /// The selected lines around `line`, or only that one when the selection is
    /// somewhere else.
    fn quote(&self, line: usize) -> Result<Excerpt, &'static str> {
        let range = self.range.filter(|range| range.contains(line));
        let (from, to) = range.map_or((line, line), |r| {
            (r.anchor.min(r.head), r.anchor.max(r.head))
        });
        self.diff.excerpt(from..=to)
    }
}

impl Inspector {
    /// Lines stay readable in an archived session, but nothing can take a comment.
    pub(super) fn can_comment(&self) -> bool {
        self.error.is_none()
            && self
                .session
                .as_ref()
                .is_some_and(|session| !session.archived)
    }

    pub(super) fn press_line(
        &mut self,
        file: usize,
        line: usize,
        extend: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(body) = self.screen.changes.bodies.get_mut(&file) else {
            return;
        };
        let Some(line) = body.diff.owner(line) else {
            return;
        };
        body.select(line, extend, true);
        body.focus.focus(window, cx);
        self.screen.page.notice.clear();
        cx.notify();
    }

    pub(super) fn drag_line(&mut self, file: usize, line: usize, cx: &mut Context<Self>) {
        let Some(body) = self.screen.changes.bodies.get_mut(&file) else {
            return;
        };
        if let Some(line) = body.diff.owner(line)
            && body.range.is_some_and(|r| r.dragging && r.head != line)
        {
            body.select(line, true, true);
            cx.notify();
        }
    }

    pub(super) fn release_lines(&mut self, file: usize) {
        if let Some(body) = self.screen.changes.bodies.get_mut(&file)
            && let Some(range) = &mut body.range
        {
            range.dragging = false;
        }
    }

    pub(super) fn comment_on_line(
        &mut self,
        file: usize,
        line: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editor.is_some() || !self.can_comment() {
            // The one being written shows again.
            cx.notify();
            return;
        }
        let Some(body) = self.screen.changes.bodies.get_mut(&file) else {
            return;
        };
        let Some(line) = body.diff.owner(line) else {
            return;
        };
        match body.quote(line) {
            Ok(excerpt) => {
                body.range = None;
                let (file, focus) = (body.diff.file.clone(), body.focus.clone());
                self.screen.page.notice.clear();
                self.write_comment(file, Some(excerpt), focus, window, cx);
            }
            Err(message) => {
                self.screen.page.notice = message.into();
                cx.notify();
            }
        }
    }

    pub(super) fn diff_key_down(
        &mut self,
        file: usize,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mods = event.keystroke.modifiers;
        if mods.platform || mods.control || mods.alt || !self.can_comment() {
            return;
        }
        let Some(body) = self.screen.changes.bodies.get_mut(&file) else {
            return;
        };
        let diff = &body.diff;
        // A patch with lines always starts with a numbered one.
        let Some(first) = diff.owner(0) else {
            return;
        };
        let head = body.range.map(|r| r.head);
        let target = match (event.keystroke.key.as_str(), head) {
            ("escape", None) => return,
            ("escape", Some(_)) => None,
            ("enter", Some(head)) => {
                window.prevent_default();
                cx.stop_propagation();
                if !event.is_held {
                    self.comment_on_line(file, head, window, cx);
                }
                return;
            }
            ("space", Some(head)) => Some(head),
            ("home" | "enter" | "space", _) | ("up" | "down", None) => Some(first),
            ("end", _) => diff.before(diff.lines.len()),
            ("up", Some(head)) => Some(diff.before(head).unwrap_or(head)),
            ("down", Some(head)) => Some(diff.after(head).unwrap_or(head)),
            _ => return,
        };
        window.prevent_default();
        cx.stop_propagation();
        match target {
            Some(line) => {
                body.select(line, mods.shift, false);
                body.reveal(line);
                self.screen.changes.reveal(file);
            }
            None => body.range = None,
        }
        self.screen.page.notice.clear();
        cx.notify();
    }
}
