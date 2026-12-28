//! Sample each path in quarter-pixel steps, measuring arc length so a rider
//! and all rings of its worm take the same path even through a steep dive.
use super::*;
use land::Lane;
#[derive(Clone, Copy)]
struct Point {
    x: f64,
    ground: f64,
    z: f64,
    at: f64,
}
impl Point {
    fn y(self) -> f64 {
        self.ground - self.z
    }
}
pub(super) struct Ride {
    points: Vec<Point>,
    at: f64,
    dir: f64,
    speed: f64,
    length: f64,
    girth: f64,
    load: Cargo,
}
#[derive(Clone, Copy, PartialEq)]
enum Cargo {
    Garden,
    Goods,
    Lantern,
    Flag,
    Empty,
}
use Cargo::*;
struct Run {
    start: f64,
    dir: f64,
    legs: Vec<(f64, f64)>,
}
impl Run {
    fn crossing(w: f64, dir: f64, leap: f64, high: f64, gap: f64) -> Self {
        let mut legs = vec![(10., 0.)];
        for _ in 0..((w + 30.) / (2. * leap + gap)).ceil() as i32 {
            legs.extend([(leap * 2., high), (gap, 0.)]);
        }
        Self {
            start: if dir > 0. { -14. } else { w + 14. },
            dir,
            legs,
        }
    }
    fn sample(self, l: &Lane, old: bool) -> Vec<Point> {
        let mut from = 0.;
        let mut stretches = Vec::new();
        for (span, h) in self.legs {
            if h != 0. {
                stretches.push((from, from + span, h));
            }
            from += span;
        }
        let deep = if old { -14_f64 } else { -4.5 };
        let mut points: Vec<Point> = Vec::new();
        for i in 0..=(from * 4.) as usize {
            let along = i as f64 / 4.;
            let mut z = deep;
            for &(start, end, h) in &stretches {
                z = z.max(if h > 0. {
                    h * (1. - ((2. * along - start - end) / (end - start)).powi(2))
                } else {
                    mix(
                        deep,
                        0.55 + 0.6 * (along * 0.5).sin(),
                        ease((along - start) / 6.) * ease((end - along) / 6.),
                    )
                });
            }
            let x = self.start + self.dir * along;
            let ground = l.ground(x * 2.) + if old { 1. } else { 0. };
            let at = points
                .last()
                .map_or(0., |p| p.at + (x - p.x).hypot(ground - z - p.y()));
            points.push(Point { x, ground, z, at });
        }
        points
    }
}

