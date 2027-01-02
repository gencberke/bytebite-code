//! Port of `apps/desktop/src/components/brand/scene-shapes.ts`.
//!
//! Draws a scene's shapes once into a sheet of small RGBA pictures. Each picture stores, for every
//! point, the signed distance to the outline in red, the outward direction in green (along the
//! body) and blue (across it), and the tone in alpha. The cell renderer samples this sheet exactly
//! as the WebGL renderer's `texture(uShapes, ...)` does.

use std::sync::OnceLock;

use super::definition::{Part, PartShape, SceneId, scene_definition};

/// A picture covers the body from `ORIGIN_S` along it and `ORIGIN_N` across it, over `EXTENT`, in
/// `SIZE` pixels on each side.
pub const SIZE: usize = 128;
pub const ORIGIN_S: f64 = -0.05;
pub const ORIGIN_N: f64 = -0.55;
pub const EXTENT: f64 = 1.1;
/// How far, in body lengths, the stored distance reaches either side of the outline.
pub const REACH: f64 = 0.25;
/// The alpha of a tone of 1, the body's own shading.
pub const PLAIN_TONE: f64 = 127.0;

#[derive(Clone, Debug)]
pub struct ShapeSheet {
    /// Four bytes a pixel, the pictures side by side in the scene's order.
    pub pixels: Vec<u8>,
    /// `SIZE * shapes.len()`, in pixels.
    pub width: usize,
    /// Each picture's largest distance inside, in body lengths.
    pub deepest: Vec<f64>,
    red_ceiling: Vec<u8>,
    /// Per picture, the largest red byte along each row, including the
    /// neighboring pixels a sample can reach at the left and right edges.
    pub(super) row_peak: Vec<[u8; SIZE]>,
}

impl ShapeSheet {
    /// The four pixels around a point, with clamp-to-edge, matching `LINEAR` filtering on the WebGL
    /// texture, and the largest red byte near them: `x` and `y` are the pixel at or before it. A
    /// pixel's lowest byte is its red.
    #[inline]
    pub fn corners(&self, x: i32, y: i32) -> ([u32; 4], u8) {
        let max_x = self.width as i32 - 1;
        let max_y = SIZE as i32 - 1;
        let ix0 = x.clamp(0, max_x) as usize;
        let iy0 = y.clamp(0, max_y) as usize;
        let ix1 = (x + 1).clamp(0, max_x) as usize;
        let iy1 = (y + 1).clamp(0, max_y) as usize;
        let pixels = self.pixels.as_chunks::<4>().0;
        let (above, below) = (iy0 * self.width, iy1 * self.width);
        let near = [
            pixels[above + ix0],
            pixels[above + ix1],
            pixels[below + ix0],
            pixels[below + ix1],
        ];
        let ceiling = self.red_ceiling[(iy0 / BLOCK) * (self.width / BLOCK) + ix0 / BLOCK];
        (near.map(u32::from_le_bytes), ceiling)
    }

    /// The pixels of one picture, as left, top, right and bottom, whose blocks reach above
    /// `cutoff`. `None` when none does.
    pub(super) fn drawn(&self, picture: usize, cutoff: u8) -> Option<[usize; 4]> {
        const SIDE: usize = SIZE / BLOCK;
        let across = self.width / BLOCK;
        let mut found: Option<[usize; 4]> = None;
        // Half a pixel along the left edge filters into the picture before this one.
        for from in (picture * SIDE).saturating_sub(1)..(picture + 1) * SIDE {
            for y in 0..SIDE {
                if self.red_ceiling[y * across + from] > cutoff {
                    let x = from.saturating_sub(picture * SIDE);
                    let [left, top, right, bottom] = found.unwrap_or([x, y, x, y]);
                    found = Some([left.min(x), top.min(y), right.max(x), bottom.max(y)]);
                }
            }
        }
        found.map(|[left, top, right, bottom]| {
            [left, top, right + 1, bottom + 1].map(|block| block * BLOCK)
        })
    }
}

