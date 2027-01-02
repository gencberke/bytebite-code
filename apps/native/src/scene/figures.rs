//! Draws a scene's figures into one row of cells at a time, front to back.
//!
//! A figure is its picture from the shape sheet, turned, bent and shaded. Most cells inside one need
//! only its depth, and most cells around it can be ruled out from the sheet's coarse blocks.

use super::cast::{FIGURE_FLOATS, place_figures};
use super::definition::SceneDefinition;
use super::estimate::bulge;
use super::frame::{COVERED, CellMetrics, DASH, FALLING, RISING, STROKE, UPRIGHT, mix, ramp};
use super::shapes::{EXTENT, ORIGIN_N, ORIGIN_S, PLAIN_TONE, REACH, SIZE, ShapeSheet};

/// One figure at one scene time.
struct Body {
    x: f32,
    y: f32,
    cos: f32,
    sin: f32,
    length: f32,
    picture: f32,
    /// The picture's largest depth, in scene heights.
    reach: f32,
    bend: f32,
    wiggle: f32,
    beat: f32,
    wing: f32,
    soft: bool,
    /// Red bytes up to this one lie outside the outline and its halo.
    cutoff: u8,
    outline_ink: f32,
    fill_ink: f32,
    fill_strength: f32,
    /// The least and most a drawn cell can lie along the body and across it, before it bends.
    along: [f64; 2],
    across: [f64; 2],
}

pub(super) struct Figures<'a> {
    bodies: Vec<Body>,
    sheet: &'a ShapeSheet,
    cell_x: f32,
    cell_y: f32,
    cell_aspect: f32,
}

impl<'a> Figures<'a> {
    pub(super) fn place(
        definition: &SceneDefinition,
        sheet: &'a ShapeSheet,
        time: f64,
        metrics: &CellMetrics,
    ) -> Self {
        let mut figures = Self::place_on_sheet(definition, sheet, time, metrics);
        if (0.0..=16.0).contains(&(figures.cell_x * metrics.cols as f32)) {
            for body in &mut figures.bodies {
                if (0.02..=1.5).contains(&body.length) && (0.19..=1.0).contains(&body.wing) {
                    body.trim(sheet, body.picture as usize);
                }
            }
        }
        figures
    }

    pub(super) fn place_on_sheet(
        definition: &SceneDefinition,
        sheet: &'a ShapeSheet,
        time: f64,
        metrics: &CellMetrics,
    ) -> Self {
        let cell_aspect = metrics.cell_w / metrics.cell_h;
        let cell_x = cell_aspect / metrics.rows as f32;
        let cell_y = 1.0 / metrics.rows as f32;
        let placements = place_figures(&definition.cast, time, metrics.aspect());
        // A hit replaces the entire previous glyph, including an empty outline
        // halo. In reverse cast order the first hit therefore decides the cell.
        let bodies = placements
            .as_chunks::<FIGURE_FLOATS>()
            .0
            .iter()
            .rev()
            .filter_map(
                |&[
                    x,
                    y,
                    cos,
                    sin,
                    length,
                    shape,
                    ink,
                    bend,
                    wiggle,
                    beat,
                    wing,
                    soft,
                ]| {
                    let picture = (shape as usize).min(definition.shapes.len() - 1);
                    // With no wing compression depth = signed distance * length, and a
                    // unit normal bounds three half-bands by 1.5 times the cell sum.
                    // Keep an extra byte for rounding. Bytes 0..=2 always decode below -0.98.
                    let cutoff = if wing == 1.0 && length > 0.0 {
                        (126.5 - 127.5 * 1.5 * (cell_x + cell_y) / (length * REACH as f32)).max(2.)
                            as u8
                    } else {
                        2
                    };
                    let mut body = Body {
                        x,
                        y,
                        cos,
                        sin,
                        length,
                        picture: picture as f32,
                        reach: (sheet.deepest[picture].max(0.001) as f32).max(0.001) * length,
                        bend,
                        wiggle,
                        beat,
                        wing,
                        soft: soft > 0.5,
                        cutoff,
                        outline_ink: mix(0.62, 1.0, ink),
                        fill_ink: mix(0.5, 1.0, ink),
                        fill_strength: mix(0.45, 1.0, ink),
                        // The square the picture is cut from, with room for rounding.
                        along: [-0.061, 1.061],
                        across: [-0.561, 0.561],
                    };
                    body.narrow(sheet, picture).then_some(body)
                },
            )
            .collect();
        Self {
            bodies,
            sheet,
            cell_x,
            cell_y,
            cell_aspect,
        }
    }

