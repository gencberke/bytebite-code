use super::*;
pub struct Land {
    pub(super) canvas: Canvas,
    pub(super) lanes: Vec<Lane>,
    mask: Option<Mask>,
    /// The grid's shape and the quiet zone `marks` were listed for.
    settled: Option<(f32, Option<SceneQuiet>)>,
    /// The land without its figures as it is drawn, and how many of these marks come before each
    /// 64 cells of the canvas.
    marks: Vec<Mark>,
    before: Vec<u32>,
}

struct Dune {
    x: f64,
    left: f64,
    right: f64,
    height: f64,
}
pub(super) struct Lane {
    line: Vec<f64>,
    dunes: Vec<Dune>,
    pub ink: f64,
    pub rides: Vec<rides::Ride>,
}
impl Lane {
    pub fn ground(&self, x: f64) -> f64 {
        self.line[((x.round() + 120.) as usize).min(self.line.len() - 1)]
    }

    fn new(cols: usize, rows: usize, i: usize) -> Self {
        let w = cols as f64;
        let mut dunes = Vec::new();
        let mut add = |x, left, right, height| {
            dunes.push(Dune {
                x,
                left,
                right,
                height,
            })
        };
        let (from, to, h, seed) = match i {
            0 => (-20., w + 20., 3., 1.),
            1 => {
                add(30., 66., 24., 6.);
                add(w - 18., 60., 24., 6.);
                (70., w - 60., 6., 11.)
            }
            2 => {
                add(w * 0.34, 124., 50., 16.);
                add(24., 60., 24., 4.);
                (w * 0.52, w - 30., 5., 21.)
            }
            3 => {
                add(40., 60., 30., 3.);
                add(w - 24., 90., 40., 2.5);
                (0., 0., 0., 0.)
            }
            4 => {
                add(34., 58., 22., 7.);
                add(w - 14., 58., 24., 6.);
                (90., w - 90., 5., 31.)
            }
            5 => {
                add(10., 50., 28., 6.);
                add(w - 36., 60., 22., 8.);
                (90., w - 90., 5., 41.)
            }
            6 => {
                add(42., 60., 24., 7.);
                add(w - 10., 54., 24., 5.);
                (100., w - 100., 5., 51.)
            }
            _ => {
                add(6., 50., 34., 5.);
                add(w - 30., 74., 28., 8.);
                (60., w - 80., 6., 61.)
            }
        };
        if to > from {
            let count = ((to - from) / 120.).round().max(1.);
            for j in 0..count as usize {
                let j = j as f64;
                add(
                    from + (j + 0.35 + 0.4 * chance(j, seed)) * (to - from) / count,
                    72. + 34. * chance(j, seed + 1.),
                    26. + 14. * chance(j, seed + 2.),
                    h * (0.65 + 0.6 * chance(j, seed + 3.)),
                );
            }
        }
        let base = LANES[i] * rows as f64 + dunes.iter().map(|d| d.height).fold(0., f64::max) * 0.3;
        let seed = i as f64 * 7.;
        let line = (0..cols + 240)
            .map(|c| {
                let x = c as f64 - 120.;
                let mut height = 0_f64;
                for d in &dunes {
                    let up = (x - d.x + d.left) / d.left;
                    let down = (x - d.x) / d.right;
                    let share = if up <= 0. || down >= 1. {
                        0.
                    } else if up < 1. {
                        mix(ease(up), up.powf(1.6), 0.55)
                    } else {
                        (1. - down).powf(1.7)
                    };
                    height = height.max(share * d.height);
                }
                base - height - 1.6 * swell(x / 46., seed) - 0.4 * swell(x / 13., seed + 1.)
            })
            .collect();
        Self {
            line,
            dunes,
            ink: mix(0.42, 1., ease(i as f64 / 3.4)),
            rides: Vec::new(),
        }
    }

