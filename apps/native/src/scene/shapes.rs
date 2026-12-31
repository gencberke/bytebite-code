//! Port of `apps/desktop/src/components/brand/scene-shapes.ts`.
//!
//! Draws a scene's shapes once into a sheet of small RGBA pictures. Each picture stores, for every
//! point, the signed distance to the outline in red, the outward direction in green (along the
//! body) and blue (across it), and the tone in alpha. The cell renderer samples this sheet exactly
//! as the WebGL renderer's `texture(uShapes, ...)` does.

use super::definition::{Part, PartShape};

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
}

impl ShapeSheet {
    /// Skip blocks whose entire support is outside the outline and its halo.
    /// Bilinear sample with clamp-to-edge, matching `LINEAR` filtering on the WebGL texture.
    /// `u` covers the picture slots `[0, 1)` across the whole sheet; `v` runs top to bottom.
    #[inline]
    pub fn sample_near(&self, u: f32, v: f32, cutoff: u8) -> Option<[f32; 4]> {
        let width = self.width as i32;
        let height = SIZE as i32;
        let x = u * self.width as f32 - 0.5;
        let y = v * SIZE as f32 - 0.5;
        let x0 = x.floor();
        let y0 = y.floor();
        let fx = x - x0;
        let fy = y - y0;
        let max_x = width - 1;
        let max_y = height - 1;
        let ix0 = (x0 as i32).clamp(0, max_x) as usize;
        let ix1 = (x0 as i32 + 1).clamp(0, max_x) as usize;
        let iy0 = (y0 as i32).clamp(0, max_y) as usize;
        let iy1 = (y0 as i32 + 1).clamp(0, max_y) as usize;
        if self.red_ceiling[(iy0 / BLOCK) * (self.width / BLOCK) + ix0 / BLOCK] <= cutoff {
            return None;
        }
        let texel = |ix: usize, iy: usize| -> [f32; 4] {
            let at = (iy * self.width + ix) * 4;
            [
                self.pixels[at] as f32 / 255.0,
                self.pixels[at + 1] as f32 / 255.0,
                self.pixels[at + 2] as f32 / 255.0,
                self.pixels[at + 3] as f32 / 255.0,
            ]
        };
        let c00 = texel(ix0, iy0);
        let c10 = texel(ix1, iy0);
        let c01 = texel(ix0, iy1);
        let c11 = texel(ix1, iy1);
        let mut out = [0.0f32; 4];
        for channel in 0..4 {
            let top = c00[channel] + (c10[channel] - c00[channel]) * fx;
            let bottom = c01[channel] + (c11[channel] - c01[channel]) * fx;
            out[channel] = top + (bottom - top) * fy;
        }
        Some(out)
    }
}

#[inline]
fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

fn inside_polygon(points: &[[f64; 2]], x: f64, y: f64) -> bool {
    let mut hit = false;
    let mut j = points.len().saturating_sub(1);
    for i in 0..points.len() {
        let [xi, yi] = points[i];
        let [xj, yj] = points[j];
        if (yi > y) != (yj > y) && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi {
            hit = !hit;
        }
        j = i;
    }
    hit
}

fn near_line(points: &[[f64; 2]], reach: f64, x: f64, y: f64) -> bool {
    for pair in points.windows(2) {
        let [ax, ay] = pair[0];
        let [bx, by] = pair[1];
        let dx = bx - ax;
        let dy = by - ay;
        let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        let nx = x - ax - t * dx;
        let ny = y - ay - t * dy;
        if nx * nx + ny * ny < reach * reach {
            return true;
        }
    }
    false
}

fn covers(part: &Part, x: f64, y: f64) -> bool {
    match &part.shape {
        PartShape::Polygon(points) => inside_polygon(points, x, y),
        PartShape::Line { points, width } => near_line(points, width / 2.0, x, y),
        PartShape::Ellipse { center, radius } => {
            let dx = (x - center[0]) / radius[0];
            let dy = (y - center[1]) / radius[1];
            dx * dx + dy * dy < 1.0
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
            for x in left..=right {
                if !covers(
                    part,
                    ORIGIN_S + ((x as f64 + 0.5) / SIZE as f64) * EXTENT,
                    n,
                ) {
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
        pixels,
        width,
        deepest,
    }
}

/// Shapes for a scene are drawn once for the app's life.
pub fn shapes_for(id: super::definition::SceneId) -> &'static ShapeSheet {
    use std::sync::OnceLock;
    static OCEAN: OnceLock<ShapeSheet> = OnceLock::new();
    static ORBIT: OnceLock<ShapeSheet> = OnceLock::new();
    static KOI_POND: OnceLock<ShapeSheet> = OnceLock::new();
    static MEADOW: OnceLock<ShapeSheet> = OnceLock::new();
    static MIGRATION: OnceLock<ShapeSheet> = OnceLock::new();
    let build = |id| draw_shapes(&super::definition::scene_definition(id).shapes);
    match id {
        super::definition::SceneId::Ocean => OCEAN.get_or_init(|| build(id)),
        super::definition::SceneId::Orbit => ORBIT.get_or_init(|| build(id)),
        super::definition::SceneId::KoiPond => KOI_POND.get_or_init(|| build(id)),
        super::definition::SceneId::Meadow => MEADOW.get_or_init(|| build(id)),
        super::definition::SceneId::Migration => MIGRATION.get_or_init(|| build(id)),
    }
}