    /// Covers the open cells of the row at `py`: a figure's glyph with its ink, or `COVERED` alone
    /// where its halo hides what lies behind.
    pub(super) fn draw(
        &self,
        py: f32,
        xs: &[f32],
        bare: &std::ops::Range<usize>,
        glyphs: &mut [u8],
        inks: &mut [f32],
    ) {
        // Three vectors of four keep the hot loops vectorized without paying for
        // a large partial group at the end of every short body span.
        const LANES: usize = 12;
        for body in &self.bodies {
            let mut span = body.columns(py, self.cell_x, xs.len());
            // The quiet zone already gave these cells zero ink. A figure
            // under the conversation cannot change them, including its halo.
            if bare.contains(&span.start) {
                span.start = bare.end;
            } else if span.end <= bare.end {
                span.end = span.end.min(bare.start);
            }
            if span.is_empty() {
                continue;
            }
            let (xs, tail_x) = xs[span.clone()].as_chunks::<LANES>();
            let (glyphs, tail_glyphs) = glyphs[span.clone()].as_chunks_mut::<LANES>();
            let (inks, tail_inks) = inks[span].as_chunks_mut::<LANES>();
            for ((&x, glyphs), inks) in xs.iter().zip(glyphs).zip(inks) {
                let mut cells = Cells {
                    x,
                    glyphs: *glyphs,
                    inks: *inks,
                };
                self.cover::<LANES, false>(body, py, &mut cells);
                *glyphs = cells.glyphs;
                *inks = cells.inks;
            }
            if !tail_x.is_empty() {
                let mut cells = Cells {
                    x: [f32::NAN; LANES],
                    glyphs: [COVERED; LANES],
                    inks: [0.0; LANES],
                };
                let len = tail_x.len();
                cells.x[..len].copy_from_slice(tail_x);
                cells.glyphs[..len].copy_from_slice(tail_glyphs);
                cells.inks[..len].copy_from_slice(tail_inks);
                self.cover::<LANES, false>(body, py, &mut cells);
                tail_glyphs.copy_from_slice(&cells.glyphs[..len]);
                tail_inks.copy_from_slice(&cells.inks[..len]);
            }
        }
    }

    #[cfg(test)]
    pub(super) fn draw_reference(&self, py: f32, xs: &[f32], glyphs: &mut [u8], inks: &mut [f32]) {
        const LANES: usize = 16;
        for body in &self.bodies {
            let span = body.columns(py, self.cell_x, xs.len());
            for ((xs, glyphs), inks) in xs[span.clone()]
                .chunks(LANES)
                .zip(glyphs[span.clone()].chunks_mut(LANES))
                .zip(inks[span].chunks_mut(LANES))
            {
                // Past the end of the span the place is NaN, which lies inside nothing.
                let mut cells = Cells {
                    x: [f32::NAN; LANES],
                    glyphs: [COVERED; LANES],
                    inks: [0.0; LANES],
                };
                cells.x[..xs.len()].copy_from_slice(xs);
                cells.glyphs[..xs.len()].copy_from_slice(glyphs);
                cells.inks[..xs.len()].copy_from_slice(inks);
                self.cover::<LANES, true>(body, py, &mut cells);
                glyphs.copy_from_slice(&cells.glyphs[..xs.len()]);
                inks.copy_from_slice(&cells.inks[..xs.len()]);
            }
        }
    }

