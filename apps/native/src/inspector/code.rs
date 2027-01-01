//! Code as Files and the conversation's edits both show it. A wrapped line
//! hangs under its own code, its indent carries thin guides, and a changed line
//! has a bar at its edge. Only the rows that are drawn are laid out.
use crate::{
    message::syntax::{self, Token},
    theme::Palette,
};
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Div, Element, ElementId, GlobalElementId, Hitbox,
    HitboxBehavior, InspectorElementId, IntoElement, LayoutId, Pixels, SharedString, Style,
    StyledText, Subscription, TextLayout, TextRun, TextStyle, WhiteSpace, Window, div, fill, point,
    prelude::*, px, size,
};
use gpui_base::{TextSelectionHandle, TextSelectionRegistration, TextSelectionRun};
use std::{cell::RefCell, ops::Range, rc::Rc};

/// Never ask the text shaper for a megabyte-long source line.
const CHUNK: usize = 4096;
/// More text than this keeps one color, so that opening it stays quick.
const COLORED: usize = 256 * 1024;
/// Code narrower than this wraps to the edge, or a deep indent leaves no room.
const ROOM: f32 = 96.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Added,
    Removed,
}

/// One drawn line. A very long source line has several.
#[derive(Clone, Debug, Default)]
pub struct CodeLine {
    text: SharedString,
    /// None for a removed line, which is no longer in the file, and for the
    /// rest of a very long one.
    pub number: Option<u32>,
    pub change: Option<Change>,
    /// Lines that were left out stand here.
    pub gap: bool,
    /// The rest of a very long line, which the row before it began.
    pub rest: bool,
    tokens: Vec<(Range<usize>, Token)>,
    /// Thin lines that show how deep the code is indented.
    guides: u16,
}

impl CodeLine {
    pub fn text(&self) -> &SharedString {
        &self.text
    }
}

/// One step of a text's indent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Indent {
    Two,
    Four,
    Tab,
}

impl Indent {
    fn of<'a>(lines: impl Iterator<Item = &'a str>) -> Self {
        let mut two = false;
        for line in lines {
            if line.starts_with('\t') {
                return Self::Tab;
            }
            two |= leading(line) == 2;
        }
        if two { Self::Two } else { Self::Four }
    }

    fn text(self) -> &'static str {
        match self {
            Self::Two => "  ",
            Self::Four => "    ",
            Self::Tab => "\t",
        }
    }

    fn depth(self, line: &str) -> u16 {
        let lead = leading(line);
        let steps = match self {
            Self::Two => lead.div_ceil(2),
            Self::Four => lead.div_ceil(4),
            Self::Tab => line.bytes().take_while(|b| *b == b'\t').count(),
        };
        steps.min(64) as u16
    }
}

fn leading(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// Lines ready to draw.
pub struct Code {
    pub lines: Vec<CodeLine>,
    /// Digits of the widest number, at least two.
    pub digits: usize,
    pub indent: Indent,
    prose: bool,
}

/// The colors of a text, taken line by line.
struct Colors {
    tokens: Vec<(Range<usize>, Token)>,
    first: usize,
    at: usize,
}

impl Colors {
    fn read<'a>(path: &str, lines: impl Iterator<Item = &'a str> + Clone) -> Self {
        let size = lines.clone().map(|line| line.len() + 1).sum::<usize>();
        let tokens = if (1..=COLORED).contains(&size) {
            syntax::file_tokens(path, &lines.collect::<Vec<_>>().join("\n"))
        } else {
            Vec::new()
        };
        Self {
            tokens,
            first: 0,
            at: 0,
        }
    }

    /// The colors of a part of the current line.
    fn of(&mut self, part: Range<usize>) -> Vec<(Range<usize>, Token)> {
        let part = self.at + part.start..self.at + part.end;
        while (self.tokens.get(self.first)).is_some_and(|(span, _)| span.end <= part.start) {
            self.first += 1;
        }
        self.tokens[self.first..]
            .iter()
            .take_while(|(span, _)| span.start < part.end)
            .map(|(span, token)| {
                let (start, end) = (span.start.max(part.start), span.end.min(part.end));
                (start - part.start..end - part.start, *token)
            })
            .collect()
    }

    fn next(&mut self, line: &str) {
        self.at += line.len() + 1;
    }
}

