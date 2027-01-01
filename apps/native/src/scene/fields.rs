//! Port of `apps/desktop/src/components/brand/scene-fields.ts`.
//!
//! Each field fills the background of a scene: at scene point `p` (scene heights, y downward) it
//! gives a density on the ink ramp, or a glyph with its own ink. Arithmetic stays in `f32` to match
//! the WebGL shaders.
//!
//! A [`Ground`] keeps what a field owes to the grid alone. A frame then only computes what moves:
//! noise is hashed once for each lattice point instead of once for each cell, cells that can never
//! show anything are not visited, and wave and ring densities are estimated a row at a time. An
//! estimate only decides a glyph it cannot get wrong. Near a step of the ramp the exact formula does.

use super::definition::Field;
use super::estimate::{negative_exp, sine};
use super::frame::{FALLING, RISING, UPRIGHT, ramp};

#[inline]
fn fract(value: f32) -> f32 {
    value - value.floor()
}

#[inline]
fn mix(from: f32, to: f32, share: f32) -> f32 {
    from + (to - from) * share
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
    let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn hash(x: f32, y: f32) -> f32 {
    let mut qx = fract(x * 0.1031);
    let mut qy = fract(y * 0.1031);
    let mut qz = fract(x * 0.1031);
    let added = qx * (qy + 33.33) + qy * (qz + 33.33) + qz * (qx + 33.33);
    qx += added;
    qy += added;
    qz += added;
    fract((qx + qy) * qz)
}

// Each displacement depends on the *undistorted* coordinate on just one axis.
// Share those terms without regrouping any of the three wave phases in f32.
#[derive(Clone, Copy)]
struct WaterColumn {
    qx: f32,
    dy: f32,
    lx2: f32,
}

impl WaterColumn {
    fn new(px: f32, aspect: f32, time: f32) -> Self {
        let qx = px * 8.0;
        let t = time * 0.1;
        let dy = 0.6 * (qx * 0.8 - t * 0.8).cos();
        let lx = px - 0.76 * aspect;
        Self {
            qx,
            dy,
            lx2: lx * lx,
        }
    }
}

#[derive(Clone, Copy)]
struct WaterRow {
    qy: f32,
    dx: f32,
    ly2: f32,
    t: f32,
}

impl WaterRow {
    fn new(py: f32, time: f32) -> Self {
        let qy = py * 8.0;
        let t = time * 0.1;
        let dx = 0.6 * (qy * 0.9 + t).sin();
        let ly = py - 0.05;
        Self {
            qy,
            dx,
            ly2: ly * ly,
            t,
        }
    }

    #[inline]
    fn ridge(self, column: WaterColumn) -> f32 {
        let qx = column.qx + self.dx;
        let qy = self.qy + column.dy;
        let t = self.t;
        let wave =
            (qx * 1.9 + t).sin() + (qy * 2.3 - t * 1.3).sin() + ((qx + qy) * 1.4 + t * 0.7).sin();
        1.0 - wave.abs() / 3.0
    }

    /// How strongly the light falls on a cell: brightest near the top right.
    #[inline]
    fn light(self, lx2: f32) -> f32 {
        let light = 1.0 - smoothstep(0.0, 1.3, (lx2 + self.ly2).sqrt());
        0.25 + 0.75 * light
    }

    /// Light on water seen from above: a slow net of bright lines with a softer glow beside them.
    #[inline]
    fn density(self, ridge: f32, light: f32) -> f32 {
        let lines = 0.36 * ridge.max(0.0).powf(16.0) + 0.5 * 0.17 * ridge.powi(4);
        lines * light
    }

    /// `strength * density(ridge(column), light)` for a run of columns, within `RAMP_MARGIN` once
    /// it is a place on the ramp. The phases are exact; the sines and the power are not.
    fn estimate(self, columns: &[WaterColumn], light: &[f32], strength: f32, out: &mut [f32]) {
        let t = self.t;
        for ((out, column), &light) in out.iter_mut().zip(columns).zip(light) {
            let qx = column.qx + self.dx;
            let qy = self.qy + column.dy;
            let wave =
                sine(qx * 1.9 + t) + sine(qy * 2.3 - t * 1.3) + sine((qx + qy) * 1.4 + t * 0.7);
            *out = lines(wave) * light * strength;
        }
    }
}

/// The sine and cosine of the part of each wave's phase that belongs to a column. A row adds its
/// own part by the angle sum, so no cell needs a sine of its own.
#[derive(Default)]
struct Turns([[Vec<f32>; 2]; 3]);

impl Turns {
    fn fill(&mut self, columns: &[WaterColumn]) {
        let phases: [fn(&WaterColumn) -> f32; 3] = [
            |column| column.qx * 1.9,
            |column| column.dy * 2.3,
            |column| (column.qx + column.dy) * 1.4,
        ];
        for ([sines, cosines], phase) in self.0.iter_mut().zip(phases) {
            sines.clear();
            cosines.clear();
            for column in columns {
                let (sine, cosine) = phase(column).sin_cos();
                sines.push(sine);
                cosines.push(cosine);
            }
        }
    }

    /// The same as `WaterRow::estimate`, but the phases are not exact either: they are off by up
    /// to `PHASE_ERROR` times the largest number in them.
    fn estimate(
        &self,
        water: WaterRow,
        range: std::ops::Range<usize>,
        light: &[f32],
        strength: f32,
        out: &mut [f32],
    ) {
        let t = water.t;
        let [(s0, c0), (s1, c1), (s2, c2)] = [
            water.dx * 1.9 + t,
            water.qy * 2.3 - t * 1.3,
            (water.dx + water.qy) * 1.4 + t * 0.7,
        ]
        .map(f32::sin_cos);
        let len = out.len();
        let [[a0, b0], [a1, b1], [a2, b2]] = &self.0;
        let [a0, b0, a1, b1, a2, b2] =
            [a0, b0, a1, b1, a2, b2].map(|line| &line[range.clone()][..len]);
        let light = &light[..len];
        for at in 0..len {
            let wave = (a0[at] * c0 + b0[at] * s0)
                + (a1[at] * c1 + b1[at] * s1)
                + (a2[at] * c2 + b2[at] * s2);
            out[at] = lines(wave) * light[at] * strength;
        }
    }
}

/// `WaterRow::density` before the light falls on it, for the sum of the three waves.
#[inline(always)]
fn lines(wave: f32) -> f32 {
    let ridge = 1.0 - wave.abs() * (1.0 / 3.0);
    let square = ridge * ridge;
    let fourth = square * square;
    let eighth = fourth * fourth;
    0.36 * (eighth * eighth) + 0.085 * fourth
}

/// Where a drop falls, its outer ring and how far it has faded are shared by the whole frame.
struct Drop {
    x: f32,
    y: f32,
    radius: f32,
    fade: f32,
}

const RINGS: usize = 3;
const RING_GAP: f32 = 0.035;
const RING_WIDTH: f32 = 0.0055;

// Only the nearest live ring of a drop is needed for an estimate. The other
// two are at least half a gap and a full gap away (3.18 and 6.36 widths,
// rounded down). In ramp steps, 7 * 10 * .62 * (exp(-3.18²) + exp(-6.36²)
// + 2 * 1e-6) < .00186, including negative_exp error. Even 21 additions at
// density < 5 cost < .000063 more. Near a step, ripples still sums every ring.
const RING_MARGIN: f32 = 0.002;

fn drops(aspect: f32, time: f32) -> [Drop; 7] {
    std::array::from_fn(|drop| {
        let drop = drop as f32;
        let turn = time / (9.0 + drop * 0.7) + drop * 0.37;
        let age = fract(turn);
        let count = turn.floor().rem_euclid(512.0);
        Drop {
            x: hash(drop, count) * aspect,
            y: hash(count, drop + 9.0),
            radius: age * 0.3,
            fade: (1.0 - age).max(0.0).powf(1.4),
        }
    })
}

/// Still water with drops falling on it: rings that widen and fade, each time somewhere else.
fn ripples(px: f32, py: f32, water: f32, drops: &[Drop]) -> f32 {
    let mut density = 0.55 * water;
    for drop in drops {
        let dx = px - drop.x;
        let dy = py - drop.y;
        let away = (dx * dx + dy * dy).sqrt();
        for ring in 0..RINGS {
            let ring = ring as f32;
            let radius = drop.radius - ring * RING_GAP;
            if radius <= 0.0 {
                break;
            }
            let edge = (away - radius) / RING_WIDTH;
            // exp(-121) rounds to zero even with f32 subnormals. Subsequent
            // rings are smaller, so a point outside stays outside.
            if edge > 11.0 {
                break;
            }
            if edge >= -11.0 {
                density += 0.62 * (-edge * edge).exp() * drop.fade * (1.0 - 0.25 * ring);
            }
        }
    }
    density
}

impl Drop {
    /// Adds the rings to a row of estimates. Past four widths a ring is below 1e-7.
    fn estimate<const REFERENCE: bool>(&self, xs: &[f32], py: f32, from: usize, out: &mut [f32]) {
        const SEEN: f32 = 4.0 * RING_WIDTH;
        let dy = py - self.y;
        let outer = self.radius + SEEN;
        if dy.abs() > outer {
            return;
        }
        // The first middle lies half a column in. One spare column on either side covers the
        // rounding of these bounds.
        let cell = 2.0 * xs[0];
        let column = |x: f32| (x / cell - 0.5).clamp(0.0, (from + out.len()) as f32) as usize;
        let half = (outer * outer - dy * dy).max(0.0).sqrt() + 2.0 * cell;
        let start = column(self.x - half).max(from);
        let end = (column(self.x + half) + 1).min(from + out.len());
        let smallest = (0..RINGS)
            .map(|ring| self.radius - ring as f32 * RING_GAP)
            .rfind(|radius| *radius > 0.0);
        let Some(smallest) = smallest else { return };
        // The still water inside the smallest ring.
        let inner = smallest - SEEN;
        let hole = if inner > dy.abs() {
            (inner * inner - dy * dy).sqrt() - 2.0 * cell
        } else {
            0.0
        };
        let (left, right) = if hole > 0.0 {
            (
                column(self.x - hole) + 1,
                column(self.x + hole).max(column(self.x - hole) + 1),
            )
        } else {
            (end, end)
        };
        for (start, end) in [(start, end.min(left)), (start.max(right), end)] {
            if start >= end {
                continue;
            }
            #[cfg(test)]
            if REFERENCE {
                for ring in 0..RINGS {
                    let ring = ring as f32;
                    let radius = self.radius - ring * RING_GAP;
                    if radius <= 0.0 {
                        break;
                    }
                    let strength = 0.62 * self.fade * (1.0 - 0.25 * ring);
                    for (out, &x) in out[start - from..end - from]
                        .iter_mut()
                        .zip(&xs[start..end])
                    {
                        let dx = x - self.x;
                        let away = (dx * dx + dy * dy).sqrt();
                        let edge = (away - radius) / RING_WIDTH;
                        *out += strength * negative_exp(edge * edge);
                    }
                }
                continue;
            }
            let last = if self.radius > 2.0 * RING_GAP {
                2.0
            } else if self.radius > RING_GAP {
                1.0
            } else {
                0.0
            };
            for (out, &x) in out[start - from..end - from]
                .iter_mut()
                .zip(&xs[start..end])
            {
                let dx = x - self.x;
                let away = (dx * dx + dy * dy).sqrt();
                let ring = ((self.radius - away) / RING_GAP)
                    .round_ties_even()
                    .max(0.)
                    .min(last);
                let radius = self.radius - ring * RING_GAP;
                let strength = 0.62 * self.fade * (1.0 - 0.25 * ring);
                let edge = (away - radius) / RING_WIDTH;
                *out += strength * negative_exp(edge * edge);
            }
        }
    }
}

/// Four octaves of value noise over the grid, at `x` for each column and `y` for each row. Every
/// value equals `layered(x, y)`: only the order in which its parts are computed differs.
#[derive(Default)]
struct Layers {
    octaves: [Octave; 4],
    line: Vec<f32>,
}

const OCTAVES: [(f32, f32); 4] = [(1.0, 0.0), (2.1, 7.0), (4.3, 3.0), (8.7, 0.0)];

#[derive(Default)]
struct Octave {
    /// The first column of each lattice cell, and the lattice cell.
    cells: Vec<(usize, f32)>,
    shares: Vec<f32>,
    /// The lattice line `above` belongs to; `below` is the next one.
    line: Option<f32>,
    above: Vec<f32>,
    below: Vec<f32>,
}

impl Octave {
    fn columns(&mut self, xs: impl Iterator<Item = f32>) {
        self.cells.clear();
        self.shares.clear();
        self.line = None;
        for (col, x) in xs.enumerate() {
            let ix = x.floor();
            if self.cells.last().is_none_or(|(_, last)| *last != ix) {
                self.cells.push((col, ix));
            }
            let share = x - ix;
            self.shares.push(share * share * (3.0 - 2.0 * share));
        }
    }

    fn spread(cells: &[(usize, f32)], shares: &[f32], iy: f32, out: &mut Vec<f32>) {
        out.resize(shares.len(), 0.0);
        for (at, &(start, ix)) in cells.iter().enumerate() {
            let end = cells.get(at + 1).map_or(shares.len(), |next| next.0);
            let (left, right) = (hash(ix, iy), hash(ix + 1.0, iy));
            for (out, &share) in out[start..end].iter_mut().zip(&shares[start..end]) {
                *out = mix(left, right, share);
            }
        }
    }

    /// Readies the two lattice lines around `y` and returns the share between them.
    fn row(&mut self, y: f32) -> f32 {
        let iy = y.floor();
        if self.line != Some(iy) {
            if self.line == Some(iy - 1.0) {
                std::mem::swap(&mut self.above, &mut self.below);
            } else {
                Self::spread(&self.cells, &self.shares, iy, &mut self.above);
            }
            Self::spread(&self.cells, &self.shares, iy + 1.0, &mut self.below);
            self.line = Some(iy);
        }
        let share = y - iy;
        share * share * (3.0 - 2.0 * share)
    }
}

impl Layers {
    fn columns(&mut self, xs: impl Iterator<Item = f32> + Clone) {
        for (octave, (scale, offset)) in self.octaves.iter_mut().zip(OCTAVES) {
            // `noise(x, y)` takes the first octave as it is; `x * 1.0 + 0.0` keeps those bits.
            octave.columns(xs.clone().map(|x| x * scale + offset));
        }
    }

    /// The noise of every column in `range` at `y`; the rest of the line is stale.
    fn row(&mut self, y: f32, range: std::ops::Range<usize>) -> &[f32] {
        let mut shares = [0.0; 4];
        for ((octave, share), (scale, offset)) in
            self.octaves.iter_mut().zip(&mut shares).zip(OCTAVES)
        {
            *share = octave.row(y * scale + offset);
        }
        self.line.resize(self.octaves[0].shares.len(), 0.0);
        let [a, b, c, d] = &self.octaves;
        let out = &mut self.line[range.clone()];
        let len = out.len();
        let (a0, a1) = (
            &a.above[range.clone()][..len],
            &a.below[range.clone()][..len],
        );
        let (b0, b1) = (
            &b.above[range.clone()][..len],
            &b.below[range.clone()][..len],
        );
        let (c0, c1) = (
            &c.above[range.clone()][..len],
            &c.below[range.clone()][..len],
        );
        let (d0, d1) = (
            &d.above[range.clone()][..len],
            &d.below[range.clone()][..len],
        );
        for at in 0..len {
            out[at] = 0.53 * mix(a0[at], a1[at], shares[0])
                + 0.27 * mix(b0[at], b1[at], shares[1])
                + 0.14 * mix(c0[at], c1[at], shares[2])
                + 0.06 * mix(d0[at], d1[at], shares[3]);
        }
        &self.line
    }
}

/// A star that twinkles, or a speck of the Milky Way that shows while the noise there is high.
struct Star {
    col: usize,
    pick: f32,
    size: f32,
    /// The share of the Milky Way here; `None` for a star.
    band: Option<f32>,
}

/// A flower, a dot, or a blade whose lean starts at `lean`.
struct Plant {
    col: usize,
    /// The glyph of a plant that never moves; 0 for a blade.
    still: u8,
    lean: f32,
}

/// Something listed by row, its columns ascending.
struct ByRow<T> {
    items: Vec<T>,
    ends: Vec<usize>,
}

impl<T> ByRow<T> {
    fn collect(rows: usize, mut row: impl FnMut(usize, &mut Vec<T>)) -> Self {
        let mut items = Vec::new();
        let ends = (0..rows)
            .map(|at| {
                row(at, &mut items);
                items.len()
            })
            .collect();
        Self { items, ends }
    }

    fn row(&self, row: usize) -> &[T] {
        let start = if row == 0 { 0 } else { self.ends[row - 1] };
        &self.items[start..self.ends[row]]
    }
}

enum Kind {
    Water {
        /// `0.25 + 0.75 * light` for each cell.
        light: Vec<f32>,
        ripples: bool,
    },
    Stars(ByRow<Star>),
    Grass(ByRow<Plant>),
    /// The hash of each row that carries a streak.
    Wind(Vec<Option<f32>>),
}

/// The part of a field that depends on the grid but not on time, and its working lines.
pub(super) struct Ground {
    aspect: f32,
    xs: Vec<f32>,
    rows: usize,
    kind: Kind,
    waves: Vec<WaterColumn>,
    turns: Turns,
    /// How far a ramp position estimated from `turns` may be from the exact one.
    margin: f32,
    drops: Option<[Drop; 7]>,
    layers: Layers,
    density: Vec<f32>,
    #[cfg(test)]
    codes: Vec<u8>,
}

const FLOWER: u8 = 7;
const DOT: u8 = 1;
const STAR: f32 = 0.9945;

/// The code of a cell whose estimate is too close to a step of the ramp.
const UNSURE: u8 = 0xff;
/// How far an estimated ramp position may be from the exact one, with room to spare. `sine` and
/// `negative_exp` are within 1e-6, a density moves at most 2.1 times as far as its three sines and
/// a cell adds up to 21 rings; together that is below 3e-4 of a ramp step.
const RAMP_MARGIN: f32 = 1e-3;
/// An exact phase and one from an angle sum are both rounded a few times, by at most 2^-24 of the
/// largest number in them each time. Together they differ by less than four such steps.
const PHASE_ERROR: f32 = 4.0 / 16_777_216.0;
/// With this margin about one cell in fifty is unsure. Later, the sines are worth it again.
const LARGEST_MARGIN: f32 = 1e-2;
/// Up to this phase `sine` keeps its accuracy: more than a week of scene time.
const LARGEST_PHASE: f32 = 100_000.0;

/// The place on the shifted grid whose water lies under the ripples.
fn beneath(place: f32) -> f32 {
    place * 0.8 + 3.0
}

impl Ground {
    pub(super) fn new(field: Field, xs: Vec<f32>, rows: usize, aspect: f32) -> Self {
        let cols = xs.len();
        let y = |row: usize| (row as f32 + 0.5) / rows as f32;
        let mut layers = Layers::default();
        let mut picks = Vec::with_capacity(cols);
        let mut pick = |row: usize| {
            picks.clear();
            picks.extend((0..cols).map(|col| hash(col as f32, row as f32)));
            std::mem::take(&mut picks)
        };
        let kind = match field {
            Field::Water | Field::Ripples => {
                let ripples = field == Field::Ripples;
                let under = |place| if ripples { beneath(place) } else { place };
                let columns: Vec<_> = xs
                    .iter()
                    .map(|&x| WaterColumn::new(under(x), aspect, 0.0).lx2)
                    .collect();
                let mut light = Vec::with_capacity(cols * rows);
                for row in 0..rows {
                    let water = WaterRow::new(under(y(row)), 0.0);
                    light.extend(columns.iter().map(|&lx2| water.light(lx2)));
                }
                Kind::Water { light, ripples }
            }
            Field::Stars => Kind::Stars(ByRow::collect(rows, |row, stars| {
                let line = pick(row);
                for (col, &pick) in line.iter().enumerate() {
                    if (0.2..=STAR).contains(&pick) {
                        continue;
                    }
                    let band = (pick < 0.2).then(|| {
                        let px = xs[col];
                        let across = y(row) - 0.95 + 0.62 * px / aspect + 0.12 * (px * 3.0).sin();
                        let band = (across * 2.3).powi(2);
                        (-band).exp()
                    });
                    // The noise can only dim the band, so most specks never show.
                    if band.is_some_and(|band| pick >= 0.2 * band) {
                        continue;
                    }
                    stars.push(Star {
                        col,
                        pick,
                        size: hash(col as f32 + 71.0, row as f32 + 71.0),
                        band,
                    });
                }
            })),
            Field::Grass => {
                layers.columns(xs.iter().map(|&x| x * 3.0 + 20.0));
                Kind::Grass(ByRow::collect(rows, |row, plants| {
                    let growth = layers.row(y(row) * 3.0 + 20.0, 0..cols);
                    for (col, &pick) in pick(row).iter().enumerate() {
                        let still = if pick > 0.9975 {
                            FLOWER
                        } else if pick < 0.1 + 0.3 * smoothstep(0.25, 0.8, growth[col]) {
                            0
                        } else if pick < 0.5 {
                            DOT
                        } else {
                            continue;
                        };
                        plants.push(Plant {
                            col,
                            still,
                            lean: 0.35 * (hash(col as f32 + 13.0, row as f32 + 13.0) - 0.5),
                        });
                    }
                }))
            }
            Field::Wind => Kind::Wind(
                (0..rows)
                    .map(|row| hash(row as f32, 3.0))
                    .map(|row| (row > 0.62).then_some(row))
                    .collect(),
            ),
        };
        Self {
            aspect,
            xs,
            rows,
            kind,
            waves: Vec::new(),
            turns: Turns::default(),
            margin: 0.0,
            drops: None,
            layers,
            density: Vec::new(),
            #[cfg(test)]
            codes: Vec::new(),
        }
    }

    pub(super) fn xs(&self) -> &[f32] {
        &self.xs
    }

    /// Computes what one frame shares between its rows.
    pub(super) fn begin(&mut self, time: f32) {
        let xs = self.xs.iter();
        match &self.kind {
            Kind::Water { ripples, .. } => {
                let ripples = *ripples;
                self.drops = ripples.then(|| drops(self.aspect, time));
                self.waves.clear();
                self.waves.extend(xs.map(|&x| {
                    WaterColumn::new(if ripples { beneath(x) } else { x }, self.aspect, time)
                }));
                let lowest = 8.0 * if ripples { beneath(1.0) } else { 1.0 };
                let right = self.waves.last().map_or(0.0, |wave| wave.qx);
                let largest = 2.3 * (right + lowest + 1.2) + 1.3 * (time * 0.1).abs();
                // Three phases, 2.1 times their density, ten steps on the ramp.
                self.margin = RAMP_MARGIN + 3.0 * 2.1 * 10.0 * PHASE_ERROR * largest;
                if self.margin <= LARGEST_MARGIN {
                    self.turns.fill(&self.waves);
                }
            }
            Kind::Stars(_) => self.layers.columns(xs.map(|&x| x * 3.2 + time * 0.004)),
            Kind::Grass(_) => self.layers.columns(xs.map(|&x| x * 2.2 - time * 0.11)),
            Kind::Wind(_) => self.layers.columns(xs.map(|&x| x * 1.3 - time * 0.01)),
        }
    }

    /// Writes the glyphs of `row` between `range` where `glyphs` is still open, and the ink of
    /// those that bring their own.
    pub(super) fn draw(
        &mut self,
        row: usize,
        range: std::ops::Range<usize>,
        time: f32,
        glyphs: &mut [u8],
        inks: &mut [f32],
    ) {
        if range.is_empty() {
            return;
        }
        let py = (row as f32 + 0.5) / self.rows as f32;
        let cols = self.xs.len();
        match &self.kind {
            Kind::Water { light, .. } => {
                let water = WaterRow::new(self.drops.as_ref().map_or(py, |_| beneath(py)), time);
                let light = &light[row * cols..(row + 1) * cols];
                let exact = |col: usize| {
                    let wave = self.waves[col];
                    let density = water.density(water.ridge(wave), light[col]);
                    match &self.drops {
                        None => density,
                        Some(drops) => ripples(self.xs[col], py, density, drops),
                    }
                };
                let line = &mut glyphs[range.clone()];
                let reach = 1.3 * water.t.abs() + 20.0 * (self.aspect + 8.0);
                if reach >= LARGEST_PHASE || !reach.is_finite() {
                    for (col, glyph) in line.iter_mut().enumerate() {
                        if *glyph == 0 {
                            *glyph = ramp(exact(range.start + col)) as u8;
                        }
                    }
                    return;
                }

                let density = &mut self.density;
                density.resize(range.len(), 0.0);
                let light = &light[range.clone()];
                let strength = if self.drops.is_some() { 0.55 } else { 1.0 };
                let mut margin = if self.margin <= LARGEST_MARGIN {
                    self.turns
                        .estimate(water, range.clone(), light, strength, density);
                    self.margin
                } else {
                    water.estimate(&self.waves[range.clone()], light, strength, density);
                    RAMP_MARGIN
                };
                if let Some(drops) = &self.drops {
                    for drop in drops {
                        drop.estimate::<false>(&self.xs, py, range.start, density);
                    }
                    margin += RING_MARGIN;
                }
                for (glyph, &density) in line.iter_mut().zip(density.iter()) {
                    let place = density.min(1.0) * 10.0 + 0.5;
                    let low = (place - margin) as i32;
                    let high = (place + margin) as i32;
                    let code = if low == high { low as u8 } else { UNSURE };
                    *glyph = if *glyph == 0 { code } else { *glyph };
                }
                // Only UNSURE has bit 6 set. Keep covered glyphs (bit 7) intact.
                let resolve = |start: usize, cells: &mut [u8]| {
                    for (col, glyph) in cells.iter_mut().enumerate() {
                        if *glyph == UNSURE {
                            *glyph = ramp(exact(start + col)) as u8;
                        }
                    }
                };
                let (chunks, tail) = line.as_chunks_mut::<8>();
                for (at, chunk) in chunks.iter_mut().enumerate() {
                    if u64::from_ne_bytes(*chunk) & 0x4040_4040_4040_4040 != 0 {
                        resolve(range.start + at * 8, chunk);
                    }
                }
                resolve(range.start + chunks.len() * 8, tail);
            }
            Kind::Stars(stars) => {
                let stars = stars.row(row);
                let start = stars.partition_point(|star| star.col < range.start);
                let end = stars.partition_point(|star| star.col < range.end);
                let stars = &stars[start..end];
                let mut specks = stars.iter().filter(|star| star.band.is_some());
                let noise = match (specks.next(), specks.next_back()) {
                    (None, _) => &[],
                    (Some(first), last) => {
                        let last = last.unwrap_or(first);
                        self.layers.row(py * 3.2, first.col..last.col + 1)
                    }
                };
                Self::stars(stars, noise, time, glyphs);
            }
            Kind::Grass(plants) => {
                let gusts = self.layers.row(py * 1.7 + time * 0.02, range.clone());
                let plants = plants.row(row);
                let start = plants.partition_point(|plant| plant.col < range.start);
                let end = plants.partition_point(|plant| plant.col < range.end);
                for plant in &plants[start..end] {
                    let col = plant.col;
                    if glyphs[col] != 0 {
                        continue;
                    }
                    let gust = gusts[col];
                    let lean = gust * 2.0 - 1.0 + plant.lean;
                    let blade = if lean > 0.09 {
                        RISING
                    } else if lean < -0.16 {
                        FALLING
                    } else {
                        UPRIGHT
                    };
                    let (glyph, ink) = match plant.still {
                        0 => (blade as u8, 0.16 + 0.5 * smoothstep(0.42, 0.72, gust)),
                        FLOWER => (FLOWER, 0.8),
                        dot => (dot, 0.3),
                    };
                    glyphs[col] = glyph;
                    inks[col] *= ink;
                }
            }
            Kind::Wind(rows) => {
                let Some(hashed) = rows[row] else { return };
                self.wind(row, hashed, range, time, glyphs);
            }
        }
    }

    /// Stars that twinkle slowly. The Milky Way is only more and fainter stars, never a tint.
    fn stars(stars: &[Star], noise: &[f32], time: f32, glyphs: &mut [u8]) {
        for star in stars {
            if glyphs[star.col] != 0 {
                continue;
            }
            let size = star.size;
            let density = if let Some(band) = star.band {
                let dust = band * smoothstep(0.3, 0.75, noise[star.col]);
                if star.pick >= 0.2 * dust {
                    continue;
                }
                0.1 + 0.16 * size * dust
            } else {
                let twinkle = 0.5 + 0.5 * (time * (0.3 + size) + size * 60.0).sin();
                mix(0.25, 0.95, size * size) * mix(0.45, 1.0, twinkle)
            };
            glyphs[star.col] = ramp(density) as u8;
        }
    }

    /// Thin streaks of high wind, drifting at different speeds.
    fn wind(
        &mut self,
        row: usize,
        hashed: f32,
        range: std::ops::Range<usize>,
        time: f32,
        glyphs: &mut [u8],
    ) {
        let drift = time * (0.02 + 0.03 * hashed);
        let place = |x: f32| (x * 1.6 - drift) * 1.8 + hashed * 40.0;
        let y = row as f32 * 0.37;
        let iy = y.floor();
        let fy = y - iy;
        let fy = fy * fy * (3.0 - 2.0 * fy);
        let mut calm_ready = false;
        let mut start = range.start;
        while start < range.end {
            // The streak's noise only changes its lattice cell every few hundred columns.
            let ix = place(self.xs[start]).floor();
            let end = start
                + self.xs[start..range.end]
                    .partition_point(|&x| place(x).floor() <= ix)
                    .max(1);
            let corners = [
                hash(ix, iy),
                hash(ix + 1.0, iy),
                hash(ix, iy + 1.0),
                hash(ix + 1.0, iy + 1.0),
            ];
            let run = start..end;
            start = end;
            // A mix stays between its ends but for rounding.
            if corners.iter().all(|corner| *corner < 0.6599) {
                continue;
            }
            for col in run {
                if glyphs[col] != 0 {
                    continue;
                }
                let fx = place(self.xs[col]) - ix;
                let fx = fx * fx * (3.0 - 2.0 * fx);
                let noise = mix(
                    mix(corners[0], corners[1], fx),
                    mix(corners[2], corners[3], fx),
                    fy,
                );
                let streak = smoothstep(0.66, 0.84, noise);
                if streak == 0.0 {
                    continue;
                }
                if !calm_ready {
                    let py = (row as f32 + 0.5) / self.rows as f32;
                    self.layers.row(py * 2.2, range.clone());
                    calm_ready = true;
                }
                let calm = smoothstep(0.35, 0.65, self.layers.line[col]);
                glyphs[col] = ramp(0.26 * streak * calm) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The original water pass, including its independent ramp-code row.
    impl Ground {
        pub(in super::super) fn draw_reference(
            &mut self,
            row: usize,
            range: std::ops::Range<usize>,
            time: f32,
            glyphs: &mut [u8],
            inks: &mut [f32],
        ) {
            if range.is_empty() {
                return;
            }
            let py = (row as f32 + 0.5) / self.rows as f32;
            let cols = self.xs.len();
            match &self.kind {
                Kind::Water { light, .. } => {
                    let water =
                        WaterRow::new(self.drops.as_ref().map_or(py, |_| beneath(py)), time);
                    let light = &light[row * cols..(row + 1) * cols];
                    let exact = |col: usize| {
                        let wave = self.waves[col];
                        let density = water.density(water.ridge(wave), light[col]);
                        match &self.drops {
                            None => density,
                            Some(drops) => ripples(self.xs[col], py, density, drops),
                        }
                    };
                    self.density.resize(range.len(), 0.0);
                    self.codes.resize(range.len(), 0);
                    let reach = 1.3 * water.t.abs() + 20.0 * (self.aspect + 8.0);
                    if reach < LARGEST_PHASE {
                        let light = &light[range.clone()];
                        let strength = if self.drops.is_some() { 0.55 } else { 1.0 };
                        let density = &mut self.density;
                        let margin = if self.margin <= LARGEST_MARGIN {
                            self.turns
                                .estimate(water, range.clone(), light, strength, density);
                            self.margin
                        } else {
                            water.estimate(&self.waves[range.clone()], light, strength, density);
                            RAMP_MARGIN
                        };
                        for drop in self.drops.iter().flatten() {
                            drop.estimate::<true>(&self.xs, py, range.start, &mut self.density);
                        }
                        for (code, &density) in self.codes.iter_mut().zip(&self.density) {
                            let place = density.min(1.0) * 10.0 + 0.5;
                            let low = (place - margin) as i32;
                            let high = (place + margin) as i32;
                            *code = if low == high { low as u8 } else { UNSURE };
                        }
                    } else {
                        self.codes.fill(UNSURE);
                    }
                    let glyphs = &mut glyphs[range.clone()];
                    for (glyph, &code) in glyphs.iter_mut().zip(&self.codes) {
                        *glyph = if *glyph == 0 { code } else { *glyph };
                    }
                    // Few cells are unsure, so look for them eight at a time.
                    for (at, chunk) in glyphs.chunks_mut(8).enumerate() {
                        if chunk
                            .iter()
                            .fold(false, |any, glyph| any | (*glyph == UNSURE))
                        {
                            for (col, glyph) in chunk.iter_mut().enumerate() {
                                if *glyph == UNSURE {
                                    *glyph = ramp(exact(range.start + at * 8 + col)) as u8;
                                }
                            }
                        }
                    }
                }
                _ => self.draw(row, range, time, glyphs, inks),
            }
        }
    }

    fn noise(x: f32, y: f32) -> f32 {
        let (ix, iy) = (x.floor(), y.floor());
        let smooth = |share: f32| share * share * (3.0 - 2.0 * share);
        let (fx, fy) = (smooth(x - ix), smooth(y - iy));
        let above = mix(hash(ix, iy), hash(ix + 1.0, iy), fx);
        let below = mix(hash(ix, iy + 1.0), hash(ix + 1.0, iy + 1.0), fx);
        mix(above, below, fy)
    }

    fn layered(x: f32, y: f32) -> f32 {
        0.53 * noise(x, y)
            + 0.27 * noise(x * 2.1 + 7.0, y * 2.1 + 7.0)
            + 0.14 * noise(x * 4.3 + 3.0, y * 4.3 + 3.0)
            + 0.06 * noise(x * 8.7, y * 8.7)
    }

    fn water(x: f32, y: f32, aspect: f32, time: f32) -> f32 {
        let column = WaterColumn::new(x, aspect, time);
        let row = WaterRow::new(y, time);
        row.density(row.ridge(column), row.light(column.lx2))
    }

    /// The shader's own formulas, a whole cell at a time: its glyph and ink.
    fn shader(field: Field, p: [f32; 2], cell: [f32; 2], aspect: f32, time: f32) -> (u32, f32) {
        let [x, y] = p;
        let pick = hash(cell[0], cell[1]);
        let density = match field {
            Field::Water => water(x, y, aspect, time),
            Field::Ripples => ripples(
                x,
                y,
                water(x * 0.8 + 3.0, y * 0.8 + 3.0, aspect, time),
                &drops(aspect, time),
            ),
            Field::Stars => {
                let size = hash(cell[0] + 71.0, cell[1] + 71.0);
                let across = y - 0.95 + 0.62 * x / aspect + 0.12 * (x * 3.0).sin();
                let band = (across * 2.3).powi(2);
                let dust =
                    (-band).exp() * smoothstep(0.3, 0.75, layered(x * 3.2 + time * 0.004, y * 3.2));
                if pick > 0.9945 {
                    let twinkle = 0.5 + 0.5 * (time * (0.3 + size) + size * 60.0).sin();
                    mix(0.25, 0.95, size * size) * mix(0.45, 1.0, twinkle)
                } else if pick < 0.2 * dust {
                    0.1 + 0.16 * size * dust
                } else {
                    0.0
                }
            }
            Field::Wind => {
                let row = hash(cell[1], 3.0);
                let along = x * 1.6 - time * (0.02 + 0.03 * row);
                let streak = noise(along * 1.8 + row * 40.0, cell[1] * 0.37);
                let calm = smoothstep(0.35, 0.65, layered(x * 1.3 - time * 0.01, y * 2.2));
                if row > 0.62 {
                    0.26 * smoothstep(0.66, 0.84, streak) * calm
                } else {
                    0.0
                }
            }
            Field::Grass => {
                let growth = smoothstep(0.25, 0.8, layered(x * 3.0 + 20.0, y * 3.0 + 20.0));
                let gust = layered(x * 2.2 - time * 0.11, y * 1.7 + time * 0.02);
                let lean = gust * 2.0 - 1.0 + 0.35 * (hash(cell[0] + 13.0, cell[1] + 13.0) - 0.5);
                return if pick > 0.9975 {
                    (7, 0.8)
                } else if pick < 0.1 + 0.3 * growth {
                    let blade = if lean > 0.09 {
                        RISING
                    } else if lean < -0.16 {
                        FALLING
                    } else {
                        UPRIGHT
                    };
                    (blade, 0.16 + 0.5 * smoothstep(0.42, 0.72, gust))
                } else {
                    (u32::from(pick < 0.5), if pick < 0.5 { 0.3 } else { 1.0 })
                };
            }
        };
        (ramp(density), 1.0)
    }

    #[test]
    fn rows_match_the_shader_in_every_cell() {
        let (cols, rows, cell_aspect) = (150, 48, 7.0 / 15.0);
        let xs: Vec<f32> = (0..cols)
            .map(|col| (col as f32 + 0.5) * cell_aspect / rows as f32)
            .collect();
        let aspect = cols as f32 * cell_aspect / rows as f32;
        for field in [
            Field::Water,
            Field::Ripples,
            Field::Stars,
            Field::Wind,
            Field::Grass,
        ] {
            let mut ground = Ground::new(field, xs.clone(), rows, aspect);
            // At 2288 a wave and at 2689 a ring has a cell whose estimate falls on the wrong side of
            // a ramp step, so these need the margin. The last two are a week and a month of scene
            // time: past the range of the estimates.
            for time in [0.0, 37.3, 2_288.0, 2_689.0, 3_600.7, 604_800.0, 2_600_000.0] {
                ground.begin(time);
                for row in 0..rows {
                    let mut glyphs = vec![0; cols];
                    let mut inks = vec![1.0; cols];
                    // A covered cell stays as it is, and a row may come in pieces.
                    glyphs[70] = 0x80;
                    for range in [0..61, 61..cols] {
                        ground.draw(row, range, time, &mut glyphs, &mut inks);
                    }
                    assert_eq!(glyphs[70], 0x80);
                    for col in (0..cols).filter(|col| *col != 70) {
                        let y = (row as f32 + 0.5) / rows as f32;
                        let cell = [col as f32, row as f32];
                        let (glyph, ink) = shader(field, [xs[col], y], cell, aspect, time);
                        assert_eq!(
                            (glyphs[col] as u32, inks[col].to_bits()),
                            (glyph, ink.to_bits()),
                            "{field:?} at {time}, column {col}, row {row}"
                        );
                    }
                }
            }
        }
    }
}
