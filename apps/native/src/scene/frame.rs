//! CPU port of the two-pass scene shader in `apps/desktop/src/components/brand/scene-renderer.ts`.
//!
//! Resolve each row front to back, sampling the background only where it can show. The result
//! is the same `(glyph, ink, figure)` picture the WebGL scene texture holds, ready for GPUI to paint
//! as ordinary text glyphs (no DOM, no per-cell layout elements).

use super::cast::{FIGURE_FLOATS, place_figures};
use super::definition::{Field, SceneDefinition};
use super::fields::{WaterColumn, WaterRow, field_sample};
use super::shapes::{EXTENT, ORIGIN_N, ORIGIN_S, PLAIN_TONE, REACH, ShapeSheet};

/// Every glyph a computed scene cell can hold, indexed by the `glyph` field of [`Cell`].
pub const GLYPHS: &str = " .,:-=+*#%@_|/\\";
const RAMP_LEN: f32 = 11.0;

/// The font size of the scene's characters, in CSS pixels: the `ascii-art` hero size.
pub const FONT_SIZE: f32 = 6.0;
/// A character cell's height over its font size, as in the `ascii-art` rule.
pub const LINE_HEIGHT: f32 = 1.22;
pub const FRAMES_PER_SECOND: u32 = 8;

const STROKE: f32 = 11.0;
const DASH: f32 = 4.0;
const UPRIGHT: f32 = 12.0;
const RISING: f32 = 13.0;
const FALLING: f32 = 14.0;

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