    fn sand(&self, c: &mut Canvas) {
        let lane = c.depth as usize;
        let below = ((LANES.get(lane + 1).copied().unwrap_or(1.1) - LANES[lane]) * c.rows as f64
            + 10.)
            .ceil() as i32;
        let seed = lane as f64 * 5. + 1.;
        let ink = self.ink;
        for col in 0..c.cols {
            let x = col as f64;
            let crest = self.ground(x);
            let top = crest.floor();
            let slope = (self.ground(x + 2.) - self.ground(x - 2.)) / 4.;
            for d in 1..=below {
                c.lay(x, top + d as f64, b'$', 1., 1.);
            }
            let over = crest - top;
            c.lay(
                x,
                top,
                if slope < -0.4 {
                    b'/'
                } else if slope > 0.4 {
                    b'\\'
                } else if over < 0.36 {
                    b'"'
                } else if over < 0.7 {
                    b'-'
                } else {
                    b'_'
                },
                ink * 0.92,
                0.75,
            );
            let dist = |d: &Dune| (x - d.x - d.right * 0.3).abs();
            let dune = self
                .dunes
                .iter()
                .min_by(|a, b| dist(a).total_cmp(&dist(b)))
                .unwrap();
            let peak = self.ground(dune.x);
            let depth =
                below.min(((if lane < 2 { 6. } else { 9. }) + dune.height * 0.55).round() as i32);
            for d in 1..=depth {
                let y = top + d as f64;
                let fall = y + 0.5 - peak;
                let ridge = |r: f64| {
                    dune.x
                        + (r / 3.).clamp(0., 1.)
                            * (3. + dune.height * 0.22)
                            * (r * 0.4 + dune.x).sin()
                        + r * 1.15
                };
                let beyond = x - ridge(fall);
                let share = d as f64 / (depth + 1) as f64;
                let grain = chance(x, y * 3. + seed);
                let span = dune.right * (1.05 + fall * 0.03);
                if fall > 0.5 && beyond.abs() < 0.6 {
                    let bend = ridge(fall + 1.) - ridge(fall);
                    c.lay(
                        x,
                        y,
                        if bend > 0.7 {
                            b'\\'
                        } else if bend < -0.7 {
                            b'/'
                        } else {
                            b'|'
                        },
                        ink * (1. - share * 0.8),
                        0.75,
                    );
                } else if beyond > 0. && beyond < span {
                    let shade = (1. - beyond / span).powf(0.75) * (1. - share).powf(0.9)
                        + (grain - 0.5) * 0.12;
                    if shade > 0.1 {
                        c.lay(x, y, dense(shade * 0.92), ink * (0.16 + 0.4 * shade), 0.3);
                    }
                } else {
                    let row = d as f64 + 0.9 * (x / 9. + seed + d as f64).sin();
                    let run = swell(x / 6. + seed * 9., y);
                    if row.floor() as i32 % 2 == 1 && run > 0.34 {
                        c.lay(
                            x,
                            y,
                            if run > 0.72 {
                                b'~'
                            } else if run > 0.5 {
                                b'-'
                            } else {
                                b'.'
                            },
                            ink * 0.42 * (1. - share),
                            0.3,
                        );
                    } else if grain > 0.985 {
                        c.lay(x, y, b'.', ink * 0.45, 0.3);
                    }
                }
            }
        }
    }

    pub fn dust(&self, c: &mut Canvas, t: f64, wind: f64) {
        for dune in self.dunes.iter().filter(|d| d.height > 5.) {
            let x = dune.x;
            for j in 0..(12. + 16. * wind).round() as i32 {
                let i = j as f64;
                let age = (t * (0.24 + 0.14 * wind) + chance(i, x)) % 1.;
                let along = age * (16. + 26. * wind) * (0.7 + 0.5 * chance(i, 4.));
                let lift = along * 0.09 * (chance(i, 5.) - 0.2) + (age * 6. + i).sin() * 0.5;
                c.put(
                    x + along,
                    self.ground(x) - 0.6 - lift,
                    if age < 0.35 {
                        b'~'
                    } else if age < 0.7 {
                        b'-'
                    } else {
                        b'.'
                    },
                    self.ink * 0.8 * (1. - age),
                    0.3,
                );
            }
        }
        if !(1..7).contains(&c.depth) {
            return;
        }
        let seed = c.depth as f64 * 13.;
        let span = c.cols as f64 + 60.;
        for n in 0..c.cols.div_ceil(75) {
            let i = n as f64;
            let length = 10. + 18. * chance(i, seed);
            let start =
                (chance(i, seed + 1.) * span + t * (0.8 + chance(i, seed + 2.))) % span - 30.;
            let high = 1. + (3. + c.depth as f64 * 0.6) * chance(i, seed + 3.);
            for j in 0..length.ceil() as i32 {
                let x = start + j as f64;
                if chance(j as f64 + i * 31., seed) > 0.32 {
                    c.put(
                        x,
                        self.ground(x) - high,
                        if j % 5 == 0 { b'~' } else { b'-' },
                        (0.16 + 0.22 * wind) * (j as f64 / length * TAU / 2.).sin(),
                        0.3,
                    );
                }
            }
        }
    }
}

fn dense(s: f64) -> u8 {
    b".:=+%#"[((s * 6.) as usize).min(5)]
}