    /// Draws `body` over the open ones of a few neighboring cells. The steps every cell takes are
    /// loops over all of them, which compile to vector code; only those at the outline go alone.
    #[inline]
    fn cover<const LANES: usize, const REFERENCE: bool>(
        &self,
        body: &Body,
        y: f32,
        cells: &mut Cells<LANES>,
    ) {
        let &Body {
            cos,
            sin,
            length,
            wing,
            ..
        } = body;
        // One where a cell is still open and the body reaches it so far.
        let mut open = [0; LANES];
        for at in 0..LANES {
            open[at] = u32::from(cells.glyphs[at] == 0) & u32::from(cells.inks[at] > 0.0);
        }
        let dy = y - body.y;
        // Along the body from the tail (0) to the head (1), and across it, in body lengths.
        let mut body_x = [0.0; LANES];
        let mut body_y = [0.0; LANES];
        for at in 0..LANES {
            let dx = cells.x[at] - body.x;
            body_x[at] = (dx * cos + dy * sin) / length + 0.5;
            body_y[at] = (dy * cos - dx * sin) / length;
            open[at] &= u32::from(body_y[at].abs() <= 0.56)
                & u32::from(body_x[at] >= -0.06)
                & u32::from(body_x[at] <= 1.06);
        }
        if open == [0; LANES] {
            return;
        }
        if body.wiggle != 0.0 {
            for at in 0..LANES {
                if open[at] != 0 {
                    let tail = 1.0 - body_x[at].clamp(0.0, 1.0);
                    body_y[at] += body.wiggle * tail * tail * (body_x[at] * 5.0 - body.beat).sin();
                }
            }
        }
        let pictures = self.sheet.deepest.len() as f32;
        let mut texel = [[0; LANES]; 2];
        let mut share = [[0.0; LANES]; 2];
        for at in 0..LANES {
            // A body on a turn bows toward the turn's middle; the picture is of a straight body.
            let bowed = body_y[at] - body.bend * (body_x[at] - 0.5) * (body_x[at] - 0.5);
            // A wing beat narrows the body across.
            let across = bowed / wing;
            let ux = (body_x[at] - ORIGIN_S as f32) / EXTENT as f32;
            let uy = (across - ORIGIN_N as f32) / EXTENT as f32;
            open[at] &= u32::from(ux >= 0.0)
                & u32::from(ux <= 1.0)
                & u32::from(uy >= 0.0)
                & u32::from(uy <= 1.0);
            let u = (body.picture + ux) / pictures;
            (texel[0][at], share[0][at]) = pixel(u * self.sheet.width as f32 - 0.5);
            (texel[1][at], share[1][at]) = pixel(uy * SIZE as f32 - 0.5);
        }
        let mut corners = [[0; LANES]; 4];
        // Use the sheet's scalar lookup if flat indices need more than 32 bits.
        let scalar = REFERENCE || self.sheet.pixels.len() / 4 > i32::MAX as usize;
        if scalar {
            for at in 0..LANES {
                let (near, ceiling) = self.sheet.corners(texel[0][at], texel[1][at]);
                open[at] &= u32::from(ceiling > body.cutoff);
                for (corners, near) in corners.iter_mut().zip(near) {
                    corners[at] = near;
                }
            }
            if open == [0; LANES] {
                return;
            }
        } else {
            // Clamp all four indices together, then gather. The depth test below
            // subsumes the block ceiling: a red maximum <= 2 decodes below -0.98.
            // Higher cutoffs require wing == 1 and put depth at least 1/127.5 of
            // length * REACH beyond 1.5 cell sums. That sum is then smaller than
            // length * REACH, leaving room for both the 0.2% in widest and rounding.
            let width = self.sheet.width as i32;
            let pixels = self.sheet.pixels.as_chunks::<4>().0;
            let mut indices = [[0; LANES]; 4];
            for at in 0..LANES {
                let x = texel[0][at];
                let y = texel[1][at];
                let x0 = x.clamp(0, width - 1);
                let x1 = x.clamp(-1, width - 2) + 1;
                let y0 = y.clamp(0, SIZE as i32 - 1) * width;
                let y1 = (y.clamp(-1, SIZE as i32 - 2) + 1) * width;
                indices[0][at] = y0 + x0;
                indices[1][at] = y0 + x1;
                indices[2][at] = y1 + x0;
                indices[3][at] = y1 + x1;
            }
            for (corner, indices) in corners.iter_mut().zip(&indices) {
                for at in 0..LANES {
                    corner[at] = u32::from_le_bytes(pixels[indices[at] as usize]);
                }
            }
        }
        // How far inside the outline the cell's middle lies, in scene heights.
        let distance = decode(blend(&corners, 0, &share));
        let mut depth = distance.map(|distance| distance * REACH as f32 * length);
        // Out of the body: along it and across it.
        let normals = || {
            [
                decode(blend(&corners, 1, &share)),
                decode(blend(&corners, 2, &share)),
            ]
        };
        let mut out = [[0.0; LANES]; 2];
        // Without a wing beat the normal cannot change the depth: its two lengths are the same
        // number, and never zero because no decoded byte mix is exactly -1e-6.
        if wing != 1.0 {
            out = normals();
            for at in 0..LANES {
                let along = (out[0][at] + 1e-6) * (out[0][at] + 1e-6);
                let inward = (along + (out[1][at] + 1e-6) * (out[1][at] + 1e-6)).sqrt();
                let across = out[1][at] / wing + 1e-6;
                depth[at] *= inward / (along + across * across).sqrt();
            }
        }
        // The outline is the band of cells it passes through. No normal makes it wider than this,
        // so a deeper cell is filled and a cell as far outside is not reached.
        let widest = 0.501 * (self.cell_x + self.cell_y);
        let (outside, inside) = if body.soft {
            (0.0, 0.0)
        } else {
            (-3.0 * widest, widest)
        };
        // What the outline draws where it passes, and how wide it is there.
        let mut strokes = [0; LANES];
        let mut bands = [0.0; LANES];
        let mut tilt = [[0.0; LANES]; 2];
        let mut edge = 0;
        for at in 0..LANES {
            open[at] &= u32::from(distance[at] >= -0.98) & u32::from(depth[at] > outside);
            edge |= open[at] & u32::from(depth[at] < inside);
        }
        if !REFERENCE && open == [0; LANES] {
            return;
        }
        if edge != 0 {
            if wing == 1.0 {
                out = normals();
            }
            for at in 0..LANES {
                // Turned from the picture's axes to the scene's.
                let across = out[1][at] / wing;
                let normal_x = out[0][at] * cos + across * (-sin) + 1e-6;
                let normal_y = out[0][at] * sin + across * cos + 1e-6;
                let normal = (normal_x * normal_x + normal_y * normal_y).sqrt();
                let (normal_x, normal_y) = (normal_x / normal, normal_y / normal);
                (tilt[0][at], tilt[1][at]) = (normal_x, normal_y);
                bands[at] = 0.5 * (normal_x.abs() * self.cell_x + normal_y.abs() * self.cell_y);
                strokes[at] = stroke(normal_x, normal_y, self.cell_aspect);
            }
        }
        // The hammerhead's shading: light near the edge, dense where the body is thick.
        let base = if body.soft { 0.05 } else { 0.18 };
        let tone = blend(&corners, 3, &share);
        let fill = |bulge: f32, tone: f32, margin: f32| {
            let fill = (base + 0.82 * bulge) * body.fill_strength;
            ramp(fill * tone * (255.0 / PLAIN_TONE as f32) + margin)
        };
        // The estimate is within 1.2e-4 in density. Only a step of the ramp that close asks for
        // `powf`.
        let mut fills = [0; LANES];
        for at in 0..LANES {
            let bulge = bulge((depth[at] / body.reach).max(0.0));
            let low = fill(bulge, tone[at], -2e-4);
            let high = fill(bulge, tone[at], 2e-4);
            fills[at] = low | (u32::from(low != high) * UNSURE);
        }
        let mut glyphs = [0; LANES];
        let mut inks = [0.0; LANES];
        let (outline_ink, fill_ink) = (body.outline_ink, body.fill_ink);
        for at in 0..LANES {
            let shell = u32::from(depth[at] < inside);
            let line = shell & u32::from(depth[at] < bands[at]);
            // The halo hides what is behind it, but only so far out.
            let halo = shell & u32::from(depth[at] <= -bands[at]);
            open[at] &= !(shell & u32::from(depth[at] <= -3.0 * bands[at]));
            let (stroke, fill) = (strokes[at], fills[at]);
            let drawn = if line != 0 { stroke } else { fill };
            glyphs[at] = if halo != 0 { 0 } else { drawn };
            inks[at] = if line != 0 { outline_ink } else { fill_ink };
        }
        let mut unsure = [0; LANES];
        for at in 0..LANES {
            unsure[at] = open[at] & u32::from(glyphs[at] >= UNSURE);
            let ink = inks[at];
            cells.inks[at] *= if open[at] != 0 { ink } else { 1.0 };
        }
        for at in 0..LANES {
            let covered = COVERED | glyphs[at] as u8;
            let was = cells.glyphs[at];
            cells.glyphs[at] = if open[at] != 0 { covered } else { was };
        }
        if unsure == [0; LANES] {
            return;
        }
        for at in (0..LANES).filter(|at| unsure[*at] != 0) {
            let glyph = if depth[at] < inside && depth[at] < bands[at] {
                let along = (tilt[1][at] / self.cell_aspect).abs();
                let slope = tilt[0][at].abs().atan2(along);
                choose(tilt[0][at], tilt[1][at], slope < 0.4, slope > 1.17)
            } else {
                let share = (depth[at] / body.reach).max(0.0);
                fill(share.powf(0.6), tone[at], 0.0)
            };
            cells.glyphs[at] = COVERED | glyph as u8;
        }
    }
}

