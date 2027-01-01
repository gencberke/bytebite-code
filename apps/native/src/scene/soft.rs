//! What a pane of glass in front of a scene lets through (D-105). GPUI has no blur of what was
//! drawn before. The scene knows the ink of each of its characters, so it can blur that by itself:
//! once for about a dozen pixels, which the picture's sampling then makes smooth. Nothing else
//! that lies under the glass shows through it.

use std::{
    cell::RefCell,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{App, Bounds, Corners, Entity, Pixels, RenderImage, Window, point, px, size};

use super::{Place, Scene, Shown, cells::Cells, frame::CellMetrics};

/// The standard deviation of the blur, as CSS counts it.
const BLUR: f32 = 12.;
/// Between two samples of the blurred ink.
const STEP: f32 = 12.;
/// A blurred scene changes slowly, and each new picture of it draws the window.
pub const REST: Duration = Duration::from_millis(450);

#[derive(Default)]
pub(super) struct Soft(RefCell<Option<Kept>>);

struct Kept {
    bounds: Bounds<Pixels>,
    share: f32,
    time: f64,
    shown: Shown,
    made: Instant,
    image: Option<Arc<RenderImage>>,
}

/// How much of its cell a character covers, by eye.
pub(super) fn coverage(glyph: char) -> f32 {
    match glyph {
        ' ' => 0.,
        '.' | '\'' | '`' => 0.04,
        ',' | '-' | '_' | ':' | ';' | '"' | '^' | '~' => 0.08,
        '|' | '/' | '\\' | '!' | '(' | ')' | '[' | ']' | '<' | '>' => 0.12,
        '=' | '+' | '?' | '{' | '}' => 0.16,
        '#' | '%' | '&' | '$' | 'M' | 'W' | 'B' => 0.3,
        '@' => 0.36,
        _ => 0.2,
    }
}

/// The ink of the scene under `bounds`, which are measured from the corner of the scene.
struct Ink {
    cols: usize,
    rows: usize,
    /// From zero to one, row by row.
    alpha: Vec<f32>,
    tone: f32,
}

fn blurred(
    cells: &Cells,
    metrics: &CellMetrics,
    bounds: Bounds<f32>,
    shown: &Shown,
    faces: &[char],
) -> Ink {
    // One sample more on each side, for the sampling at the edges.
    let cols = (bounds.size.width / STEP).ceil() as usize + 2;
    let rows = (bounds.size.height / STEP).ceil() as usize + 2;
    let reach = 3. * BLUR;
    let weight = |distance: f32| (-0.5 * (distance / BLUR).powi(2)).exp();
    // All ink of an even scene together comes to that ink again.
    let area = metrics.cell_w * metrics.cell_h / (std::f32::consts::TAU * BLUR * BLUR);
    let place = |at: f32, from: f32| (at - from) / STEP + 0.5;
    let near = |at: f32, count: usize| {
        let (first, last) = (at - reach / STEP, at + reach / STEP);
        (first.ceil().max(0.) as usize)..((last.floor() + 1.).clamp(0., count as f32) as usize)
    };
    // Along the rows first, and the columns after.
    let mut lines = vec![0f32; metrics.rows * cols];
    let (mut all, mut toned) = (0., 0.);
    for mark in cells.drawn() {
        let x = (f32::from(mark.col) + 0.5) * metrics.cell_w;
        let y = (f32::from(mark.row) + 0.5) * metrics.cell_h;
        if x < bounds.origin.x - reach
            || x > bounds.origin.x + bounds.size.width + reach
            || y < bounds.origin.y - reach
            || y > bounds.origin.y + bounds.size.height + reach
        {
            continue;
        }
        let strength =
            shown.field_strength + mark.tone * (shown.ink_strength - shown.field_strength);
        let cover = faces
            .get(usize::from(mark.glyph))
            .map_or(0., |&c| coverage(c));
        let ink = (mark.ink * strength).clamp(0., 1.) * cover;
        all += ink;
        toned += ink * mark.tone;
        let at = place(x, bounds.origin.x);
        let line = &mut lines[usize::from(mark.row) * cols..][..cols];
        for col in near(at, cols) {
            line[col] += ink * weight((col as f32 - at) * STEP);
        }
    }
    let mut alpha = vec![0f32; cols * rows];
    for (row, line) in lines.chunks_exact(cols).enumerate() {
        let at = place((row as f32 + 0.5) * metrics.cell_h, bounds.origin.y);
        for out in near(at, rows) {
            let weight = weight((out as f32 - at) * STEP) * area;
            let out = &mut alpha[out * cols..][..cols];
            for (out, ink) in out.iter_mut().zip(line) {
                *out += ink * weight;
            }
        }
    }
    Ink {
        cols,
        rows,
        alpha,
        tone: if all > 0. { toned / all } else { 0. },
    }
}

impl Ink {
    fn picture(&self, shown: &Shown, share: f32) -> Option<Arc<RenderImage>> {
        let channel = |at: usize| {
            let color = shown.field[at] + self.tone * (shown.ink[at] - shown.field[at]);
            (color.clamp(0., 1.) * 255.).round() as u8
        };
        // Blue comes first in a picture of GPUI.
        let color = [channel(2), channel(1), channel(0)];
        let mut pixels = Vec::with_capacity(self.alpha.len() * 4);
        for alpha in &self.alpha {
            let alpha = (alpha.clamp(0., 1.) * share * 255.).round() as u8;
            pixels.extend([color[0], color[1], color[2], alpha]);
        }
        let pixels = image::RgbaImage::from_raw(self.cols as u32, self.rows as u32, pixels)?;
        Some(Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])))
    }
}