impl Canvas {
    fn lay(&mut self, x: f64, y: f64, ch: u8, ink: f64, tone: f64) {
        self.put(x, y, ch, ink, tone);
        let (x, y) = (x.round() as usize, y.round() as i32);
        if x < self.cols && y >= 0 && (y as usize) < self.rows {
            self.near[y as usize * self.cols + x] = self.depth;
        }
    }
    fn moon(&mut self, r: f64) {
        let x = self.cols as f64 * 0.77;
        let y = self.rows as f64 * 0.1;
        let h = r as i32;
        for j in -h..=h {
            for i in -2 * h..=2 * h {
                let (a, b) = (i as f64 / 2. / r, j as f64 / r);
                let off = a.hypot(b);
                if off >= 1. {
                    continue;
                }
                let light = -a * 0.7 - b * 0.35
                    + 0.55 * (1. - off * off).sqrt()
                    + (chance(i as f64, j as f64) - 0.5) * 0.1;
                let crater = swell(i as f64 / 5. + j as f64 * 0.7, 91.) > 0.74 && light > 0.3;
                let ch = if light < 0.12 && off <= 0.94 {
                    b'$'
                } else if light < 0.34 {
                    b'.'
                } else if light < 0.62 || crater {
                    b':'
                } else {
                    b'+'
                };
                self.lay(
                    x + i as f64,
                    y + j as f64,
                    ch,
                    0.34 + 0.34 * light.clamp(0., 1.),
                    0.5,
                );
            }
        }
        for ring in [false, true] {
            for i in 0..480 {
                let theta = i as f64 / 480. * TAU;
                let a = theta.cos() * 1.8;
                let b = theta.sin() * 0.26 - a * 0.2;
                let inside = a.hypot(b) < 1.;
                if inside && theta.sin() < 0. {
                    continue;
                }
                let (x, y) = (x + a * r * 2., y + b * r);
                if ring {
                    self.lay(x, y, b'-', 0.7, 0.75);
                } else if inside {
                    for d in [-1., 1.] {
                        self.lay(x, y + d, b'$', 1., 1.);
                    }
                }
            }
        }
    }
}
impl Land {
    pub(super) fn new(cols: usize, rows: usize) -> Self {
        let mut base = Canvas::new(cols, rows);
        let w = cols as f64;
        let size = |h: f64| (h * (rows as f64 / 107.).clamp(0.75, 1.5)).round();
        base.moon(size(8.));
        let mut lanes = Vec::new();
        for i in 0..8 {
            let mut l = Lane::new(cols, rows, i);
            base.depth = i as u8;
            let mut rock = |x, wide, h, ink, seed| l.rock(&mut base, x, wide, size(h), ink, seed);
            match i {
                0 => {
                    rock(w * 0.42, 40, 9., 0.5, 3.);
                    rock(w * 0.48, 17, 12., 0.5, 5.);
                    rock(w * 0.13, 30, 6., 0.45, 8.);
                    rock(w * 0.95, 36, 8., 0.45, 9.);
                }
                1 => rock(w * 0.61, 24, 11., 0.6, 12.),
                3 => {
                    rock(3., 34, 21., 0.95, 17.);
                    rock(w - 27., 56, 19., 0.95, 23.);
                }
                5 => rock(w - 3., 24, 13., 0.95, 29.),
                7 => rock(w * 0.7, 36, 8., 0.95, 31.),
                _ => {}
            }
            l.sand(&mut base);
            l.rides = rides::routes(&l, i, w);
            lanes.push(l);
        }
        base.keep();
        Self {
            canvas: base,
            lanes,
            mask: None,
            settled: None,
            marks: Vec::new(),
            before: Vec::new(),
        }
    }

    /// Lists the still land when it is new or the quiet zone has moved.
    pub(super) fn settle(&mut self, metrics: &CellMetrics, quiet: Option<&SceneQuiet>) {
        let wanted = Some((metrics.aspect(), quiet.copied()));
        if self.settled == wanted {
            return;
        }
        self.settled = wanted;
        let cols = self.canvas.cols;
        self.mask = quiet.map(|zone| {
            let dx = metrics.aspect() / cols as f32;
            let xs: Vec<_> = (0..cols).map(|col| (col as f32 + 0.5) * dx).collect();
            Mask::new(*zone, &xs, self.canvas.rows)
        });
        let mut marks = Vec::new();
        self.before = (0..self.canvas.written.len())
            .map(|word| {
                let before = marks.len() as u32;
                let end = (word * 64 + 64).min(self.canvas.cells.len());
                marks.extend((word * 64..end).filter_map(|index| self.mark(index)));
                before
            })
            .collect();
        self.before.push(marks.len() as u32);
        self.marks = marks;
    }

    fn mark(&self, index: usize) -> Option<Mark> {
        let Cell {
            glyph,
            mut ink,
            tone,
        } = self.canvas.cells[index];
        if glyph == 0 {
            return None;
        }
        if let Some(mask) = &self.mask {
            ink *= mask.share(index);
        }
        (ink > 0.).then(|| Mark {
            col: (index % self.canvas.cols) as u16,
            row: (index / self.canvas.cols) as u16,
            glyph,
            ink,
            tone,
        })
    }