/// Neighboring cells of a row, copied so that their loops have a fixed length.
struct Cells<const LANES: usize> {
    x: [f32; LANES],
    glyphs: [u8; LANES],
    inks: [f32; LANES],
}

/// The pixel at or before a place on the sheet, and how far past it the place is. The same as
/// `floor`, which not every processor has as a vector instruction.
#[inline(always)]
fn pixel(place: f32) -> (i32, f32) {
    let whole = place as i32;
    let whole = whole - i32::from(whole as f32 > place);
    (whole, place - whole as f32)
}

/// One channel between its four pixels, from bytes to 0 to 1.
#[inline(always)]
fn between(corners: [u32; 4], channel: u32, [x, y]: [f32; 2]) -> f32 {
    let byte = |corner: u32| (corner >> (channel * 8) & 0xff) as i32 as f32 / 255.0;
    let [c00, c10, c01, c11] = corners;
    let (c00, c10, c01, c11) = (byte(c00), byte(c10), byte(c01), byte(c11));
    let top = c00 + (c10 - c00) * x;
    let bottom = c01 + (c11 - c01) * x;
    top + (bottom - top) * y
}

#[inline(always)]
fn blend<const LANES: usize>(
    corners: &[[u32; LANES]; 4],
    channel: u32,
    share: &[[f32; LANES]; 2],
) -> [f32; LANES] {
    let mut out = [0.0; LANES];
    for at in 0..LANES {
        let near = [
            corners[0][at],
            corners[1][at],
            corners[2][at],
            corners[3][at],
        ];
        out[at] = between(near, channel, [share[0][at], share[1][at]]);
    }
    out
}

