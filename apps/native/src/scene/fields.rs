//! Port of `apps/desktop/src/components/brand/scene-fields.ts`.
//!
//! Each field fills the background of a scene: at scene point `p` (scene heights, y downward) it
//! gives a density on the ink ramp, or a glyph index in `mark` with `ink` as its strength. `cell`
//! counts character cells from the top left. Arithmetic stays in `f32` to match the WebGL shaders.

use super::definition::Field;

#[derive(Clone, Copy, Debug)]
pub struct FieldSample {
    pub density: f32,
    /// Glyph index in the ramp/stroke sheet, or -1 when the density chooses the glyph.
    pub mark: f32,
    pub ink: f32,
}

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

#[inline]
fn noise(x: f32, y: f32) -> f32 {
    let ix = x.floor();
    let iy = y.floor();
    let mut fx = x - ix;
    let mut fy = y - iy;
    fx = fx * fx * (3.0 - 2.0 * fx);
    fy = fy * fy * (3.0 - 2.0 * fy);
    let a = mix(hash(ix, iy), hash(ix + 1.0, iy), fx);
    let b = mix(hash(ix, iy + 1.0), hash(ix + 1.0, iy + 1.0), fx);
    mix(a, b, fy)
}

#[inline]
fn layered(x: f32, y: f32) -> f32 {
    0.53 * noise(x, y)
        + 0.27 * noise(x * 2.1 + 7.0, y * 2.1 + 7.0)
        + 0.14 * noise(x * 4.3 + 3.0, y * 4.3 + 3.0)
        + 0.06 * noise(x * 8.7, y * 8.7)
}

// Each displacement depends on the *undistorted* coordinate on just one axis.
// Share those terms without regrouping any of the three wave phases in f32.
#[derive(Clone, Copy)]
pub(super) struct WaterColumn {
    qx: f32,
    dy: f32,
    lx2: f32,
}

