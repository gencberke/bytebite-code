//! CPU port of the two-pass scene shader in `apps/desktop/src/components/brand/scene-renderer.ts`.
//!
//! Resolve each row front to back, sampling the background only where it can show. The result
//! is the same `(glyph, ink, figure)` picture the WebGL scene texture holds, kept in [`Cells`].

use super::cells::Cells;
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
    cells: &mut Cells,
) {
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
        figures.draw(
            py,
            grid.ground.xs(),
            &bare,
            &mut grid.glyphs,
            &mut grid.inks,
        );
        for range in [0..bare.start, bare.end..cols] {
            grid.ground
                .draw(row, range, time, &mut grid.glyphs, &mut grid.inks);
        }
        cells.put_row(row, &grid.glyphs, &grid.inks);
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

#[cfg(test)]
mod tests {
    use super::super::definition::{SceneId, scene_definition};
    use super::super::shapes::{draw_shapes, shapes_for};
    use super::*;
    use std::collections::BTreeMap;

    fn reference(
        grid: &mut Option<Grid>,
        definition: &SceneDefinition,
        sheet: &ShapeSheet,
        time: f64,
        metrics: &CellMetrics,
        quiet: Option<&SceneQuiet>,
        cells: &mut Cells,
    ) {
        cells.resize(metrics.cols, metrics.rows);
        let figures = Figures::place_on_sheet(definition, sheet, time, metrics);
        let time = time as f32;
        let grid = Grid::for_frame(grid, *metrics, quiet.copied(), definition.field);
        grid.ground.begin(time);
        let cols = metrics.cols;
        let (glyphs, inks) = (&mut grid.glyphs, &mut grid.inks);
        for row in 0..metrics.rows {
            glyphs.fill(0);
            let bare = match &grid.mask {
                Some(mask) => {
                    inks.copy_from_slice(&mask.shares[row * cols..(row + 1) * cols]);
                    mask.bare[row].clone()
                }
                None => {
                    inks.fill(1.0);
                    cols..cols
                }
            };
            let py = (row as f32 + 0.5) / metrics.rows as f32;
            figures.draw_reference(py, grid.ground.xs(), glyphs, inks);
            for range in [0..bare.start, bare.end..cols] {
                grid.ground.draw_reference(row, range, time, glyphs, inks);
            }
            cells.put_row(row, glyphs, inks);
        }
    }

    const LARGE: CellMetrics = CellMetrics {
        cols: 285,
        rows: 113,
        cell_w: 4.5,
        cell_h: 7.5,
    };

    #[test]
    fn moving_frames_match_the_original_rows() {
        let (mut old, mut new) = (None, None);
        let (mut expected, mut actual) = (Cells::default(), Cells::default());
        let mut before = Vec::new();
        let mut compare = |def: &SceneDefinition,
                           sheet: &ShapeSheet,
                           time,
                           metrics: CellMetrics,
                           quiet: Option<SceneQuiet>| {
            reference(
                &mut old,
                def,
                sheet,
                time,
                &metrics,
                quiet.as_ref(),
                &mut expected,
            );
            actual.resize(metrics.cols, metrics.rows);
            before.clear();
            before.extend(actual.drawn());
            render_cells(
                &mut new,
                def,
                sheet,
                time,
                &metrics,
                quiet.as_ref(),
                &mut actual,
            );
            let place = |mark: &Mark| (mark.row, mark.col);
            let bits = |m: &Mark| (place(m), m.glyph, m.ink.to_bits(), m.tone.to_bits());
            let drawn: Vec<_> = actual.drawn().collect();
            assert!(
                drawn
                    .iter()
                    .map(bits)
                    .eq(expected.drawn().map(|m| bits(&m))),
                "{:?} at {time} {metrics:?}",
                def.field
            );
            // The changes turn the last frame into this one, and are only what differs.
            let mut shown: BTreeMap<_, _> = before.iter().map(|m| (place(m), bits(m))).collect();
            for mark in actual.changed() {
                let (old, new) = if mark.ink > 0. {
                    (shown.insert(place(&mark), bits(&mark)), Some(bits(&mark)))
                } else {
                    (shown.remove(&place(&mark)), None)
                };
                assert_ne!(old, new);
            }
            assert!(shown.into_values().eq(drawn.iter().map(bits)));
            actual.painted();
        };
        for id in SceneId::ALL {
            let def = scene_definition(id);
            let sheet = shapes_for(id);
            let mut custom = def.clone();
            custom.cast.reverse();
            let mut front = custom.cast[0].clone();
            front.ink = 0.1;
            front.soft = !front.soft;
            custom.cast.push(front);
            custom.shapes.rotate_left(1);
            let custom_sheet = draw_shapes(&custom.shapes);
            let mut time = start_time(def, None);
            for step in 0..2048 {
                let metrics = match step % 512 {
                    0..=2 => LARGE,
                    3 => CellMetrics {
                        cols: 1,
                        rows: 1,
                        ..LARGE
                    },
                    4 => CellMetrics {
                        cols: 401,
                        rows: 150,
                        ..LARGE
                    },
                    5 => CellMetrics {
                        cols: 317,
                        rows: 5,
                        ..LARGE
                    },
                    6..=127 => CellMetrics {
                        cols: 64,
                        rows: 24,
                        ..LARGE
                    },
                    _ => CellMetrics {
                        cols: 47,
                        rows: 19,
                        cell_w: 3.5,
                        ..LARGE
                    },
                };
                let zone = SceneQuiet {
                    x: metrics.aspect() * 0.45,
                    y: 0.52,
                    width: 0.35,
                    height: 0.24,
                    kept: [0., 0.3, 0.6][step / 32 % 3],
                };
                let quiet = (step / 16 % 4 != 0).then_some(zone);
                time = match step % 256 {
                    40 => 9.0 - 0.0625, // across the first drop's reset
                    90 => time + 3.731,
                    91 => time,
                    120 => -43.125,
                    150 => 2_288.,
                    155 => 2_689.,
                    165 => 604_800.,
                    167 => 2_600_000.,
                    169 => start_time(def, Some(step / 256)),
                    _ => time + [0.0625, 0.125, 0.21875][step / 256 % 3],
                };
                if step % 41 == 0 {
                    compare(&custom, &custom_sheet, time, metrics, quiet);
                } else {
                    compare(def, sheet, time, metrics, quiet);
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn instructions() -> u64 {
        // SAFETY: the output buffer matches the requested version and lives through the call.
        let mut usage = unsafe { std::mem::zeroed::<libc::rusage_info_v4>() };
        let status = unsafe {
            libc::proc_pid_rusage(
                std::process::id() as i32,
                libc::RUSAGE_INFO_V4,
                std::ptr::from_mut(&mut usage).cast(),
            )
        };
        assert_eq!(status, 0);
        usage.ri_instructions
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "process-wide counters, run alone in release mode"]
    fn instructions_per_frame() {
        let quiet = scene_quiet(
            Some(default_quiet_rect(1280., 850.)),
            1280.,
            850.,
            &LARGE,
            0.3,
        );
        let count = |start: f64, draw: &mut dyn FnMut(f64)| {
            draw(start);
            let before = instructions();
            for i in 1..=256 {
                draw(start + i as f64 / 16.);
            }
            (instructions() - before) / 256
        };
        for id in SceneId::ALL {
            let definition = scene_definition(id);
            let sheet = shapes_for(id);
            let start = start_time(definition, None);
            let [old, full] = [reference, render_cells].map(|render| {
                let mut grid = None;
                let mut cells = Cells::default();
                cells.resize(LARGE.cols, LARGE.rows);
                count(start, &mut |t| {
                    render(
                        &mut grid,
                        definition,
                        sheet,
                        t,
                        &LARGE,
                        quiet.as_ref(),
                        &mut cells,
                    );
                    cells.painted();
                    std::hint::black_box(&cells);
                })
            });
            println!("{id:?}: {old} -> {full} instructions/frame");
        }

        // Worm Road has a separate canvas and never goes through Grid.
        use super::super::worm_road;
        let road = || {
            let mut land = None;
            let mut marks = Vec::new();
            count(worm_road::MOMENTS[0], &mut |t| {
                worm_road::render(&mut land, t, &LARGE, quiet.as_ref(), &mut marks);
                std::hint::black_box(&marks);
            })
        };
        println!(
            "Worm Road (unchanged): {} -> {} instructions/frame",
            road(),
            road()
        );
    }
}