/// One character cell of a drawn frame: a glyph index into [`GLYPHS`], how strongly it is inked
/// before strength scaling, and whether it belongs to a figure (text ink) or the field (water ink).
#[derive(Clone, Copy, Debug, Default)]
pub struct Cell {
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
/// greeting and composer, centered in the column below the 10rem art row. Used until a caller
/// supplies the measured quiet bounds with `Scene::set_quiet_rect`.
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
fn mix(from: f32, to: f32, share: f32) -> f32 {
    from + (to - from) * share
}

/// The outline stroke for an outward normal, in scene units with y downward.
#[inline]
fn stroke(normal_x: f32, normal_y: f32, cell_aspect: f32) -> u8 {
    let along_x = -normal_y / cell_aspect;
    let along_y = normal_x;
    let slope = along_y.abs().atan2(along_x.abs());
    let glyph = if slope < 0.4 {
        if normal_y > 0.0 { STROKE } else { DASH }
    } else if slope > 1.17 {
        UPRIGHT
    } else if along_x * along_y < 0.0 {
        RISING
    } else {
        FALLING
    };
    glyph as u8
}

#[inline]
fn ramp(density: f32) -> f32 {
    (density.clamp(0.0, 1.0) * (RAMP_LEN - 1.0) + 0.5).floor()
}

#[inline]
fn cell(glyph: f32, ink: f32, tone: f32) -> Cell {
    let glyph = glyph.clamp(0.0, 14.0) as u8;
    if glyph == 0 || ink <= 0.0 {
        Cell::default()
    } else {
        Cell { glyph, ink, tone }
    }
}

/// One layout per backdrop. A tick changes the cast and field, never the
/// pixel grid or the fade around the editor. Drop the old mask on resize.
pub(super) struct Grid {
    metrics: CellMetrics,
    zone: Option<SceneQuiet>,
    xs: Vec<f32>,
    quiet: Option<Vec<f32>>,
}

impl Grid {
    fn for_frame(slot: &mut Option<Self>, metrics: CellMetrics, zone: Option<SceneQuiet>) -> &Self {
        if slot
            .as_ref()
            .is_some_and(|g| g.metrics == metrics && g.zone == zone)
        {
            return slot.as_ref().unwrap();
        }
        let rows = metrics.rows as f32;
        let aspect = metrics.cell_w / metrics.cell_h;
        let xs: Vec<_> = (0..metrics.cols)
            .map(|col| (col as f32 + 0.5) * aspect / rows)
            .collect();
        let quiet = zone.map(|zone| {
            let mut mask = Vec::with_capacity(metrics.rows * metrics.cols);
            for row in 0..metrics.rows {
                let y = (row as f32 + 0.5) / rows;
                mask.extend(xs.iter().map(|&x| quiet_factor(Some(&zone), x, y)));
            }
            mask
        });
        slot.insert(Self {
            metrics,
            zone,
            xs,
            quiet,
        })
    }
}

/// Draws one frame of a computed scene into `cols * rows` character cells.
pub(super) fn render_cells(
    grid: &mut Option<Grid>,
    definition: &SceneDefinition,
    sheet: &ShapeSheet,
    time: f64,
    metrics: &CellMetrics,
    quiet: Option<&SceneQuiet>,
) -> Vec<Cell> {
    let cols = metrics.cols;
    let rows = metrics.rows;
    let mut cells = vec![Cell::default(); cols * rows];
    let cell_aspect = metrics.cell_w / metrics.cell_h;
    let aspect = metrics.aspect();
    let rows_f = rows as f32;
    let cell_size_x = cell_aspect / rows_f;
    let cell_size_y = 1.0 / rows_f;
    let time_f = time as f32;
    let drops = (definition.field == Field::Ripples).then(|| super::fields::drops(aspect, time_f));
    let figures = place_figures(&definition.cast, time, aspect);
    let grid = Grid::for_frame(grid, *metrics, quiet.copied());
    let xs = &grid.xs;
    let water = (definition.field == Field::Water).then(|| {
        xs.iter()
            .map(|&x| WaterColumn::new(x, aspect, time_f))
            .collect::<Vec<_>>()
    });
    // The original pre-deformation square fits in a circle of radius
    // 0.56 * sqrt(2) < 0.8 body lengths. Compare the actual rounded dx values
    // rather than rounding a projected bound back to a column index.
    let spans: Vec<_> = figures
        .as_chunks::<FIGURE_FLOATS>()
        .0
        .iter()
        .rev()
        .filter_map(|placement| {
            let radius = 0.8 * placement[4];
            let start = xs.partition_point(|&x| x - placement[0] < -radius);
            let end = xs.partition_point(|&x| x - placement[0] <= radius);
            // With no wing compression depth = signed distance * length, and a
            // unit normal bounds three half-bands by 1.5 times the cell sum.
            // Keep an extra byte for rounding. Bytes 0..=2 always decode below -0.98.
            let cutoff = if placement[10] == 1.0 && placement[4] > 0.0 {
                (126.5 - 127.5 * 1.5 * (cell_size_x + cell_size_y) / (placement[4] * REACH as f32))
                    .max(2.) as u8
            } else {
                2
            };
            (start < end).then_some((placement, radius, start..end, cutoff))
        })
        .collect();
    let mut remaining = vec![1.0; cols];
    let shape_count = definition.shapes.len();
    let deepest: Vec<f32> = sheet
        .deepest
        .iter()
        .map(|value| (*value).max(0.001) as f32)
        .collect();
    let shapes_len = deepest.len().max(1) as f32;

    for row in 0..rows {
        let py = (row as f32 + 0.5) / rows_f;
        let line = &mut cells[row * cols..(row + 1) * cols];
        if let Some(mask) = &grid.quiet {
            remaining.copy_from_slice(&mask[row * cols..(row + 1) * cols]);
        } else {
            remaining.fill(1.0);
        }
        // A hit replaces the entire previous glyph, including an empty outline
        // halo. In reverse cast order the first hit therefore decides the cell.
        for &(placement, radius, ref span, cutoff) in &spans {
            let dy = py - placement[1];
            if dy.abs() > radius {
                continue;
            }
            let cos = placement[2];
            let sin = placement[3];
            let length = placement[4];
            let picture = (placement[5] as i32).clamp(0, shape_count as i32 - 1) as usize;
            let figure_ink = placement[6];
            let bend = placement[7];
            let wiggle = placement[8];
            let beat = placement[9];
            let wing = placement[10];
            let soft = placement[11] > 0.5;

            for col in span.clone() {
                let quiet_factor = remaining[col];
                if quiet_factor <= 0.0 {
                    continue;
                }
                let dx = xs[col] - placement[0];
                // Along the body from the tail (0) to the head (1), and across it, in body lengths.
                let body_x = (dx * cos + dy * sin) / length + 0.5;
                let mut body_y = (dy * cos - dx * sin) / length;
                if body_y.abs() > 0.56 || body_x < -0.06 || body_x > 1.06 {
                    continue;
                }
                if wiggle != 0.0 {
                    let tail = 1.0 - body_x.clamp(0.0, 1.0);
                    body_y += wiggle * tail * tail * (body_x * 5.0 - beat).sin();
                }
                // A body on a turn bows toward the turn's middle; the picture is of a straight body.
                body_y -= bend * (body_x - 0.5) * (body_x - 0.5);
                // A wing beat narrows the body across.
                body_y /= wing;
                let ux = (body_x - ORIGIN_S as f32) / EXTENT as f32;
                let uy = (body_y - ORIGIN_N as f32) / EXTENT as f32;
                if !(0.0..=1.0).contains(&ux) || !(0.0..=1.0).contains(&uy) {
                    continue;
                }
                let Some(texel) = sheet.sample_near((picture as f32 + ux) / shapes_len, uy, cutoff)
                else {
                    continue;
                };
                let decoded_x = (texel[0] * 255.0 - 127.5) / 127.5;
                if decoded_x < -0.98 {
                    continue;
                }
                let decoded_y = (texel[1] * 255.0 - 127.5) / 127.5;
                let decoded_z = (texel[2] * 255.0 - 127.5) / 127.5;
                // How far inside the outline the cell's middle lies, in scene heights.
                let mut depth = decoded_x * REACH as f32 * length;
                let out_y = decoded_z / wing;
                // Without a wing beat both lengths are identical. Keep the
                // original division for a degenerate zero vector.
                let inward_sq = (decoded_y + 1e-6).powi(2) + (decoded_z + 1e-6).powi(2);
                if wing != 1.0 || inward_sq == 0.0 {
                    let outward_len = ((decoded_y + 1e-6).powi(2) + (out_y + 1e-6).powi(2)).sqrt();
                    depth *= inward_sq.sqrt() / outward_len;
                }
                // Out of the body, turned from the picture's axes to the scene's.
                let normal_x_raw = decoded_y * cos + out_y * (-sin) + 1e-6;
                let normal_y_raw = decoded_y * sin + out_y * cos + 1e-6;
                let normal_len = (normal_x_raw * normal_x_raw + normal_y_raw * normal_y_raw).sqrt();
                let normal_x = normal_x_raw / normal_len;
                let normal_y = normal_y_raw / normal_len;
                // The outline is the band of cells it passes through.
                let band = 0.5 * (normal_x.abs() * cell_size_x + normal_y.abs() * cell_size_y);
                if depth <= -3.0 * band {
                    continue;
                }
                if soft && depth <= 0.0 {
                    continue;
                }
                remaining[col] = 0.0;
                if depth <= -band {
                    continue;
                }
                let (glyph, ink);
                if depth < band && !soft {
                    glyph = stroke(normal_x, normal_y, cell_aspect) as f32;
                    ink = mix(0.62, 1.0, figure_ink) * quiet_factor;
                } else {
                    // The hammerhead's shading: light near the edge, dense where the body is thick.
                    let base = if soft { 0.05 } else { 0.18 };
                    let reach = deepest[picture].max(0.001) * length;
                    let fill = (base + 0.82 * (depth / reach).max(0.0).powf(0.6))
                        * mix(0.45, 1.0, figure_ink);
                    let fill = fill * texel[3] * (255.0 / PLAIN_TONE as f32);
                    glyph = ramp(fill);
                    ink = mix(0.5, 1.0, figure_ink) * quiet_factor;
                }
                line[col] = cell(glyph, ink, 1.0);
            }
        }

        if let Some(columns) = &water {
            let water_row = WaterRow::new(py, time_f);
            for ((out, &column), &factor) in line.iter_mut().zip(columns).zip(&remaining) {
                if factor <= 0.0 {
                    continue;
                }
                let ridge = water_row.ridge(column);
                // Even in full light, 0.36 * 0.8^16 + 0.085 * 0.8^4 < 0.045.
                // The first visible glyph needs 0.05. This only applies to
                // plain water: ripples add other light before quantization.
                if ridge <= 0.8 {
                    continue;
                }
                *out = cell(ramp(water_row.density(column, ridge)), factor, 0.0);
            }
        } else {
            for (col, &factor) in remaining.iter().enumerate() {
                if factor <= 0.0 {
                    continue;
                }
                let sample = field_sample(
                    definition.field,
                    [xs[col], py],
                    [col as f32, row as f32],
                    aspect,
                    time_f,
                    drops.as_ref().map_or(&[], |all| all.as_slice()),
                );
                let glyph = if sample.mark >= 0.0 {
                    sample.mark
                } else {
                    ramp(sample.density)
                };
                line[col] = cell(glyph, sample.ink * factor, 0.0);
            }
        }
    }
    cells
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

pub fn quiet_factor(quiet: Option<&SceneQuiet>, px: f32, py: f32) -> f32 {
    // 0 inside the quiet zone, 1 outside it. The zone is a superellipse, nearly a rounded
    // rectangle, the shape of the column in front, and gives way gradually.
    let mut quiet_factor = 1.0f32;
    if let Some(zone) = quiet
        && zone.width > 0.0
        && zone.height > 0.0
    {
        let qx = (px - zone.x) / zone.width;
        let qy = (py - zone.y) / zone.height;
        let qx2 = qx * qx;
        let qy2 = qy * qy;
        let distance = qx2 * qx2 + qy2 * qy2;
        quiet_factor = mix(
            zone.kept,
            1.0,
            smoothstep(0.9, 1.35, distance.sqrt().sqrt()),
        );
    }
    quiet_factor
}