impl Scene {
    /// Paints the blurred scene that stands under `bounds`, with `share` of its strength. It
    /// stays for [`REST`], and as long as the scene does not move.
    pub fn paint_soft(
        this: &Entity<Self>,
        bounds: Bounds<Pixels>,
        radii: Corners<Pixels>,
        share: f32,
        window: &mut Window,
        cx: &mut App,
    ) {
        let scene = this.read(cx);
        let Some(front) = scene.surfaces.iter().find_map(|surface| {
            let surface = surface.upgrade()?;
            let surface = surface.read(cx);
            (surface.in_use && matches!(surface.place, Place::Conversation { .. }))
                .then(|| surface.front(bounds))?
        }) else {
            return;
        };
        let mut soft = scene.soft.0.borrow_mut();
        let kept = soft.as_ref().is_some_and(|kept| {
            let moved = kept.bounds.origin - bounds.origin;
            kept.bounds.size == bounds.size
                // The card comes in from a few pixels away.
                && moved.x.abs() < px(STEP / 2.)
                && moved.y.abs() < px(STEP / 2.)
                && kept.share == share
                && kept.shown == *front.shown
                && (kept.time == front.time || kept.made.elapsed() < REST)
        });
        let mut old = None;
        if !kept {
            let from = bounds.origin - front.origin;
            let under = Bounds {
                origin: point(from.x.as_f32(), from.y.as_f32()),
                size: bounds.size.map(|side| side.as_f32()),
            };
            let ink = blurred(front.cells, front.metrics, under, front.shown, &front.faces);
            old = soft.replace(Kept {
                bounds,
                share,
                time: front.time,
                shown: front.shown.clone(),
                made: Instant::now(),
                image: ink.picture(front.shown, share),
            });
        }
        let image = soft.as_ref().and_then(|kept| kept.image.clone());
        drop(soft);
        if let Some(image) = old.and_then(|old| old.image) {
            let _ = window.drop_image(image);
        }
        let Some(image) = image else { return };
        let pixels = image.size(0);
        let whole = Bounds {
            origin: bounds.origin - point(px(STEP), px(STEP)),
            size: size(
                px(i32::from(pixels.width) as f32 * STEP),
                px(i32::from(pixels.height) as f32 * STEP),
            ),
        };
        let _ = window.paint_image(bounds, whole, radii, image, 0, false);
    }
}

/// The frame of a scene that stands under something.
pub(super) struct Front<'a> {
    pub(super) cells: &'a Cells,
    pub(super) metrics: &'a CellMetrics,
    pub(super) faces: Vec<char>,
    pub(super) origin: gpui::Point<Pixels>,
    pub(super) time: f64,
    pub(super) shown: &'a Shown,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn even_ink_stays_even_and_ends_softly() {
        let metrics = crate::scene::frame::cell_metrics(600., 600., 2., 3.6, 6.).unwrap();
        let mut cells = Cells::default();
        cells.resize(metrics.cols, metrics.rows);
        for row in 0..metrics.rows / 2 {
            cells.put_row(row, &vec![1; metrics.cols], &vec![1.; metrics.cols]);
        }
        let shown = Shown {
            drawable: true,
            preview: None,
            kept: 0.,
            ink: [1.; 3],
            field: [1.; 3],
            field_strength: 1.,
            ink_strength: 1.,
            mono_family: "".into(),
        };
        let under = Bounds {
            origin: point(200., 100.),
            size: size(120., 400.),
        };
        let ink = blurred(&cells, &metrics, under, &shown, &[' ', '@']);
        let at = |row: usize| ink.alpha[row * ink.cols + ink.cols / 2];
        assert!((at(3) - 0.36).abs() < 0.02, "{}", at(3));
        // The ink ends 200 pixels below the top of the glass, and the first sample is half a step
        // above it.
        let half = at((200. / STEP + 0.5).round() as usize);
        assert!((0.16..0.22).contains(&half), "{half}");
        assert!(at(ink.rows - 2) < 0.001);
    }
}