/// Bytes that stand for -1 to 1.
#[inline(always)]
fn decode<const LANES: usize>(mut channel: [f32; LANES]) -> [f32; LANES] {
    for value in &mut channel {
        *value = (*value * 255.0 - 127.5) / 127.5;
    }
    channel
}

impl Body {
    // A block with ambiguous normals can have a high ceiling even far outside
    // the shape. Scan the actual reds from both edges, including one column
    // of the neighboring pictures for filtering. The same cutoff proof applies.
    fn trim(&mut self, sheet: &ShapeSheet, picture: usize) {
        let pixels = sheet.pixels.as_chunks::<4>().0;

        let left = (picture * SIZE).saturating_sub(1);
        let right = ((picture + 1) * SIZE + 1).min(sheet.width);
        let reaches = |y: usize| {
            let i = y * sheet.width;
            pixels[i + left..i + right]
                .iter()
                .fold(0, |v, p| v.max(p[0]))
                > self.cutoff
        };
        let top = (0..SIZE).find(|&y| reaches(y)).unwrap_or(SIZE);
        let bottom = (top..SIZE).rfind(|&y| reaches(y)).map_or(0, |y| y + 1);
        let edge = |y: f64| (y * EXTENT / SIZE as f64 + ORIGIN_N) * self.wing as f64;
        // The bend multiplier is at most 0.56². Allow a full pixel past
        // the first/last row (half for filtering, half for rounding). With
        // wing >= .19 this leaves .00081 body lengths. Even 10 roundings at
        // scene width 16 divided by length .02 cost less than .00048.
        let bow = self.bend as f64 * 0.32;
        let swing = self.wiggle.abs() as f64;
        if top > 0 {
            self.across[0] = self.across[0].max(edge(top as f64 - 1.0) - swing + bow.min(0.));
        }
        if bottom < SIZE {
            self.across[1] = self.across[1].min(edge(bottom as f64 + 1.0) + swing + bow.max(0.));
        }
    }

