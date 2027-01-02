//! One line of text that fades at its end where it does not fit, as the beta's
//! `text-fade`. It asks for no frames: only the letters in the last part of
//! the line take a fainter color.
use super::*;
use gpui::{ContentMask, DecorationRun, GlobalElementId, InspectorElementId, LayoutId};

const FADE: f32 = 10.;
/// More letters than any line has room for. A title can be a pasted page.
const LONGEST: usize = 400;

pub(super) struct FadingLine {
    text: SharedString,
}

/// Takes the width of its parent and the text style around it.
pub(super) fn fading_line(text: impl Into<SharedString>) -> FadingLine {
    let text = text.into();
    let end = text.char_indices().nth(LONGEST).map(|(at, _)| at);
    let text = match end {
        None if !text.contains(['\n', '\r']) => text,
        end => text[..end.unwrap_or(text.len())]
            .replace(['\n', '\r'], " ")
            .into(),
    };
    FadingLine { text }
}

/// Lengths in bytes and how much of the color each part keeps. `glyphs` holds
/// the first byte and the left edge of every glyph, in any order.
fn parts(glyphs: impl Iterator<Item = (usize, f32)>, len: usize, width: f32) -> Vec<(usize, f32)> {
    let mut glyphs: Vec<_> = glyphs
        .map(|(at, x)| (at, ((width - x) / FADE).clamp(0., 1.)))
        .collect();
    glyphs.sort_by_key(|(at, _)| *at);
    glyphs.dedup_by_key(|(at, _)| *at);
    let mut parts: Vec<(usize, f32)> = vec![];
    for (i, &(at, shade)) in glyphs.iter().enumerate() {
        let start = if i == 0 { 0 } else { at };
        let size = glyphs.get(i + 1).map_or(len, |next| next.0) - start;
        match parts.last_mut() {
            Some(last) if last.1 == shade => last.0 += size,
            _ => parts.push((size, shade)),
        }
    }
    parts
}

impl Element for FadingLine {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = gpui::Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.text.is_empty() || !bounds.intersects(&window.content_mask().bounds) {
            return;
        }
        let style = window.text_style();
        let size = style.font_size.to_pixels(window.rem_size());
        let run = style.to_run(self.text.len());
        let line =
            window
                .text_system()
                .layout_line(&self.text, size, std::slice::from_ref(&run), None);
        // A fade changes only color. Paint the exact glyphs we measured
        // instead of shaping the line again with different font runs.
        let decoration = |len, shade| DecorationRun {
            len: len as u32,
            color: run.color.opacity(shade),
            background_color: run.background_color,
            underline: run.underline,
            strikethrough: run.strikethrough,
        };
        let solid;
        let faded;
        let decorations: &[DecorationRun] = if line.width <= bounds.size.width {
            solid = [decoration(self.text.len(), 1.)];
            &solid
        } else {
            let glyphs = line
                .runs
                .iter()
                .flat_map(|run| run.glyphs.iter())
                .map(|glyph| (glyph.index, glyph.position.x.into()));
            faded = parts(glyphs, self.text.len(), bounds.size.width.into())
                .into_iter()
                .map(|(len, shade)| decoration(len, shade))
                .collect::<Vec<_>>();
            &faded
        };
        let height = window.line_height();
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            // A line that cannot be painted leaves its place empty, like other text.
            let _ = line.paint(
                bounds.origin,
                height,
                gpui::TextAlign::Left,
                None,
                decorations,
                window,
                cx,
            );
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{LONGEST, fading_line, parts};

    #[test]
    fn only_the_end_of_a_line_that_does_not_fit_fades() {
        // Ten letters of 8 px in 60 px, the third one three bytes long.
        let glyphs = (0..10).map(|i| (if i < 3 { i } else { i + 2 }, i as f32 * 8.));
        let parts = parts(glyphs, 12, 60.);
        assert_eq!(parts.iter().map(|(len, _)| len).sum::<usize>(), 12);
        assert_eq!(parts[0], (9, 1.));
        assert!(parts[1].1 > 0. && parts[1].1 < 1.);
        assert_eq!(parts.last().unwrap().1, 0.);
    }

    #[test]
    fn a_pasted_page_becomes_one_bounded_line() {
        let line = fading_line("é\n".repeat(5_000));
        assert_eq!(line.text.chars().count(), LONGEST);
        assert!(!line.text.contains('\n'));
    }
}