pub(super) fn routes(l: &Lane, lane: usize, width: f64) -> Vec<Ride> {
    let w = width / 2.;
    let mut rides = Vec::new();
    let mut push = |at, run: Run, length, girth, speed, load| {
        rides.push(Ride {
            at,
            dir: run.dir,
            points: run.sample(l, load == Garden),
            length,
            girth,
            speed,
            load,
        });
    };
    if lane == 1 {
        for (at, start, dir) in [(2., w * 0.12, 1.), (262., w * 0.86, -1.)] {
            push(
                at,
                Run {
                    start,
                    dir,
                    legs: vec![(16., 0.), (64., 9.), (100., 0.)],
                },
                74.,
                4.6,
                3.2,
                Garden,
            );
        }
    }
    if lane == 2 {
        push(
            146.,
            Run::crossing(w, -1., 10., 8.5, 22.),
            23.,
            1.8,
            6.,
            Empty,
        );
        push(
            296.,
            Run::crossing(w, 1., 9., 7.5, 26.),
            20.,
            1.7,
            6.,
            Lantern,
        );
        push(
            369.,
            Run::crossing(w, -1., 9., 6., 8.),
            15.,
            1.35,
            15.,
            Empty,
        );
    }
    if lane == 3 {
        push(
            46.,
            Run {
                start: 14.,
                dir: 1.,
                legs: vec![(8., 0.), (w * 0.42, -1.), (16., 6.), (30., 0.)],
            },
            20.,
            1.65,
            6.,
            Goods,
        );
        push(
            164.,
            Run {
                start: w - 34.,
                dir: -1.,
                legs: vec![(8., 0.), (w * 0.45, -1.), (30., 0.)],
            },
            20.,
            1.65,
            6.,
            Goods,
        );
    }
    if lane == 7 {
        push(
            24.,
            Run::crossing(w, -1., 10., 8., 20.),
            23.,
            1.8,
            6.,
            Empty,
        );
        push(
            128.,
            Run {
                start: -14.,
                dir: 1.,
                legs: vec![(w + 40., -1.)],
            },
            26.,
            1.75,
            6.,
            Goods,
        );
        push(262., Run::crossing(w, 1., 10., 8., 24.), 23., 1.8, 6., Flag);
    }
    if (1..=3).contains(&lane) {
        let i = lane as f64 - 1.;
        for (at, dir) in [(90., 1.), (95., -1.)] {
            push(
                at + i * 0.7,
                Run::crossing(w, dir, 8., 5.5 + i * 0.7, 17.),
                15. + i * 2.5,
                1.25 + i * 0.2,
                6.,
                if lane == 2 { Flag } else { Empty },
            );
        }
    }
    // Short edge routes stay visible beside a conversation.
    #[derive(Clone, Copy)]
    enum Path {
        Jump,
        Twice,
        Plough,
        Arch,
    }
    use Path::*;
    for (depth, at, left, inward, path, load) in [
        (4, 5., true, true, Jump, Empty),
        (5, 5.9, true, true, Jump, Flag),
        (6, 36., true, false, Plough, Lantern),
        (3, 70., true, false, Twice, Empty),
        (6, 84., true, true, Twice, Flag),
        (5, 118., true, true, Plough, Lantern),
        (4, 180., true, true, Jump, Empty),
        (5, 180.8, true, false, Jump, Empty),
        (6, 181.6, true, true, Jump, Empty),
        (4, 214., true, false, Plough, Flag),
        (6, 238., true, true, Jump, Empty),
        (5, 264., true, false, Twice, Flag),
        (6, 322., true, false, Plough, Lantern),
        (3, 14., false, false, Arch, Empty),
        (4, 56., false, true, Plough, Lantern),
        (6, 78., false, true, Jump, Empty),
        (7, 78.9, false, true, Jump, Empty),
        (6, 112., false, false, Twice, Empty),
        (3, 140., false, false, Arch, Flag),
        (4, 172., false, true, Plough, Lantern),
        (4, 206., false, true, Jump, Empty),
        (5, 206.8, false, false, Jump, Empty),
        (6, 207.6, false, true, Jump, Empty),
        (6, 250., false, false, Plough, Lantern),
        (3, 278., false, false, Arch, Empty),
        (4, 306., false, true, Twice, Empty),
        (6, 336., false, true, Jump, Flag),
        (4, 368.5, false, false, Twice, Empty),
        (5, 371., true, false, Twice, Flag),
        (6, 371.6, true, false, Twice, Empty),
    ] {
        if lane != depth {
            continue;
        }
        let legs = match path {
            Jump => vec![(11., 0.), (14., 6.), (26., 0.)],
            Twice => vec![(9., 0.), (12., 5.), (5., 0.), (12., 5.), (24., 0.)],
            Plough => vec![(6., 0.), (30., -1.), (24., 0.)],
            Arch => vec![(14.5, 0.), (12., 6.4), (26., 0.)],
        };
        let start = if inward { -7. } else { 36. };
        push(
            at,
            Run {
                start: if left { start } else { w - start },
                dir: if left == inward { 1. } else { -1. },
                legs,
            },
            15.,
            1.35,
            if at > 366. { 11. } else { 6. },
            load,
        );
    }
    rides
}

impl Ride {
    fn place(&self, at: f64) -> Option<(Point, f64, f64)> {
        if at < 0. || at > self.points.last()?.at {
            return None;
        }
        let i = self
            .points
            .partition_point(|p| p.at <= at)
            .saturating_sub(1)
            .min(self.points.len() - 2);
        let p = self.points[i];
        let q = self.points[i + 1];
        Some((
            p,
            (q.x - p.x) / (q.at - p.at),
            (q.y() - p.y()) / (q.at - p.at),
        ))
    }