#[inline]
fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// One part of a shape along one row of pixels, so a pixel only meets the edges near its row.
enum Row<'a> {
    /// Where the outline crosses the row. A point is inside with an odd number of these after it.
    Polygon(Vec<f64>),
    Line {
        segments: Vec<[[f64; 2]; 2]>,
        reach: f64,
    },
    Ellipse(&'a [f64; 2], &'a [f64; 2]),
}

impl<'a> Row<'a> {
    fn new(shape: &'a PartShape, y: f64) -> Self {
        match shape {
            PartShape::Polygon(points) => {
                let mut crossings = Vec::new();
                let mut before = points.last();
                for point in points {
                    let ([xi, yi], [xj, yj]) = (*point, *before.unwrap_or(point));
                    if (yi > y) != (yj > y) {
                        crossings.push(((xj - xi) * (y - yi)) / (yj - yi) + xi);
                    }
                    before = Some(point);
                }
                Self::Polygon(crossings)
            }
            PartShape::Line { points, width } => {
                let reach = width / 2.0;
                let near = reach + 1e-9;
                let segments = points
                    .windows(2)
                    .map(|pair| [pair[0], pair[1]])
                    .filter(|[a, b]| y >= a[1].min(b[1]) - near && y <= a[1].max(b[1]) + near)
                    .collect();
                Self::Line { segments, reach }
            }
            PartShape::Ellipse { center, radius } => Self::Ellipse(center, radius),
        }
    }

    fn covers(&self, x: f64, y: f64) -> bool {
        match self {
            Self::Polygon(crossings) => {
                crossings.iter().filter(|crossing| x < **crossing).count() % 2 == 1
            }
            Self::Line { segments, reach } => segments.iter().any(|[[ax, ay], [bx, by]]| {
                let dx = bx - ax;
                let dy = by - ay;
                let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                let nx = x - ax - t * dx;
                let ny = y - ay - t * dy;
                nx * nx + ny * ny < reach * reach
            }),
            Self::Ellipse(center, radius) => {
                let dx = (x - center[0]) / radius[0];
                let dy = (y - center[1]) / radius[1];
                dx * dx + dy * dy < 1.0
            }
        }
    }
}

/// The first and last pixel a part can cover along one axis.
fn span(part: &Part, axis: usize) -> (usize, usize) {
    let origin = if axis == 1 { ORIGIN_N } else { ORIGIN_S };
    let (least, most) = match &part.shape {
        PartShape::Ellipse { center, radius } => {
            (center[axis] - radius[axis], center[axis] + radius[axis])
        }
        PartShape::Line { points, width } => {
            let around = width / 2.0;
            let mut least = f64::INFINITY;
            let mut most = f64::NEG_INFINITY;
            for point in points {
                least = least.min(point[axis]);
                most = most.max(point[axis]);
            }
            (least - around, most + around)
        }
        PartShape::Polygon(points) => {
            let mut least = f64::INFINITY;
            let mut most = f64::NEG_INFINITY;
            for point in points {
                least = least.min(point[axis]);
                most = most.max(point[axis]);
            }
            (least, most)
        }
    };
    let pixel = |place: f64| -> usize {
        (((place - origin) / EXTENT * SIZE as f64).floor() as i64).clamp(0, SIZE as i64 - 1)
            as usize
    };
    (pixel(least), pixel(most))
}

