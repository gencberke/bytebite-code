//! Port of `apps/desktop/src/components/brand/scene-cast.ts`: where every figure of a scene stands
//! at a given scene time.

use super::definition::{Course, Figure};

/// Floats for each figure, as the WebGL renderer reads them: x, y, heading cosine and sine; length,
/// shape, ink and bend; tail swing, beat phase, wing openness and softness.
pub const FIGURE_FLOATS: usize = 12;

/// How much of the bow a body on a turn would take that the drawing shows.
const BOW: f64 = 0.55;
const RADIANS: f64 = std::f64::consts::PI / 180.0;

/// Writes where every figure is at `time` seconds, for a scene `aspect` times as wide as tall.
/// Nothing is allocated per figure once the buffer is filled.
pub fn place_figures(cast: &[Figure], time: f64, aspect: f32) -> Vec<f32> {
    let aspect = aspect as f64;
    let mut out = vec![0.0f32; cast.len() * FIGURE_FLOATS];
    for (index, figure) in cast.iter().enumerate() {
        let turn = time / figure.period + figure.offset;
        let angle = 2.0 * std::f64::consts::PI * turn;
        let (x, y, heading, bend);
        match &figure.course {
            Course::Pass {
                y: course_y,
                drift,
                direction,
                slope,
                spin,
            } => {
                // It leaves one side by a body length before it enters the other.
                let span = aspect + 2.0 * figure.length;
                let along = (turn - turn.floor()) * span - figure.length;
                let slope = slope * RADIANS;
                let x_pass = if *direction == 1.0 {
                    along
                } else {
                    aspect - along
                };
                x = x_pass;
                y = course_y + drift * (angle * 3.0).sin() + slope.tan() * (along - aspect / 2.0);
                heading = (if *direction == 1.0 {
                    slope
                } else {
                    std::f64::consts::PI - slope
                }) + spin * RADIANS * turn;
                bend = 0.0;
            }
            Course::Hover {
                at,
                drift,
                heading: base,
                sway,
            } => {
                x = at[0] * aspect + drift * angle.cos();
                y = at[1] + 0.6 * drift * (2.0 * angle).sin();
                heading = (base + sway * angle.sin()) * RADIANS;
                bend = 0.0;
            }
            Course::Loop {
                center,
                radius,
                reverse,
            } => {
                let way = if *reverse { -1.0 } else { 1.0 };
                let radius_x = radius[0] * aspect;
                let radius_y = radius[1];
                let sin = (way * angle).sin();
                let cos = angle.cos();
                x = center[0] * aspect + radius_x * cos;
                y = center[1] + radius_y * sin;
                heading = (way * radius_y * cos).atan2(-way * radius_x * sin);
                // The loop's curvature where the figure is; a body of length L on a turn of radius
                // R bows by L / 2R at its ends, in body lengths. Wings do not bow.
                if figure.flap == 0.0 {
                    let curvature = (radius_x * radius_y)
                        / ((radius_x * sin).powi(2) + (radius_y * cos).powi(2)).powf(1.5);
                    bend = way * (BOW * 0.5 * figure.length * curvature).min(0.4);
                } else {
                    bend = 0.0;
                }
            }
        }
        let beat = 2.0 * std::f64::consts::PI * figure.beat * time;
        let at = index * FIGURE_FLOATS;
        out[at] = x as f32;
        out[at + 1] = y as f32;
        out[at + 2] = heading.cos() as f32;
        out[at + 3] = heading.sin() as f32;
        out[at + 4] = figure.length as f32;
        out[at + 5] = figure.shape as f32;
        out[at + 6] = figure.ink as f32;
        out[at + 7] = bend as f32;
        out[at + 8] = figure.wiggle as f32;
        out[at + 9] = beat as f32;
        out[at + 10] = (1.0 - figure.flap * (0.5 + 0.5 * beat.sin())) as f32;
        out[at + 11] = if figure.soft { 1.0 } else { 0.0 };
    }
    out
}
