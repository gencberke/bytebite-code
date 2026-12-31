//! CPU port of the two-pass scene shader in `apps/desktop/src/components/brand/scene-renderer.ts`.
//!
//! Resolve each row front to back, sampling the background only where it can show. The result
//! is the same `(glyph, ink, figure)` picture the WebGL scene texture holds, listed without its
//! empty cells: most of a scene is empty, and nothing after this needs to look at it.

use super::definition::{Field, SceneDefinition};
use super::fields::Ground;
use super::figures::Figures;
use super::shapes::ShapeSheet;

/// Every glyph a computed scene cell can hold, indexed by the `glyph` field of [`Mark`].
pub const GLYPHS: &str = " .,:-=+*#%@_|/\\";
const RAMP_LEN: f32 = 11.0;

/// The font size of the scene's characters, in CSS pixels: the `ascii-art` hero size.
pub const FONT_SIZE: f32 = 6.0;
/// A character cell's height over its font size, as in the `ascii-art` rule.
pub const LINE_HEIGHT: f32 = 1.22;
pub const FRAMES_PER_SECOND: u32 = 8;

pub(super) const STROKE: u32 = 11;
pub(super) const DASH: u32 = 4;
pub(super) const UPRIGHT: u32 = 12;
pub(super) const RISING: u32 = 13;
pub(super) const FALLING: u32 = 14;
/// Set on the glyph of a cell a figure covers, even when it leaves the cell empty.
pub(super) const COVERED: u8 = 0x80;

/// A quiet zone in logical pixels relative to the scene's top-left corner. Half sizes already
/// include the 52 px margin the desktop app leaves around the greeting and composer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QuietRect {
    pub center_x: f32,
    pub center_y: f32,
    pub half_width: f32,
    pub half_height: f32,
}

/// The quiet zone in the shader's scene units (scene heights).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneQuiet {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub kept: f32,
}

/// How far past the quiet element the quiet reaches on every side, in CSS pixels.
pub const QUIET_MARGIN: f32 = 52.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellMetrics {
    pub cell_w: f32,
    pub cell_h: f32,
    pub cols: usize,
    pub rows: usize,
}

impl CellMetrics {
    pub fn aspect(&self) -> f32 {
        (self.cols as f32 * self.cell_w) / (self.rows as f32 * self.cell_h)
    }
}

/// One visible character of a drawn frame: where it stands, a glyph index into the scene's
/// alphabet, how strongly it is inked before strength scaling, and how much of its color is the
/// figures' (text ink) rather than the field's (water ink).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub col: u16,
    pub row: u16,
    pub glyph: u8,
    pub ink: f32,
    pub tone: f32,
}

/// Exact grid fit of `scene-backdrop.tsx`: whole device pixels for each cell, rounded like the
/// glyph sheet (`measureText('M')` and `round(fontPixels * 1.22)`).
pub fn cell_metrics(
    width: f32,
    height: f32,
    scale: f32,
    measure_m: f32,
    font_size: f32,
) -> Option<CellMetrics> {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let width_dev = (width * scale).round();
    let height_dev = (height * scale).round();
    if width_dev < 1.0 || height_dev < 1.0 {
        return None;
    }
    let cell_w_dev = (measure_m * scale).round().max(1.0);
    let cell_h_dev = (font_size * scale * LINE_HEIGHT).round().max(1.0);
    let cell_w = cell_w_dev / scale;
    let cell_h = cell_h_dev / scale;
    let cols = ((width_dev / cell_w_dev).ceil() as usize).max(1);
    let rows = ((height_dev / cell_h_dev).ceil() as usize).max(1);
    if cols > 8192 || rows > 4096 || cols.checked_mul(rows)? > 1_000_000 {
        return None;
    }
    Some(CellMetrics {
        cell_w,
        cell_h,
        cols,
        rows,
    })
}

/// Turns a logical-pixel quiet rectangle into the shader's scene-height units.
pub fn scene_quiet(
    rect: Option<QuietRect>,
    width: f32,
    height: f32,
    metrics: &CellMetrics,
    kept: f32,
) -> Option<SceneQuiet> {
    let rect = rect?;
    if width < 1.0 || height < 1.0 {
        return None;
    }
    let height_px = metrics.rows as f32 * metrics.cell_h;
    if height_px <= 0.0 {
        return None;
    }
    Some(SceneQuiet {
        x: (rect.center_x / width) * metrics.aspect(),
        y: rect.center_y / height,
        width: rect.half_width / height_px,
        height: rect.half_height / height_px,
        kept,
    })
}