/// Which pixels the shape fills and each one's tone, painting its parts in order.
fn paint(parts: &[Part]) -> (Vec<u8>, Vec<u8>) {
    let mut covered = vec![0u8; SIZE * SIZE];
    let mut tones = vec![PLAIN_TONE as u8; SIZE * SIZE];
    for part in parts {
        let (left, right) = span(part, 0);
        let (top, bottom) = span(part, 1);
        for y in top..=bottom {
            let n = ORIGIN_N + ((y as f64 + 0.5) / SIZE as f64) * EXTENT;
            let row = Row::new(&part.shape, n);
            for x in left..=right {
                if !row.covers(ORIGIN_S + ((x as f64 + 0.5) / SIZE as f64) * EXTENT, n) {
                    continue;
                }
                let to = y * SIZE + x;
                match part.tone {
                    None => {
                        covered[to] = if part.cut { 0 } else { 1 };
                        tones[to] = PLAIN_TONE as u8;
                    }
                    Some(tone) => {
                        if covered[to] != 0 {
                            tones[to] = js_round(tone * PLAIN_TONE).clamp(0.0, 255.0) as u8;
                        }
                    }
                }
            }
        }
    }
    (covered, tones)
}

const FAR: f64 = 1e20;

/// Squared distance along one line to the nearest zero of `f` (Felzenszwalb, Huttenlocher).
fn transform_line(f: &[f64], out: &mut [f64]) {
    let mut v = [0i32; SIZE];
    let mut z = [0.0f64; SIZE + 1];
    let crossing = |q: usize, p: usize| -> f64 {
        (f[q] + (q * q) as f64 - (f[p] + (p * p) as f64)) / (2.0 * q as f64 - 2.0 * p as f64)
    };
    let mut k: isize = 0;
    v[0] = 0;
    z[0] = -FAR;
    z[1] = FAR;
    for q in 1..SIZE {
        let mut s = crossing(q, v[k as usize] as usize);
        while s <= z[k as usize] {
            k -= 1;
            s = crossing(q, v[k as usize] as usize);
        }
        k += 1;
        v[k as usize] = q as i32;
        z[k as usize] = s;
        z[k as usize + 1] = FAR;
    }
    k = 0;
    for (q, out) in out.iter_mut().enumerate() {
        while z[k as usize + 1] < q as f64 {
            k += 1;
        }
        let nearest = v[k as usize] as usize;
        let distance = q as f64 - nearest as f64;
        *out = distance * distance + f[nearest];
    }
}

/// Exact distance, in pixels, from every pixel to the nearest pixel where `mask` equals `target`.
fn distance_to(mask: &[u8], target: u8) -> Vec<f64> {
    let mut grid: Vec<f64> = mask
        .iter()
        .map(|value| if *value == target { 0.0 } else { FAR })
        .collect();
    let mut line = [0.0f64; SIZE];
    let mut out = [0.0f64; SIZE];
    for x in 0..SIZE {
        for y in 0..SIZE {
            line[y] = grid[y * SIZE + x];
        }
        transform_line(&line, &mut out);
        for y in 0..SIZE {
            grid[y * SIZE + x] = out[y];
        }
    }
    for y in 0..SIZE {
        let row = y * SIZE;
        line.copy_from_slice(&grid[row..row + SIZE]);
        transform_line(&line, &mut out);
        grid[row..row + SIZE].copy_from_slice(&out);
    }
    grid.into_iter().map(f64::sqrt).collect()
}

fn byte(unit: f64) -> u8 {
    js_round(127.5 + 127.5 * unit.clamp(-1.0, 1.0)).clamp(0.0, 255.0) as u8
}

const BLOCK: usize = 8;

// Include the row and column reached by bilinear filtering across a block boundary.
fn red_ceiling(pixels: &[u8], width: usize) -> Vec<u8> {
    let mut bounds = Vec::with_capacity(width * SIZE / (BLOCK * BLOCK));
    for top in (0..SIZE).step_by(BLOCK) {
        for left in (0..width).step_by(BLOCK) {
            let mut red = 0;
            let mut lo = [u8::MAX; 2];
            let mut hi = [0; 2];
            for y in top..=(top + BLOCK).min(SIZE - 1) {
                for x in left..=(left + BLOCK).min(width - 1) {
                    let i = 4 * (y * width + x);
                    red = red.max(pixels[i]);
                    for axis in 0..2 {
                        let component = pixels[i + 1 + axis];
                        lo[axis] = lo[axis].min(component);
                        hi[axis] = hi[axis].max(component);
                    }
                }
            }
            // Keep the exact path if both normal components could vanish.
            let nonzero = (0..2).any(|axis| lo[axis] >= 128 || hi[axis] < 128);
            bounds.push(if red <= 2 || nonzero { red } else { u8::MAX });
        }
    }
    bounds
}