    /// Lists the canvas: the land's own marks, and anew each cell a figure wrote.
    pub(super) fn list(&self, marks: &mut Vec<Mark>) {
        marks.clear();
        let mut copied = 0;
        for (word, &written) in self.canvas.written.iter().enumerate() {
            if written == 0 {
                continue;
            }
            let own = |word: usize| self.before[word] as usize;
            marks.extend_from_slice(&self.marks[copied..own(word)]);
            copied = own(word + 1);
            let mut still = self.marks[own(word)..copied].iter().peekable();
            let mut written = written;
            while written != 0 {
                let index = word * 64 + written.trailing_zeros() as usize;
                written &= written - 1;
                let at = |mark: &Mark| mark.row as usize * self.canvas.cols + mark.col as usize;
                while let Some(mark) = still.next_if(|mark| at(mark) < index) {
                    marks.push(*mark);
                }
                still.next_if(|mark| at(mark) == index);
                marks.extend(self.mark(index));
            }
            marks.extend(still);
        }
        marks.extend_from_slice(&self.marks[copied..]);
    }
}

impl Lane {
    fn rock(&self, c: &mut Canvas, x: f64, wide: i32, h: f64, ink: f64, seed: f64) {
        let width = wide as f64;
        let left = (x - width / 2.).round();
        let arch = seed == 23.;
        let inside = |col: i32, row: i32| {
            if !(0..wide).contains(&col) || row < 0 {
                return false;
            }
            let (j, r) = (col as f64, row as f64);
            if arch {
                let u = (j + 0.5) / width * 2. - 1.;
                let v = (r + 0.5) / h;
                let rough = (swell(j / 5., seed) - 0.5) * 0.1;
                v <= (1. - u.abs().powf(3.2)) * 0.96 + rough
                    && ((u + 0.06) / 0.62).powi(2) + (v / (0.66 + rough)).powi(2) > 1.
            } else {
                let inner = (j + 1.).min(width - j) + chance((j / 3.).floor(), seed) * 2.;
                let shoulder = if inner < 3. {
                    0.3
                } else if inner < 6. {
                    0.66
                } else {
                    1.
                };
                let steps = (swell(j / 7., seed + 4.) * 3.).floor() / 3.;
                r < (h * shoulder * (0.86 + 0.14 * steps)).round().max(1.)
            }
        };
        let length = h * if arch { 2. } else { 2.4 };
        for k in 0..length.ceil() as i32 {
            let j = k as f64;
            let at = left + width - if arch { 2. } else { 1. } + j;
            for row in 0..=(3.4 * (1. - j / length)) as i32 {
                let r = row as f64;
                let shade = (1. - j / length) * 0.75 - r * 0.08 + (chance(j, r + seed) - 0.5) * 0.2;
                if shade > 0.08 {
                    c.lay(
                        at,
                        self.ground(at) + 2. + r + j * 0.05,
                        dense(shade),
                        ink * (0.3 + 0.3 * shade),
                        0.3,
                    );
                }
            }
        }
        for col in 0..wide {
            let j = col as f64;
            let foot = (self.ground(if arch { x } else { left + j }) + 2.).round();
            for row in 0..h as i32 {
                if !inside(col, row) {
                    continue;
                }
                let r = row as f64;
                let a = !inside(col - 1, row);
                let b = !inside(col + 1, row);
                let (ch, share, tone) = if !inside(col, row + 1) {
                    (if a || b { b'.' } else { b'_' }, 1., 0.75)
                } else if row > 0 && !inside(col, row - 1) {
                    (b'"', 0.9, 0.75)
                } else if a || b {
                    (
                        if row % 3 == 1 {
                            if a { b'(' } else { b')' }
                        } else if arch {
                            b'|'
                        } else if a {
                            b'/'
                        } else {
                            b'\\'
                        },
                        1.,
                        0.75,
                    )
                } else {
                    let bent = j + r * 0.18;
                    let within = (bent / 8. + swell(bent / 11., seed)).fract();
                    let across = j / width;
                    let shade = 0.62 * across + 0.42 * within - 0.2;
                    if within > 0.88 && across > 0.12 {
                        (b'|', 0.45 + 0.3 * across, 0.5)
                    } else if (row + (swell(j / 12., seed + 2.) * 3.) as i32) % 5 == 4 {
                        (
                            if across < 0.45 { b'-' } else { b'=' },
                            0.34 + 0.3 * across,
                            0.5,
                        )
                    } else if shade < 0.1 {
                        (b'$', 0., 0.5)
                    } else {
                        (dense(shade), 0.24 + 0.42 * shade, 0.5)
                    }
                };
                c.lay(left + j, foot - r, ch, ink * share, tone);
            }
        }
    }
}