/// What a line of the source is: its text, its number and how it changed.
pub type Source<'a> = (&'a str, Option<u32>, Option<Change>);

impl Code {
    /// `None` stands for lines that were left out.
    pub fn new<'a>(path: &str, source: impl IntoIterator<Item = Option<Source<'a>>>) -> Self {
        let source: Vec<_> = source.into_iter().collect();
        let indent = Indent::of(source.iter().flatten().map(|(text, ..)| *text));
        // Removed lines are text of their own. Read together, a quote that only
        // the old line opened would color the new one.
        let mut sides = [false, true].map(|gone| {
            let gone = gone.then_some(Change::Removed);
            let on = source
                .iter()
                .flatten()
                .filter(|(.., change)| (*change == Some(Change::Removed)) == gone.is_some());
            Colors::read(path, on.map(|(text, ..)| *text))
        });
        let mut lines = Vec::with_capacity(source.len());
        for entry in &source {
            let Some((text, number, change)) = *entry else {
                lines.push(CodeLine {
                    gap: true,
                    ..Default::default()
                });
                continue;
            };
            let colors = &mut sides[usize::from(change == Some(Change::Removed))];
            let mut from = 0;
            loop {
                let to = text.floor_char_boundary(from + CHUNK);
                lines.push(CodeLine {
                    text: text[from..to].to_owned().into(),
                    number: number.filter(|_| from == 0),
                    change,
                    gap: false,
                    rest: from > 0,
                    tokens: colors.of(from..to),
                    guides: 0,
                });
                from = to;
                if from >= text.len() {
                    break;
                }
            }
            colors.next(text);
        }
        guide(&mut lines, indent);
        let last = lines.iter().filter_map(|line| line.number).max();
        Self {
            digits: last.unwrap_or(0).to_string().len().max(2),
            lines,
            indent,
            prose: path
                .rsplit_once('.')
                .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("md")),
        }
    }

    pub fn gutter(&self, digit: Pixels) -> Pixels {
        digit * (self.digits + 2) as f32
    }

    /// One line in its row. `id` names its text, which can be selected.
    pub fn row(&self, at: usize, id: impl Into<ElementId>, look: Look) -> Div {
        let Look { p, gutter, .. } = look;
        let line = &self.lines[at];
        let number = div()
            .relative()
            .flex_none()
            .w(gutter)
            .pr(px(8.))
            .text_right()
            .text_color(if look.marked {
                p.foreground
            } else {
                p.chat_faint()
            });
        let row = div().relative().flex().w_full().min_h(line_height(p));
        if line.gap {
            return row.child(number.child("⋯"));
        }
        let wash = line.change.filter(|_| look.tinted).map(|change| {
            match change {
                Change::Added => p.diff_added_wash(),
                Change::Removed => p.diff_removed_wash(),
            }
            .0
        });
        let bar = line.change.map(|change| match change {
            Change::Added => p.diff_added(),
            Change::Removed => p.diff_removed(),
        });
        row.when_some(
            if look.marked { Some(p.hover) } else { wash },
            |row, color| row.bg(color),
        )
        .children(bar.map(|color| {
            div()
                .absolute()
                .left_0()
                .top_0()
                .bottom_0()
                .w(px(2.))
                .bg(color)
        }))
        .child(number.children(line.number.map(|number| number.to_string())))
        .child(
            div()
                .relative()
                .pl(px(8.))
                .pr(px(16.))
                .map(|code| {
                    if look.wrap {
                        code.flex_1().min_w_0().whitespace_normal()
                    } else {
                        code.flex_none().whitespace_nowrap()
                    }
                })
                .child(Hanging {
                    id: id.into(),
                    line: line.clone(),
                    indent: self.indent,
                    prose: self.prose,
                    p,
                }),
        )
    }
}

