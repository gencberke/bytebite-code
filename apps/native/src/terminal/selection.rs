//! Selection coordinates refer to this viewport. Invalidate them when the
//! screen moves rather than copying unrelated text from the same cells.
use super::*;

type Position = (u16, u16);

#[derive(Clone, Copy)]
pub(super) struct Selection {
    start: Position,
    end: Position,
    dragging: bool,
}

impl Selection {
    pub(super) fn start(at: Position) -> Self {
        Self {
            start: at,
            end: at,
            dragging: true,
        }
    }
    pub(super) fn extend(&mut self, at: Position) -> bool {
        if !self.dragging || at == self.end {
            return false;
        }
        self.end = at;
        true
    }
    pub(super) fn finish(&mut self) {
        self.dragging = false;
    }
    pub(super) fn nonempty(&self) -> bool {
        self.start != self.end
    }
    pub(super) fn contains(&self, at: Position) -> bool {
        (self.start.min(self.end)..self.start.max(self.end)).contains(&at)
    }
    fn text(&self, screen: &vt100::Screen) -> String {
        let ((r, c), (r2, c2)) = (self.start.min(self.end), self.start.max(self.end));
        screen.contents_between(r, c, r2, c2)
    }
}

pub(super) fn boundary(
    point: Point<Pixels>,
    origin: Point<Pixels>,
    width: f32,
    height: f32,
    screen: &vt100::Screen,
) -> Position {
    let (rows, cols) = screen.size();
    let r = ((f32::from(point.y - origin.y) / height).floor() as u16).min(rows - 1);
    let mut c = ((f32::from(point.x - origin.x) / width).round() as u16).min(cols);
    if c > 0
        && c < cols
        && screen
            .cell(r, c)
            .is_some_and(|cell| cell.is_wide_continuation())
    {
        c += 1;
    }
    (r, c)
}

impl Terminal {
    pub(super) fn copy(&self, selection_only: bool, cx: &mut Context<Self>) {
        let Some(p) = &self.pane else { return };
        let screen = p.parser.screen();
        let text = if let Some(selection) = p.selection.filter(Selection::nonempty) {
            selection.text(screen)
        } else if selection_only {
            return;
        } else {
            screen.contents()
        };
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Selection;
    #[test]
    fn reverse_drag_copies_wrapped_cells_without_inventing_line_breaks() {
        let mut parser = vt100::Parser::new(3, 4, 3);
        parser.process(b"abcde\r\nxy");
        let mut selection = Selection::start((2, 1));
        assert!(selection.extend((0, 1)));
        selection.finish();
        assert!(!selection.extend((2, 2)));
        assert_eq!(selection.text(parser.screen()), "bcde\nx");
    }
}