    /// Limits the body to the blocks of its picture that hold anything above the cutoff. False
    /// when none does.
    fn narrow(&mut self, sheet: &ShapeSheet, picture: usize) -> bool {
        let Some([left, top, right, bottom]) = sheet.drawn(picture, self.cutoff) else {
            return false;
        };
        // One pixel to spare for rounding. The picture's own edge is no limit.
        let edge = |pixel: usize, origin: f64, spare: f64| {
            (pixel as f64 + 0.5 + spare) / SIZE as f64 * EXTENT + origin
        };
        if left > 0 {
            self.along[0] = self.along[0].max(edge(left, ORIGIN_S, -1.0));
        }
        if right < SIZE {
            self.along[1] = self.along[1].min(edge(right, ORIGIN_S, 1.0));
        }
        // The swing of the tail and the bow move a cell across the picture by at most this much.
        let tail = 1.0 - self.along[0].clamp(0.0, 1.0);
        let swing = self.wiggle.abs() as f64 * tail * tail;
        let end = self.along.map(|along| (along - 0.5).powi(2));
        let bow = self.bend as f64 * end[0].max(end[1]);
        let wing = self.wing as f64;
        if top > 0 {
            let least = edge(top, ORIGIN_N, -1.0) * wing - swing + bow.min(0.0);
            self.across[0] = self.across[0].max(least);
        }
        if bottom < SIZE {
            let most = edge(bottom, ORIGIN_N, 1.0) * wing + swing + bow.max(0.0);
            self.across[1] = self.across[1].min(most);
        }
        true
    }