fn row_peaks(pixels: &[u8], width: usize) -> Vec<[u8; SIZE]> {
    let rgba = pixels.as_chunks::<4>().0;
    (0..width / SIZE)
        .map(|picture| {
            let left = (picture * SIZE).saturating_sub(1);
            let right = ((picture + 1) * SIZE + 1).min(width);
            std::array::from_fn(|y| {
                let row = y * width;
                rgba[row + left..row + right]
                    .iter()
                    .fold(0, |peak, p| peak.max(p[0]))
            })
        })
        .collect()
}

pub fn draw_shapes(shapes: &[Vec<Part>]) -> ShapeSheet {
    let count = shapes.len();
    let width = SIZE * count;
    let mut pixels = vec![0u8; width * SIZE * 4];
    let unit = EXTENT / SIZE as f64;
    let mut deepest = Vec::with_capacity(count);
    for (index, parts) in shapes.iter().enumerate() {
        let (covered, tones) = paint(parts);
        // The outline runs between pixels, half a pixel from the centers on either side.
        let to_outside = distance_to(&covered, 0);
        let to_inside = distance_to(&covered, 1);
        let mut distance = vec![0.0f64; SIZE * SIZE];
        for i in 0..SIZE * SIZE {
            distance[i] = if covered[i] != 0 {
                (to_outside[i] - 0.5) * unit
            } else {
                -((to_inside[i] - 0.5) * unit).min(REACH)
            };
        }
        let at = |x: i32, y: i32| -> f64 {
            let x = x.clamp(0, SIZE as i32 - 1) as usize;
            let y = y.clamp(0, SIZE as i32 - 1) as usize;
            distance[y * SIZE + x]
        };
        let mut most = 0.0f64;
        for y in 0..SIZE {
            for x in 0..SIZE {
                let here = at(x as i32, y as i32);
                most = most.max(here);
                // Distance grows inward, so outward is against its slope.
                let ds = at(x as i32 - 1, y as i32) - at(x as i32 + 1, y as i32);
                let dn = at(x as i32, y as i32 - 1) - at(x as i32, y as i32 + 1);
                let length = ds.hypot(dn);
                let known = length > 0.0 && here > -REACH;
                let to = (y * width + index * SIZE + x) * 4;
                pixels[to] = byte(here / REACH);
                pixels[to + 1] = byte(if known { ds / length } else { 0.0 });
                pixels[to + 2] = byte(if known { dn / length } else { 0.0 });
                pixels[to + 3] = tones[y * SIZE + x];
            }
        }
        deepest.push(most);
    }
    ShapeSheet {
        red_ceiling: red_ceiling(&pixels, width),
        row_peak: row_peaks(&pixels, width),
        pixels,
        width,
        deepest,
    }
}

/// Shapes for a scene are drawn once for the app's life.
pub fn shapes_for(id: SceneId) -> &'static ShapeSheet {
    sheet(id).get_or_init(|| draw_shapes(&scene_definition(id).shapes))
}

/// Whether `shapes_for` returns at once.
pub fn drawn(id: SceneId) -> bool {
    sheet(id).get().is_some()
}

fn sheet(id: SceneId) -> &'static OnceLock<ShapeSheet> {
    static SHEETS: [OnceLock<ShapeSheet>; 5] = [const { OnceLock::new() }; 5];
    &SHEETS[id as usize]
}