/// How the rows of one box are drawn.
#[derive(Clone, Copy)]
pub struct Look {
    pub p: Palette,
    pub gutter: Pixels,
    pub wrap: bool,
    /// The bar always says that a line changed. The wash comes on request.
    pub tinted: bool,
    /// A link or a comment points at this line.
    pub marked: bool,
}

pub fn line_height(p: Palette) -> Pixels {
    px((p.code_size * 20. / 12.).round())
}

/// A blank line goes on with the guides of the shallower line around it.
fn guide(lines: &mut [CodeLine], indent: Indent) {
    let blank = |line: &CodeLine| line.text.trim().is_empty();
    let mut above = 0;
    for line in lines.iter_mut() {
        if !blank(line) {
            above = indent.depth(&line.text);
        }
        line.guides = above;
    }
    let mut below = 0;
    for line in lines.iter_mut().rev() {
        if !blank(line) {
            below = line.guides;
        }
        line.guides = line.guides.min(below);
    }
}

/// What the text of a line keeps between frames.
struct Kept {
    handle: TextSelectionHandle,
    /// What is selected in the line, without a break where it wraps.
    selected: Rc<RefCell<String>>,
    // A drag changes the selection without a frame of its own.
    _refresh: Subscription,
}

/// Where a line breaks for the first time and how far the rest is indented.
struct Fold {
    at: usize,
    hang: Pixels,
}

struct Hanging {
    id: ElementId,
    line: CodeLine,
    indent: Indent,
    prose: bool,
    p: Palette,
}

/// The style of the text around the element, for the two passes of a layout.
#[derive(Clone)]
pub(super) struct Face {
    style: TextStyle,
    size: Pixels,
    height: Pixels,
}

impl Face {
    fn of(window: &Window) -> Self {
        let style = window.text_style();
        let size = style.font_size.to_pixels(window.rem_size());
        let height = window.pixel_snap(style.line_height.to_pixels(size.into(), window.rem_size()));
        Self {
            style,
            size,
            height,
        }
    }

    fn width(&self, text: &'static str, window: &Window) -> Pixels {
        let run = self.style.to_run(text.len());
        let lines = window
            .text_system()
            .shape_text(text.into(), self.size, &[run], None, None);
        lines
            .ok()
            .and_then(|lines| Some(lines.first()?.width()))
            .unwrap_or_default()
    }
}

impl Hanging {
    fn runs(&self, face: &Face, part: Range<usize>) -> Vec<TextRun> {
        let mut runs = Vec::new();
        let mut at = part.start;
        for (span, token) in &self.line.tokens {
            let span = span.start.max(at)..span.end.min(part.end);
            if span.start >= span.end {
                continue;
            }
            if span.start > at {
                runs.push(face.style.to_run(span.start - at));
            }
            let mut run = face.style.to_run(span.len());
            run.color = match token {
                Token::Comment => self.p.chat_faint(),
                token => token.color(self.p.dark),
            };
            runs.push(run);
            at = span.end;
        }
        if at < part.end {
            runs.push(face.style.to_run(part.end - at));
        }
        runs
    }

    fn rows(&self, face: &Face, part: Range<usize>, width: Pixels, window: &Window) -> usize {
        let text = SharedString::from(self.line.text[part.clone()].to_owned());
        let runs = self.runs(face, part);
        let lines = window
            .text_system()
            .shape_text(text, face.size, &runs, Some(width), None);
        lines.map_or(1, |lines| {
            lines.iter().map(|l| l.wrap_boundaries().len() + 1).sum()
        })
    }

    fn fold(&self, face: &Face, width: Pixels, window: &Window) -> Option<Fold> {
        let text = &self.line.text;
        let runs = self.runs(face, 0..text.len());
        let lines = window
            .text_system()
            .shape_text(text.clone(), face.size, &runs, Some(width), None)
            .ok()?;
        let line = lines.first()?;
        let first = line.wrap_boundaries().first()?;
        let shaped = &line.unwrapped_layout;
        let at = shaped
            .runs
            .get(first.run_ix)?
            .glyphs
            .get(first.glyph_ix)?
            .index;
        let lead = leading(text);
        let hang = shaped.x_for_index(lead)
            + if self.prose {
                px(0.)
            } else {
                face.width(self.indent.text(), window)
            };
        let hang = if width - hang < px(ROOM) {
            px(0.)
        } else {
            hang
        };
        (at > lead && at < text.len()).then_some(Fold { at, hang })
    }

