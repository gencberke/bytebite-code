//! Worm Road's character canvas. Static sand and routes live for a grid size.
//! Moving figures are stamped over them in depth order. A frame lists the still land as it was
//! listed before, except where a figure stands, then takes the figures off again.
use super::frame::{CellMetrics, Mark, Mask, SceneQuiet};
use figures::*;
use std::f64::consts::TAU;
mod figures;
mod land;
mod rides;
mod visitors;
pub use land::Land;

pub const MOMENTS: [f64; 5] = [18., 106., 156., 226., 366.];
pub const GLYPHS: &str = r##" !"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\]^_`abcdefghijklmnopqrstuvwxyz{|}~"##;
const LANES: [f64; 8] = [0.135, 0.195, 0.27, 0.36, 0.52, 0.665, 0.805, 0.945];
fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
fn ease(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn chance(a: f64, b: f64) -> f64 {
    let v = (a * 127.1 + b * 311.7).sin() * 43758.5453;
    v - v.floor()
}
fn swell(x: f64, seed: f64) -> f64 {
    mix(
        chance(x.floor(), seed),
        chance(x.floor() + 1., seed),
        ease(x - x.floor()),
    )
}
fn during(t: f64, a: f64, b: f64, d: f64) -> f64 {
    ease((t - a) / d) * ease((b - t) / d)
}
fn animate(frames: &[Sprite], at: f64) -> Sprite {
    frames[at.floor().rem_euclid(frames.len() as f64) as usize]
}

#[derive(Clone, Copy, Default)]
struct Cell {
    glyph: u8,
    ink: f32,
    tone: f32,
}

struct Canvas {
    cols: usize,
    rows: usize,
    depth: u8,
    near: Vec<u8>,
    cells: Vec<Cell>,
    /// One bit for each cell a frame has written, and what those cells held before it.
    written: Vec<u64>,
    replaced: Vec<(u32, Cell)>,
}
impl Canvas {
    fn new(cols: usize, rows: usize) -> Self {
        Self {
            cols,
            rows,
            depth: 0,
            near: vec![0; cols * rows],
            cells: vec![Cell::default(); cols * rows],
            written: vec![0; (cols * rows).div_ceil(64)],
            replaced: Vec::new(),
        }
    }
    /// A cell to write, remembered so that `take_off` can undo it.
    fn cell(&mut self, index: usize) -> &mut Cell {
        let bit = 1 << (index % 64);
        if self.written[index / 64] & bit == 0 {
            self.written[index / 64] |= bit;
            self.replaced.push((index as u32, self.cells[index]));
        }
        &mut self.cells[index]
    }
    /// Restores every cell written since `keep` or the last frame.
    fn take_off(&mut self) {
        for (index, cell) in self.replaced.drain(..) {
            self.cells[index as usize] = cell;
            self.written[index as usize / 64] = 0;
        }
    }
    /// Makes what has been written part of the land.
    fn keep(&mut self) {
        self.written.fill(0);
        self.replaced = Vec::new();
    }
    fn put(&mut self, x: f64, y: f64, c: u8, ink: f64, tone: f64) {
        let (x, y) = (x.round() as i32, y.round() as i32);
        if x < 0 || y < 0 || x as usize >= self.cols || y as usize >= self.rows || c == b' ' {
            return;
        }
        let index = y as usize * self.cols + x as usize;
        if self.depth < self.near[index] {
            return;
        }
        *self.cell(index) = Cell {
            glyph: if c == b'$' { 0 } else { c - 32 },
            ink: ink.clamp(0., 1.) as f32,
            tone: tone as f32,
        };
    }
    fn stamp(&mut self, sprite: Sprite, x: f64, y: f64, ink: f64, flip: bool) {
        self.stamp_above(sprite, x, y, ink, flip, f64::INFINITY);
    }
    fn stamp_above(&mut self, sprite: Sprite, x: f64, y: f64, ink: f64, flip: bool, ground: f64) {
        let width = sprite.iter().map(|s| s.len()).max().unwrap_or(0);
        let left = (x - width as f64 / 2.).round();
        if left > self.cols as f64 || left + (width as f64) < 0. {
            return;
        }
        let top = y.round() - sprite.len() as f64 + 1.;
        for (r, line) in sprite.iter().enumerate() {
            let at = top + r as f64;
            if at > ground {
                break;
            }
            let col = |i: usize| left + if flip { width - 1 - i } else { i } as f64;
            if let Some(a) = line.find(|c| c != ' ')
                && let Some(b) = line.rfind(|c| c != ' ')
            {
                for i in (col(a).min(col(b)) as i32 - 1)..=(col(a).max(col(b)) as i32 + 1) {
                    self.put(i as f64, at, b'$', 1., 1.);
                }
            }
            for (i, mut c) in line.bytes().enumerate() {
                if flip && let Some(k) = b"/\\()<>[]{}`'".iter().position(|v| *v == c) {
                    c = b"\\/)(><][}{'`"[k];
                }
                self.put(col(i), at, c, ink, 1.);
            }
        }
    }
}

pub(super) fn render(
    slot: &mut Option<Land>,
    time: f64,
    metrics: &CellMetrics,
    quiet: Option<&SceneQuiet>,
    marks: &mut Vec<Mark>,
) {
    let (cols, rows) = (metrics.cols, metrics.rows);
    if slot
        .as_ref()
        .is_some_and(|land| land.canvas.cols != cols || land.canvas.rows != rows)
    {
        *slot = None;
    }
    let land = slot.get_or_insert_with(|| Land::new(cols, rows));
    land.settle(metrics, quiet);
    let c = &mut land.canvas;
    c.depth = 0;
    let w = cols as f64;
    let t = time.rem_euclid(470.);
    let alarm = (t - 366.).rem_euclid(470.);
    let force = (ease((alarm - 4.) / 12.) * (1. - ease((alarm - 22.) / 4.)))
        .max(ease((alarm - 52.) / 3.) * (1. - ease((alarm - 58.) / 6.)));
    let wind = 0.18
        + 0.82
            * during(t, 66., 88., 6.)
                .max(during(t, 180., 200., 6.))
                .max(0.5 * during(t, 266., 284., 5.))
                .max(force);
    visitors::shadow(c, &land.lanes, alarm);
    for n in 0..cols.div_ceil(5) {
        let i = n as f64;
        c.put(
            chance(i, 1.) * w,
            chance(i, 2.) * rows as f64 * 0.12,
            if chance(i, 3.) > 0.86 { b'+' } else { b'.' },
            0.22 + 0.4 * (time * 0.5 + i).sin().abs(),
            0.6,
        );
    }
    for i in [0., 1., 2., 3., 4.] {
        c.stamp(
            animate(BIRD, time * 3.5 + i),
            (time * 4. + i * 8.) % (w * 2.4) - 10.,
            rows as f64 * 0.05 + 2. * (time * 0.6 + i * 2.).sin() + (i - 2.).abs() * 1.3,
            0.6,
            false,
        );
    }
    for (lane, l) in land.lanes.iter().enumerate() {
        c.depth = lane as u8;
        villagers(c, l, time, alarm, wind);
        visitors::draw(c, l, t, alarm);
        if force > 0. && lane >= 3 {
            for n in 0..cols.div_ceil(7) {
                let i = n as f64;
                let beat = (alarm * 7.).floor();
                let x = chance(i, lane as f64 + beat) * w;
                c.put(
                    x,
                    l.ground(x) - 1. - 2.4 * force * chance(i, beat),
                    if n % 3 == 0 { b':' } else { b'.' },
                    0.75 * force,
                    1.,
                );
            }
        }
        for ride in &l.rides {
            ride.draw(c, t, l.ink);
        }
        l.dust(c, time, wind);
    }
    land.list(marks);
    land.canvas.take_off();
}

fn villagers(c: &mut Canvas, l: &land::Lane, t: f64, alarm: f64, wind: f64) {
    let w = c.cols as f64;
    let ink = (l.ink + 0.12).min(1.);
    let g = |x| l.ground(x);
    let passing = |speed: f64, offset: f64| {
        let x = (t * speed.abs() + offset) % (w + 60.) - 30.;
        if speed > 0. { x } else { w - x }
    };
    let watching = (90.0..124.).contains(&(t % 470.));
    let mut count = c.depth as f64 * 8.;
    let mut folk =
        |c: &mut Canvas, mut x: f64, mut pose: &[Sprite], mut flip: bool, load: Option<Sprite>| {
            count += 1.;
            let start = 2.6 + 3.2 * (1. - x / w).clamp(0., 1.) + 1.6 * chance(count, 41.);
            let back = 61. + 5. * chance(count, 47.);
            if alarm >= start && alarm <= 104. {
                let dir = if chance(count, 43.) > 0.5 { 1. } else { -1. };
                let gap = if dir > 0. { w + 14. - x } else { x + 14. };
                if alarm < back {
                    let run = (alarm - start) * (w / 20.).max(17.);
                    if run >= gap {
                        return;
                    }
                    x += dir * run;
                    pose = FLEE;
                    flip = dir < 0.;
                } else {
                    let remaining = gap - (alarm - back) * (w / 28.).max(9.);
                    if remaining > 0. {
                        x += dir * remaining;
                        pose = WALK;
                        flip = dir > 0.;
                    }
                }
            }
            let rate = if pose == WALK || pose == CARRY {
                5.
            } else if pose == FLEE {
                9.
            } else {
                2.
            };
            let body = animate(pose, (t + x) * rate);
            let y = g(x)
                - if pose == CHEER && (t * 2.5) as usize % 2 == 0 {
                    1.
                } else {
                    0.
                };
            c.stamp(body, x, y, ink, flip);
            if pose != SNEAK && pose != CRAWL {
                let head = y - body.len() as f64;
                c.stamp(&[".-."], x, head, ink, flip);
                if let Some(load) = load
                    && pose != FLEE
                {
                    c.stamp(load, x, head - 1., ink, flip);
                }
            }
        };
    let errand = |a: f64, b: f64, seconds: f64, goods: Sprite| {
        let phase = (t / seconds + a * 0.013) % 2.;
        let back = phase >= 1.;
        let go = (phase.fract() * 1.35).min(1.);
        (
            mix(a, b, if back { 1. - go } else { go }),
            if go >= 1. {
                STAND
            } else if back {
                CARRY
            } else {
                WALK
            },
            back == (b > a),
            (back && go < 1.).then_some(goods),
        )
    };
    match c.depth {
        1 => {
            for i in 0..7 {
                let x = passing(1.5, (i * 5 + 40) as f64);
                c.stamp(
                    if i % 3 == 2 { &[".m,"] } else { &["^", "!"] },
                    x,
                    g(x),
                    0.7,
                    false,
                );
            }
        }
        2 => {
            folk(c, passing(2.6, 62.), WALK, false, None);
            for offset in [48., 37., 26.] {
                let x = passing(2.6, offset);
                c.stamp(animate(GOAT, t * 4. + offset), x, g(x), ink, false);
                c.stamp(POT, x - 1., g(x) - 3., ink, false);
            }
            folk(c, passing(2.6, 13.), CARRY, false, Some(POT));
            folk(c, passing(2.6, 0.), WALK, false, None);
            folk(c, 40., if watching { CHEER } else { WAVE }, false, None);
            let loose = if alarm < 104. {
                (alarm - 5.5).max(0.)
            } else {
                0.
            };
            let x = 53. + (3. + 5. * wind) * (t * 0.8).sin() + loose * 5.;
            let y = g(40.) - 9. + 1.3 * (t * 1.3).sin() - loose * 1.6;
            if loose == 0. {
                for n in 1..9 {
                    let i = n as f64;
                    c.put(
                        mix(43., x, i / 9.),
                        mix(g(40.) - 3., y, i / 9.) + (i * 0.35).sin() * 1.4,
                        b'.',
                        ink * 0.6,
                        1.,
                    );
                }
            }
            c.stamp(KITE, x, y + 1., ink, false);
        }
        3 => {
            c.stamp(WELL, 40., g(40.), ink, false);
            let (x, pose, flip, carry) = errand(46., 68., 9., POT);
            folk(c, x, pose, flip, carry);
            folk(c, w - 58., if watching { CHEER } else { STAND }, true, None);
        }
        4 => {
            c.stamp(animate(PALM, t * 0.9), w - 9., g(w - 9.), ink, false);
            for i in 0..5 {
                let x = w - 24. - i as f64 * 6.;
                c.stamp(
                    if chance(i as f64, 71.) > 0.3 {
                        MELON
                    } else {
                        SPROUT
                    },
                    x,
                    g(x) + (i % 2) as f64,
                    ink,
                    false,
                );
            }
            folk(
                c,
                w - 40. + 3. * (t * 0.1).sin(),
                if watching { WAVE } else { SWEEP },
                false,
                None,
            );
            for x in [40., 46., 52.] {
                c.stamp(if x == 40. { SPROUT } else { MELON }, x, g(x), ink, false);
            }
            folk(c, 57., if watching { CHEER } else { SWEEP }, true, None);
        }
        5 => {
            c.stamp(animate(FIRE, t * 5.), 20., g(20.), ink, false);
            for i in 0..6 {
                let age = (t * 0.8 + i as f64 * 0.9) % 5.4;
                c.put(
                    20. + (age * 1.7 + i as f64).sin() * 1.4 + age * age * 0.7 * wind,
                    g(20.) - 3. - age * 1.8,
                    if age < 1.5 { b'o' } else { b'.' },
                    ink * (0.75 - age * 0.12),
                    1.,
                );
            }
            folk(c, 9., PLAY, false, None);
            folk(c, 31., SIT, true, None);
            c.stamp(SHRUB, w - 42., g(w - 42.) + 0.6, ink, false);
        }
        6 => {
            folk(c, 12., if watching { WAVE } else { STAND }, false, None);
            let (x, pose, flip, carry) = errand(w - 14., w - 40., 10., MELONS);
            folk(c, x, pose, flip, carry);
            c.stamp(TENT, w - 12., g(w - 12.), ink, false);
            let beat = (t + 6.) % 9.;
            let steps = ((t + 6.) / 9.).floor() * 6. + beat.min(6.);
            for i in 0..3 {
                folk(
                    c,
                    (steps * 4. + 42. - i as f64 * 15.) % (w + 70.) - 35.,
                    if beat < 6. { SNEAK } else { CRAWL },
                    false,
                    None,
                );
            }
        }
        7 => {
            c.stamp(TENT, 13., g(13.), ink, false);
            c.stamp(SHRUB, w * 0.3, g(w * 0.3) + 0.6, ink, false);
            c.stamp(animate(PALM, t * 0.9 + 1.), w - 10., g(w - 10.), ink, false);
            let x = passing(4.5, 40.);
            let hop = (t * 5.).sin().abs() * 1.6;
            c.stamp(HOPPER[usize::from(hop > 0.6)], x, g(x) - hop, ink, false);
            folk(c, passing(4.5, 27.), WALK, false, None);
            folk(c, passing(2.6, 150.), CARRY, false, Some(MELONS));
            folk(c, passing(-2.8, 90.), WALK, true, None);
            folk(c, passing(-2.8, 76.), WALK, true, None);
            for (i, at) in [34., 47., w - 32.].into_iter().enumerate() {
                let phase = t * 0.2 + i as f64 * 2.;
                let x = at + 4. * phase.sin();
                c.stamp(
                    animate(GOAT, if phase.cos() > 0.4 { t * 3. } else { 0. }),
                    x,
                    g(x),
                    ink,
                    i == 1,
                );
            }
            c.stamp(animate(SLEEPER, t * 0.7), w - 47., g(w - 47.), ink, false);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every cell a reader can see, by its place on the canvas.
    fn drawn(
        slot: &mut Option<Land>,
        time: f64,
        metrics: &CellMetrics,
        quiet: Option<&SceneQuiet>,
    ) -> std::collections::BTreeMap<(u16, u16), (u8, u32, u32)> {
        let mut marks = Vec::new();
        render(slot, time, metrics, quiet, &mut marks);
        assert!(marks.is_sorted_by_key(|mark| (mark.row, mark.col)));
        assert!(marks.iter().all(|mark| {
            (mark.col as usize) < metrics.cols
                && (mark.row as usize) < metrics.rows
                && (mark.glyph as usize) < GLYPHS.len()
                && mark.ink > 0.
                && mark.ink <= 1.
        }));
        marks
            .into_iter()
            .map(|m| ((m.row, m.col), (m.glyph, m.ink.to_bits(), m.tone.to_bits())))
            .collect()
    }

    #[test]
    fn a_reused_canvas_draws_every_moment_like_a_new_one() {
        let metrics = CellMetrics {
            cols: 220,
            rows: 94,
            cell_w: 3.,
            cell_h: 6.,
        };
        let quiet = SceneQuiet {
            x: metrics.aspect() * 0.5,
            y: 0.5,
            width: 0.22,
            height: 0.5,
            kept: 0.,
        };
        let mut slot = None;
        let first = drawn(&mut slot, MOMENTS[0], &metrics, None);
        assert!(!first.is_empty());
        for time in [106., 156., 226., 310., 366., 397., 439.] {
            for zone in [None, Some(&quiet)] {
                let next = drawn(&mut slot, time, &metrics, zone);
                assert_eq!(next, drawn(&mut None, time, &metrics, zone), "{time}");
                assert_ne!(next, first);
            }
        }
        let same = drawn(&mut slot, MOMENTS[0], &metrics, Some(&quiet));
        assert!(same.iter().all(|(place, mark)| first[place].0 == mark.0));
        let middle = |(row, col): &(u16, u16)| col.abs_diff(110) < 10 && row.abs_diff(47) < 30;
        assert!(first.keys().any(middle));
        assert!(!same.keys().any(middle));
    }

    #[test]
    fn thumbnail_grid_survives_a_resize_without_stale_land() {
        let mut slot = None;
        for (cols, rows) in [(1, 1), (114, 38), (320, 110), (114, 38)] {
            let metrics = CellMetrics {
                cols,
                rows,
                cell_w: 0.75,
                cell_h: 1.5,
            };
            let marks = drawn(&mut slot, 396., &metrics, None);
            assert!(cols == 1 || !marks.is_empty());
        }
    }
}