/// The default quiet zone of the New session launch column: the `max-w-4xl` (56rem) column's
/// greeting and composer, centered in the column below the 10rem art row. An estimate: nothing
/// measures the real column yet.
pub fn default_quiet_rect(width: f32, height: f32) -> QuietRect {
    const PAGE_PADDING: f32 = 12.0; // px-3 on each side
    const MAX_COLUMN: f32 = 896.0; // max-w-4xl = 56rem
    const PAD_TOP: f32 = 48.0; // pt-12
    const PAD_BOTTOM: f32 = 96.0; // pb-24
    const ART_HEIGHT: f32 = 160.0; // h-40
    const GAP: f32 = 32.0; // gap-8
    const GREETING_HEIGHT: f32 = 56.0; // text-sm line + gap-1 + text-title line
    const COMPOSER_HEIGHT: f32 = 112.0; // h-28
    let quiet_width = (width - 2.0 * PAGE_PADDING).clamp(0.0, MAX_COLUMN);
    let quiet_height = GREETING_HEIGHT + GAP + COMPOSER_HEIGHT;
    let content = ART_HEIGHT + GAP + quiet_height;
    let free = (height - PAD_TOP - PAD_BOTTOM - content).max(0.0) / 2.0;
    let center_y = PAD_TOP + free + ART_HEIGHT + GAP + quiet_height / 2.0;
    QuietRect {
        center_x: width / 2.0,
        center_y,
        half_width: quiet_width / 2.0 + QUIET_MARGIN,
        half_height: quiet_height / 2.0 + QUIET_MARGIN,
    }
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
    let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub(super) fn mix(from: f32, to: f32, share: f32) -> f32 {
    from + (to - from) * share
}

/// The glyph for a density on the ink ramp.
#[inline]
pub(super) fn ramp(density: f32) -> u32 {
    (density.clamp(0.0, 1.0) * (RAMP_LEN - 1.0) + 0.5) as i32 as u32
}

/// The share of ink the quiet zone leaves in each cell, by row.
pub(super) struct Mask {
    zone: SceneQuiet,
    shares: Vec<f32>,
    /// The columns of each row where nothing is left. The zone is convex, so they are one run.
    bare: Vec<std::ops::Range<usize>>,
}

impl Mask {
    /// `y` is the middle of a row, computed as the caller's cells are.
    pub(super) fn new(zone: SceneQuiet, xs: &[f32], rows: usize) -> Self {
        let mut shares = Vec::with_capacity(rows * xs.len());
        let mut bare = Vec::with_capacity(rows);
        for row in 0..rows {
            let y = (row as f32 + 0.5) / rows as f32;
            let start = shares.len();
            shares.extend(xs.iter().map(|&x| quiet_factor(&zone, x, y)));
            let line = &shares[start..];
            let first = line.iter().position(|share| *share == 0.0);
            let last = line.iter().rposition(|share| *share == 0.0);
            bare.push(match (first, last) {
                (Some(first), Some(last)) => first..last + 1,
                _ => xs.len()..xs.len(),
            });
        }
        Self { zone, shares, bare }
    }

    pub(super) fn zone(&self) -> SceneQuiet {
        self.zone
    }

    pub(super) fn share(&self, index: usize) -> f32 {
        self.shares[index]
    }
}

/// What one placement of a scene keeps between frames. A tick changes the cast and the field,
/// never the character grid or the fade around the editor.
pub(super) struct Grid {
    metrics: CellMetrics,
    field: Field,
    ground: Ground,
    mask: Option<Mask>,
    glyphs: Vec<u8>,
    inks: Vec<f32>,
}

impl Grid {
    fn for_frame(
        slot: &mut Option<Self>,
        metrics: CellMetrics,
        zone: Option<SceneQuiet>,
        field: Field,
    ) -> &mut Self {
        if slot
            .as_ref()
            .is_some_and(|grid| grid.metrics != metrics || grid.field != field)
        {
            *slot = None;
        }
        let grid = slot.get_or_insert_with(|| {
            let rows = metrics.rows as f32;
            let cell_aspect = metrics.cell_w / metrics.cell_h;
            let xs: Vec<_> = (0..metrics.cols)
                .map(|col| (col as f32 + 0.5) * cell_aspect / rows)
                .collect();
            Self {
                metrics,
                field,
                ground: Ground::new(field, xs, metrics.rows, metrics.aspect()),
                mask: None,
                glyphs: vec![0; metrics.cols],
                inks: vec![1.0; metrics.cols],
            }
        });
        if grid.mask.as_ref().map(Mask::zone) != zone {
            grid.mask = zone.map(|zone| Mask::new(zone, grid.ground.xs(), metrics.rows));
        }
        grid
    }
}

/// Draws one frame of a computed scene: every visible cell, row by row from the left.
pub(super) fn render_cells(
    grid: &mut Option<Grid>,
    definition: &SceneDefinition,
    sheet: &ShapeSheet,
    time: f64,
    metrics: &CellMetrics,
    quiet: Option<&SceneQuiet>,
    marks: &mut Vec<Mark>,
) {
    marks.clear();
    let figures = Figures::place(definition, sheet, time, metrics);
    let time = time as f32;
    let grid = Grid::for_frame(grid, *metrics, quiet.copied(), definition.field);
    grid.ground.begin(time);
    let cols = metrics.cols;
    for row in 0..metrics.rows {
        grid.glyphs.fill(0);
        let bare = match &grid.mask {
            Some(mask) => {
                grid.inks
                    .copy_from_slice(&mask.shares[row * cols..(row + 1) * cols]);
                mask.bare[row].clone()
            }
            None => {
                grid.inks.fill(1.0);
                cols..cols
            }
        };
        let py = (row as f32 + 0.5) / metrics.rows as f32;
        figures.draw(py, grid.ground.xs(), &mut grid.glyphs, &mut grid.inks);
        for range in [0..bare.start, bare.end..cols] {
            grid.ground
                .draw(row, range, time, &mut grid.glyphs, &mut grid.inks);
        }
        list_row(row, &grid.glyphs, &grid.inks, marks);
    }
}

/// Appends the visible cells of a row, stepping over empty ones eight at a time.
fn list_row(row: usize, glyphs: &[u8], inks: &[f32], marks: &mut Vec<Mark>) {
    const LOW: u64 = 0x7f7f_7f7f_7f7f_7f7f;
    let mut list = |col: usize, glyph: u8| {
        if inks[col] > 0.0 {
            marks.push(Mark {
                col: col as u16,
                row: row as u16,
                glyph: glyph & !COVERED,
                ink: inks[col],
                tone: if glyph & COVERED == 0 { 0.0 } else { 1.0 },
            });
        }
    };
    let (eights, rest) = glyphs.as_chunks::<8>();
    for (at, eight) in eights.iter().enumerate() {
        // The top bit of each byte that holds a glyph besides `COVERED`.
        let mut drawn = ((u64::from_le_bytes(*eight) & LOW) + LOW) & !LOW;
        while drawn != 0 {
            let byte = drawn.trailing_zeros() as usize / 8;
            list(at * 8 + byte, eight[byte]);
            drawn &= drawn - 1;
        }
    }
    for (at, &glyph) in rest.iter().enumerate() {
        if glyph & !COVERED != 0 {
            list(eights.len() * 8 + at, glyph);
        }
    }
}

/// True when the quiet zone with its margin covers the whole view and no ink is kept behind the
/// text: the desktop app then holds the scene still ("crowded").
pub fn crowded(rect: QuietRect, width: f32, height: f32, kept: f32) -> bool {
    kept == 0.0
        && rect.center_x - rect.half_width <= 0.0
        && rect.center_x + rect.half_width >= width
        && rect.center_y - rect.half_height <= 0.0
        && rect.center_y + rect.half_height >= height
}

/// The first scene time drawn: the scene's first composed moment, matching `SceneStill` and the
/// preview (a visit in the web app may randomize among the moments; the native backdrop starts at
/// the first and can be moved with `Scene::set_moment`).
pub fn start_time(definition: &SceneDefinition, moment: Option<usize>) -> f64 {
    let index = moment.unwrap_or(0) % definition.moments.len().max(1);
    definition.moments.get(index).copied().unwrap_or(0.0)
}

/// How much ink the quiet zone leaves at a point: `kept` inside it, 1 outside. The zone is a
/// superellipse, nearly a rounded rectangle, the shape of the column in front, and gives way
/// gradually.
fn quiet_factor(zone: &SceneQuiet, px: f32, py: f32) -> f32 {
    if zone.width <= 0.0 || zone.height <= 0.0 {
        return 1.0;
    }
    let qx = (px - zone.x) / zone.width;
    let qy = (py - zone.y) / zone.height;
    let qx2 = qx * qx;
    let qy2 = qy * qy;
    let distance = qx2 * qx2 + qy2 * qy2;
    mix(
        zone.kept,
        1.0,
        smoothstep(0.9, 1.35, distance.sqrt().sqrt()),
    )
}