    /// The columns whose middle can lie within the body's limits on the row at `y`, with a cell to
    /// spare on either side.
    fn columns(&self, y: f32, cell_x: f32, cols: usize) -> std::ops::Range<usize> {
        let dy = y as f64 - self.y as f64;
        let (cos, sin, length) = (self.cos as f64, self.sin as f64, self.length as f64);
        let mut from = -0.8 * length;
        let mut to = 0.8 * length;
        let mut within = |limits: [f64; 2], slope: f64, offset: f64| {
            if slope.abs() < 1e-3 {
                // Nearly level with the row: the whole row is inside the limits, or none of it.
                let spare = 1e-3 * length;
                if limits[0] * length > offset + spare || limits[1] * length < offset - spare {
                    to = f64::NEG_INFINITY;
                }
                return;
            }
            let ends = limits.map(|limit| (limit * length - offset) / slope);
            from = from.max(ends[0].min(ends[1]));
            to = to.min(ends[0].max(ends[1]));
        };
        within(self.along.map(|along| along - 0.5), cos, dy * sin);
        within(self.across, -sin, dy * cos);
        if from > to {
            // The spare cells could still touch; the limits themselves already have room.
            return 0..0;
        }
        let column = |x: f64| ((self.x as f64 + x) / cell_x as f64 - 0.5).clamp(-1.0, cols as f64);
        let start = (column(from).floor() - 1.0).max(0.0) as usize;
        let end = ((column(to).ceil() + 2.0) as usize).min(cols);
        start.min(end)..end
    }
}

/// Marks a glyph an estimate cannot decide: a density at a step of the ramp, or a slope at the
/// angle where one stroke gives way to the next.
const UNSURE: u32 = 0x40;

/// The outline stroke for an outward normal, in scene units with y downward.
#[inline(always)]
fn stroke(normal_x: f32, normal_y: f32, cell_aspect: f32) -> u32 {
    // The tangents of 0.4 and 1.17, the angles where one stroke gives way to the next.
    const LEVEL: f32 = 0.422_793_23;
    const STEEP: f32 = 2.359_980_8;
    let along = (normal_y / cell_aspect).abs();
    let level = normal_x.abs() - along * LEVEL;
    let steep = normal_x.abs() - along * STEEP;
    let unsure = u32::from(level.abs() < 1e-4) | u32::from(steep.abs() < 1e-4);
    choose(normal_x, normal_y, level < 0.0, steep > 0.0) | (unsure * UNSURE)
}

#[inline(always)]
fn choose(normal_x: f32, normal_y: f32, level: bool, steep: bool) -> u32 {
    let flat = if normal_y > 0.0 { STROKE } else { DASH };
    // The stroke runs across the normal, so its two directions have one sign when these differ.
    let slant = if -normal_y * normal_x < 0.0 {
        RISING
    } else {
        FALLING
    };
    let turned = if steep { UPRIGHT } else { slant };
    if level { flat } else { turned }
}

#[cfg(test)]
mod tests {
    use super::super::definition::{SceneId, scene_definition};
    use super::super::shapes::shapes_for;
    use super::*;

    /// Leaving out cells a body cannot reach must not leave out one it does.
    #[test]
    fn narrowed_bodies_cover_the_same_cells() {
        let metrics = CellMetrics {
            cell_w: 3.5,
            cell_h: 7.5,
            cols: 180,
            rows: 60,
        };
        let xs: Vec<f32> = (0..metrics.cols)
            .map(|col| (col as f32 + 0.5) * (3.5 / 7.5) / 60.0)
            .collect();
        let mut covered = 0;
        for id in SceneId::ALL {
            for time in [3.0, 41.5, 97.25, 211.0, 5_003.4] {
                let place = || Figures::place(scene_definition(id), shapes_for(id), time, &metrics);
                let narrowed = place();
                let mut whole = place();
                for body in &mut whole.bodies {
                    body.cutoff = 2;
                    body.along = [-0.061, 1.061];
                    body.across = [-0.561, 0.561];
                }
                for row in 0..metrics.rows {
                    let y = (row as f32 + 0.5) / 60.0;
                    let draw = |figures: &Figures| {
                        let mut glyphs = vec![0; xs.len()];
                        let mut inks = vec![1.0; xs.len()];
                        figures.draw(y, &xs, &(xs.len()..xs.len()), &mut glyphs, &mut inks);
                        (glyphs, inks)
                    };
                    let drawn = draw(&narrowed);
                    covered += drawn.0.iter().filter(|glyph| **glyph != 0).count();
                    assert_eq!(drawn, draw(&whole), "{id:?} at {time}, row {row}");
                }
            }
        }
        assert!(covered > 1_000);
    }
}