    fn measure(&self, face: &Face, width: Option<Pixels>, window: &Window) -> gpui::Size<Pixels> {
        let whole = 0..self.line.text.len();
        let Some(width) = width.filter(|_| face.style.white_space == WhiteSpace::Normal) else {
            let text = self.line.text.clone();
            let runs = self.runs(face, whole);
            let lines = window
                .text_system()
                .shape_text(text, face.size, &runs, None, None);
            let width = lines
                .ok()
                .and_then(|lines| Some(lines.first()?.width()))
                .unwrap_or_default();
            return size(width.ceil(), face.height);
        };
        let rows = match self.fold(face, width, window) {
            Some(Fold { at, hang }) => 1 + self.rows(face, at..whole.end, width - hang, window),
            None => self.rows(face, whole, width, window),
        };
        size(width, face.height * rows as f32)
    }
}

/// A part of the text that is laid out on its own.
struct Piece {
    part: Range<usize>,
    bounds: Bounds<Pixels>,
    layout: TextLayout,
    element: AnyElement,
}

struct Placed {
    hitbox: Hitbox,
    pieces: Vec<Piece>,
    step: Pixels,
}

impl Element for Hanging {
    type RequestLayoutState = (TextSelectionHandle, Rc<RefCell<String>>, Face);
    type PrepaintState = Placed;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let text = self.line.text.clone();
        let (handle, selected) = window.with_element_state(id.unwrap(), |kept, window| {
            let kept: Kept = kept.unwrap_or_else(|| {
                let handle = TextSelectionHandle::new(text, cx);
                let selected = Rc::new(RefCell::new(String::new()));
                let copied = selected.clone();
                handle.copy_with(move |_| copied.borrow().clone(), cx);
                Kept {
                    _refresh: handle.refresh_window_on_change(window, cx),
                    handle,
                    selected,
                }
            });
            ((kept.handle.clone(), kept.selected.clone()), kept)
        });
        let face = Face::of(window);
        let (this, measured) = (
            Self {
                id: self.id.clone(),
                line: self.line.clone(),
                ..*self
            },
            face.clone(),
        );
        let layout =
            window.request_measured_layout(Style::default(), move |known, available, window, _| {
                let width = known.width.or(match available.width {
                    AvailableSpace::Definite(width) => Some(width),
                    _ => None,
                });
                this.measure(&measured, width, window)
            });
        (layout, (handle, selected, face))
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (_, _, face): &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Placed {
        let wraps = face.style.white_space == WhiteSpace::Normal;
        let fold = wraps
            .then(|| self.fold(face, bounds.size.width, window))
            .flatten();
        let end = self.line.text.len();
        let parts = match fold {
            Some(Fold { at, hang }) => vec![(0..at, point(px(0.), px(0.))), {
                (at..end, point(hang, face.height))
            }],
            None => vec![(0..end, point(px(0.), px(0.)))],
        };
        let pieces = parts
            .into_iter()
            .map(|(part, offset)| {
                let text = SharedString::from(self.line.text[part.clone()].to_owned());
                let text = StyledText::new(text).with_runs(self.runs(face, part.clone()));
                let layout = text.layout().clone();
                let mut element = text.into_any_element();
                let width = bounds.size.width - offset.x;
                let space = size(
                    if wraps {
                        AvailableSpace::Definite(width)
                    } else {
                        AvailableSpace::MaxContent
                    },
                    AvailableSpace::MinContent,
                );
                let height = element.layout_as_root(space, window, cx).height;
                let origin = bounds.origin + offset;
                element.prepaint_at(origin, window, cx);
                Piece {
                    part,
                    bounds: Bounds::new(origin, size(width, height)),
                    layout,
                    element,
                }
            })
            .collect();
        Placed {
            hitbox: window.insert_hitbox(bounds, HitboxBehavior::Normal),
            pieces,
            step: face.width(self.indent.text(), window),
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (handle, selected, _): &mut Self::RequestLayoutState,
        placed: &mut Placed,
        window: &mut Window,
        cx: &mut App,
    ) {
        for step in 0..self.line.guides {
            let left = bounds.left() + placed.step * f32::from(step);
            if left < bounds.right() {
                let line = Bounds::new(point(left, bounds.top()), size(px(1.), bounds.size.height));
                window.paint_quad(fill(line, self.p.border));
            }
        }
        let registration = TextSelectionRegistration::new(placed.hitbox.clone(), bounds)
            .with_text_bounds(placed.pieces.iter().map(|piece| piece.bounds).collect())
            .with_rendered_element(handle, window, cx)
            .in_paint_order();
        handle.register(registration, window, cx);
        let runs: Vec<_> = (placed.pieces.iter().enumerate())
            .map(|(order, piece)| {
                let text = self.line.text[piece.part.clone()].to_owned();
                TextSelectionRun::new(text, piece.layout.clone(), piece.bounds)
                    .with_document_order(order as u64)
            })
            .collect();
        let projection = handle.update_runs(&runs, cx);
        let mut copied = String::new();
        let color = self.p.diff_selection();
        for (piece, range) in placed.pieces.iter().zip(projection.ranges()) {
            let Some(range) = range.clone() else { continue };
            let shown = piece.part.start + range.start..piece.part.start + range.end;
            copied.push_str(self.line.text.get(shown).unwrap_or_default());
            for bounds in selection(&piece.layout, range) {
                window.paint_quad(fill(bounds, color));
            }
        }
        let changed = *selected.borrow() != copied;
        if changed {
            *selected.borrow_mut() = copied;
            window.refresh();
        }
        for piece in &mut placed.pieces {
            piece.element.paint(window, cx);
        }
    }
}

/// The boxes behind a selected range, one for each row it is on.
fn selection(layout: &TextLayout, range: Range<usize>) -> Vec<Bounds<Pixels>> {
    let (Some(start), Some(end)) = (
        layout.position_for_index(range.start),
        layout.position_for_index(range.end),
    ) else {
        return Vec::new();
    };
    let (bounds, height) = (layout.bounds(), layout.line_height());
    let rows = ((end.y - start.y) / height).round() as usize;
    (0..=rows)
        .map(|row| {
            let top = start.y + height * row as f32;
            let left = if row == 0 { start.x } else { bounds.left() };
            let right = if row == rows { end.x } else { bounds.right() };
            Bounds::from_corners(point(left, top), point(right, top + height))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blank_line_goes_on_with_the_guides_around_it() {
        let text = ["fn a() {", "  if b {", "", "    c", "", "  }", "", "}"];
        let code = Code::new(
            "a.rs",
            (1..)
                .zip(text)
                .map(|(at, text)| Some((text, Some(at), None))),
        );
        assert_eq!(code.indent, Indent::Two);
        let guides: Vec<_> = code.lines.iter().map(|line| line.guides).collect();
        assert_eq!(guides, [0, 1, 1, 2, 1, 1, 0, 0]);
    }

    #[test]
    fn a_line_keeps_its_own_colors_and_a_long_one_is_cut() {
        let long = "x".repeat(CHUNK + 3);
        let source = [
            Some(("/* one", Some(9), None)),
            Some(("two */ let", Some(10), None)),
            Some(("let gone", None, Some(Change::Removed))),
            None,
            Some((long.as_str(), Some(20), None)),
        ];
        let code = Code::new("a.rs", source);
        assert_eq!(code.lines.len(), 6);
        assert_eq!(code.lines[0].tokens, [(0..6, Token::Comment)]);
        assert_eq!(code.lines[1].tokens[0], (0..6, Token::Comment));
        assert_eq!(code.lines[1].tokens[1], (7..10, Token::Keyword));
        assert_eq!(code.lines[2].tokens, [(0..3, Token::Keyword)]);
        assert!(code.lines[3].gap);
        assert_eq!(
            (code.lines[4].number, code.lines[5].number),
            (Some(20), None)
        );
        assert_eq!(code.lines[5].text.len(), 3);
    }
}