impl WaterColumn {
    pub(super) fn new(px: f32, aspect: f32, time: f32) -> Self {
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
pub(super) struct WaterRow {
    qy: f32,
    dx: f32,
    ly2: f32,
    t: f32,
}

impl WaterRow {
    pub(super) fn new(py: f32, time: f32) -> Self {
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
    pub(super) fn ridge(self, column: WaterColumn) -> f32 {
        let qx = column.qx + self.dx;
        let qy = self.qy + column.dy;
        let t = self.t;
        let wave =
            (qx * 1.9 + t).sin() + (qy * 2.3 - t * 1.3).sin() + ((qx + qy) * 1.4 + t * 0.7).sin();
        1.0 - wave.abs() / 3.0
    }

    /// Light on water seen from above: a slow net of bright lines with a softer glow beside them.
    #[inline]
    pub(super) fn density(self, column: WaterColumn, ridge: f32) -> f32 {
        let lines = 0.36 * ridge.max(0.0).powf(16.0) + 0.5 * 0.17 * ridge.powi(4);
        let light = 1.0 - smoothstep(0.0, 1.3, (column.lx2 + self.ly2).sqrt());
        lines * (0.25 + 0.75 * light)
    }
}

fn water(px: f32, py: f32, aspect: f32, time: f32) -> f32 {
    let column = WaterColumn::new(px, aspect, time);
    let row = WaterRow::new(py, time);
    row.density(column, row.ridge(column))
}

/// Evaluates a scene's field at one cell.
pub(super) fn field_sample(
    kind: Field,
    p: [f32; 2],
    cell: [f32; 2],
    aspect: f32,
    time: f32,
    drops: &[Drop],
) -> FieldSample {
    match kind {
        Field::Water => FieldSample {
            density: water(p[0], p[1], aspect, time),
            mark: -1.0,
            ink: 1.0,
        },
        Field::Stars => FieldSample {
            density: stars(p[0], p[1], cell, aspect, time),
            mark: -1.0,
            ink: 1.0,
        },
        Field::Ripples => FieldSample {
            density: ripples(p[0], p[1], aspect, time, drops),
            mark: -1.0,
            ink: 1.0,
        },
        Field::Grass => grass(p, cell, time),
        Field::Wind => FieldSample {
            density: wind(p, cell, time),
            mark: -1.0,
            ink: 1.0,
        },
    }
}

/// Stars that twinkle slowly. The Milky Way is only more and fainter stars, never a tint.
fn stars(px: f32, py: f32, cell: [f32; 2], aspect: f32, time: f32) -> f32 {
    let pick = hash(cell[0], cell[1]);
    // Dust is at most one. Most cells can never reach the visibility
    // threshold, regardless of the moving noise field.
    if (0.2..=0.9945).contains(&pick) {
        return 0.0;
    }
    let size = hash(cell[0] + 71.0, cell[1] + 71.0);
    if pick > 0.9945 {
        let twinkle = 0.5 + 0.5 * (time * (0.3 + size) + size * 60.0).sin();
        return mix(0.25, 0.95, size * size) * mix(0.45, 1.0, twinkle);
    }
    let across = py - 0.95 + 0.62 * px / aspect + 0.12 * (px * 3.0).sin();
    let band = (across * 2.3).powi(2);
    let dust = (-band).exp() * smoothstep(0.3, 0.75, layered(px * 3.2 + time * 0.004, py * 3.2));
    if pick < 0.2 * dust {
        return 0.1 + 0.16 * size * dust;
    }
    0.0
}

/// Position, outer radius and fading are shared by the whole frame.
pub(super) struct Drop {
    x: f32,
    y: f32,
    radius: f32,
    fade: f32,
}

pub(super) fn drops(aspect: f32, time: f32) -> [Drop; 7] {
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
fn ripples(px: f32, py: f32, aspect: f32, time: f32, drops: &[Drop]) -> f32 {
    let mut density = 0.55 * water(px * 0.8 + 3.0, py * 0.8 + 3.0, aspect, time);
    for drop in drops {
        let dx = px - drop.x;
        let dy = py - drop.y;
        let away = (dx * dx + dy * dy).sqrt();
        for ring in 0..3 {
            let ring = ring as f32;
            let radius = drop.radius - ring * 0.035;
            if radius <= 0.0 {
                break;
            }
            let edge = (away - radius) / 0.0055;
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

/// Grass leaning with gusts that cross it, and a flower here and there.
fn grass(p: [f32; 2], cell: [f32; 2], time: f32) -> FieldSample {
    const FLOWER: f32 = 7.0;
    const DOT: f32 = 1.0;
    const UPRIGHT: f32 = 12.0;
    const RISING: f32 = 13.0;
    const FALLING: f32 = 14.0;
    let pick = hash(cell[0], cell[1]);
    if pick > 0.9975 {
        return FieldSample {
            density: 0.0,
            mark: FLOWER,
            ink: 0.8,
        };
    }
    // Growth is clamped to [0, 1]. Only the middle band needs the noise field.
    let grows = pick < 0.1
        || (pick < 0.4 && {
            let growth = smoothstep(0.25, 0.8, layered(p[0] * 3.0 + 20.0, p[1] * 3.0 + 20.0));
            pick < 0.1 + 0.3 * growth
        });
    if grows {
        let gust = layered(p[0] * 2.2 - time * 0.11, p[1] * 1.7 + time * 0.02);
        let lean = gust * 2.0 - 1.0 + 0.35 * (hash(cell[0] + 13.0, cell[1] + 13.0) - 0.5);
        let mark = if lean > 0.09 {
            RISING
        } else if lean < -0.16 {
            FALLING
        } else {
            UPRIGHT
        };
        FieldSample {
            density: 0.0,
            mark,
            ink: 0.16 + 0.5 * smoothstep(0.42, 0.72, gust),
        }
    } else if pick < 0.5 {
        FieldSample {
            density: 0.0,
            mark: DOT,
            ink: 0.3,
        }
    } else {
        FieldSample {
            density: 0.0,
            mark: -1.0,
            ink: 1.0,
        }
    }
}

/// Thin streaks of high wind, drifting at different speeds.
fn wind(p: [f32; 2], cell: [f32; 2], time: f32) -> f32 {
    let row = hash(cell[1], 3.0);
    if row <= 0.62 {
        return 0.0;
    }
    let along = p[0] * 1.6 - time * (0.02 + 0.03 * row);
    let streak = smoothstep(0.66, 0.84, noise(along * 1.8 + row * 40.0, cell[1] * 0.37));
    if streak == 0.0 {
        return 0.0;
    }
    let calm = smoothstep(0.35, 0.65, layered(p[0] * 1.3 - time * 0.01, p[1] * 2.2));
    0.26 * streak * calm
}