    pub fn draw(&self, c: &mut Canvas, t: f64, ink: f64) {
        let head = (t - self.at).rem_euclid(470.) * self.speed;
        if head > self.points.last().unwrap().at + self.length + 8. {
            return;
        }
        let scale = (self.girth / 1.7).max(1.);
        let old = self.load == Garden;
        let (ink, tone) = if old {
            (0.5, 0.5)
        } else {
            ((ink + 0.12).min(1.), 1.)
        };
        let mut segments = Vec::new();
        let (mut left, mut right, mut top, mut bottom) =
            (c.cols as f64, 0_f64, c.rows as f64, 0_f64);
        for i in 0..=(self.length * 2. / scale) as i32 {
            let k = i as f64 * scale / 2.;
            let Some((p, dx, dy)) = self.place(head - k) else {
                continue;
            };
            if i == 0 && p.z < 0. {
                for j in -8..=6 {
                    let lift = 2.1 * (-((j + 1) as f64).powi(2) / 12.).exp();
                    if lift > 0.25 {
                        c.put(
                            p.x * 2. + j as f64 * self.dir,
                            (p.ground - lift).floor(),
                            b'_',
                            ink,
                            tone,
                        );
                    }
                }
            }
            if p.z < -self.girth.max(2.) {
                continue;
            }
            let a = k / scale;
            let radius = self.girth
                * if a < 1.5 {
                    0.8 + 0.27 * a
                } else if a < 3. {
                    1.2 - 0.13 * (a - 1.5)
                } else {
                    mix(1., 0.3, ((k / self.length - 0.55) / 0.45).max(0.))
                };
            let far = radius + 1.15;
            left = left.min(2. * (p.x - far));
            right = right.max(2. * (p.x + far));
            top = top.min(p.y() - far);
            bottom = bottom.max(p.ground);
            segments.push((p, k, dx, dy, radius));
        }
        let (x0, y0) = (left.floor().max(0.) as i32, top.floor().max(0.) as i32);
        let (x1, y1) = (
            (right.ceil() as i32 + 1).min(c.cols as i32),
            (bottom.ceil() as i32 + 1).min(c.rows as i32),
        );
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let width = (x1 - x0) as usize;
        let mut depths = vec![(-1.15, 0u8); width * (y1 - y0) as usize];
        for (p, k, dx, dy, radius) in segments {
            let far = radius + 1.15;
            let seam = k > 2.9 * scale && (k - 2.9 * scale) % (scale * 2.) < 0.55 * scale;
            for y in y0.max((p.y() - far).floor() as i32)
                ..y1.min((p.ground + 0.5).floor() as i32)
                    .min((p.y() + far).ceil() as i32 + 1)
            {
                for x in x0.max(((p.x - far) * 2.).floor() as i32)
                    ..x1.min(((p.x + far) * 2.).ceil() as i32 + 1)
                {
                    let slot = &mut depths[(y - y0) as usize * width + (x - x0) as usize];
                    let (a, b) = ((x as f64 + 0.5) * 0.5 - p.x, y as f64 + 0.5 - p.y());
                    let depth = radius - (a * a + b * b).sqrt();
                    if depth <= slot.0 {
                        continue;
                    }
                    let under = (b * dx - a * dy) * self.dir / scale;
                    let mark = if depth <= 0. {
                        b'$'
                    } else if old {
                        if seam {
                            b'.'
                        } else {
                            b".:-=+*"[(5. * (0.62 - under * scale / self.girth / 1.7).clamp(0., 1.))
                                .round() as usize]
                        }
                    } else if k < 2.9 * scale {
                        b'@'
                    } else if seam {
                        if under < 0.5 { b':' } else { b'.' }
                    } else if under < 0.35 {
                        b'#'
                    } else {
                        b'='
                    };
                    *slot = (depth, mark);
                }
            }
        }
        for (i, (_, ch)) in depths.into_iter().enumerate() {
            if ch != 0 {
                c.put(
                    x0 as f64 + (i % width) as f64,
                    y0 as f64 + (i / width) as f64,
                    ch,
                    ink,
                    tone,
                );
            }
        }
        if let Some((p, _, _)) = self.place(head)
            && p.z > 0.
        {
            c.put(p.x * 2., p.y() - 1., b'o', ink, tone);
        }
        let mut seat = |share, sprite, rider| {
            if let Some((p, dx, dy)) = self.place(head - self.length * share)
                && p.z >= -self.girth
            {
                let x = (p.x + dy * self.dir * self.girth * 0.8) * 2.;
                let y = p.y() - dx * self.dir * self.girth * 0.8;
                if rider && (self.load == Flag || self.load == Goods && self.at != 164.) {
                    c.stamp_above(
                        &["|>>", "|  ", "|  ", "|  ", "|  "],
                        x + 5. * self.dir,
                        y - 1.,
                        ink,
                        self.dir < 0.,
                        p.ground - 1.,
                    );
                }
                c.stamp_above(sprite, x, y, ink, rider && self.dir < 0., p.ground - 1.);
            }
        };
        match self.load {
            Garden => {
                seat(0.2, SHRUB, false);
                seat(0.31, PALM[0], false);
                seat(0.42, SHRUB, false);
                seat(0.52, PALM[1], false);
            }
            Lantern => seat(0.66, LANTERN, false),
            Goods => {
                seat(0.6, MELONS, false);
                seat(0.78, POT, false);
            }
            _ => {}
        }
        if !old {
            seat(
                if self.length == 15. { 0.4 } else { 0.36 },
                animate(RIDER, t * 3.),
                true,
            );
        }
    }
}
