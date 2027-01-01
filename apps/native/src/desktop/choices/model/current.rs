//! Effort as a current of characters: faint at the first level, dense at the
//! last, and breaking against the chosen one (D-106). It is a layer of glyphs
//! that moves for a second after a change and then rests.
use super::*;
use gpui::{GlyphId, GlyphPainter, LiveLayer};
use std::{cell::RefCell, f32::consts::TAU, rc::Rc};

/// The length of the scale in characters, rounded so that every stop falls on one.
const SPAN: f32 = 36.;
/// Characters before the first stop, so that the first level has a current of its own.
const LEAD: i32 = 4;
const ROW_PITCH: f32 = 6.5;
const SIZE: f32 = 10.;
const RAMP: &[u8] = b".-~=+*#%@";
const DROP: u8 = b'\'';
/// The current answers a change, then rests.
pub(super) const FLOW_FRAMES: usize = 12;
pub(super) const FRAME: Duration = Duration::from_millis(85);
/// Characters from one crest to the next.
const WAVELENGTH: f32 = 10.;
/// How much room the scale leaves on its left for the lead.
pub(super) const LEFT: f32 = 28.;
pub(super) const HEIGHT: f32 = 48.;

/// The approved drawing takes its noise from doubles.
fn grain(x: f64, y: f64) -> f32 {
    let value = (x * 12.9898 + y * 78.233).sin() * 43758.5453;
    (value - value.floor()) as f32
}

/// Smooth along the current, so neighboring characters form streaks instead of noise.
fn streak(u: f32, row: f32) -> f32 {
    let at = f64::from(u) / 3.5 + f64::from(row) * 0.37;
    let cell = at.floor();
    let part = (at - cell) as f32;
    let ease = part * part * (3. - 2. * part);
    let row = f64::from(row);
    grain(cell, row) * (1. - ease) + grain(cell + 1., row) * ease
}

fn swell(x: f32, shift: f32) -> f32 {
    ((x + shift) / WAVELENGTH * TAU).sin()
}

/// `lift` moves a character off its line, in pixels, so that the current rolls.
struct Mark {
    x: i32,
    row: f32,
    byte: u8,
    ink: f32,
    lift: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Scale {
    pub index: usize,
    pub last: usize,
}

impl Scale {
    fn per_stop(self) -> i32 {
        (SPAN / self.last as f32).round() as i32
    }

    fn columns(self) -> i32 {
        self.per_stop() * self.last as i32
    }

    fn wall(self) -> i32 {
        self.per_stop() * self.index as i32
    }

    /// Where a column lies on the scale, and how far some columns beside it.
    pub(super) fn share(self, stop: usize, beside: f32) -> f32 {
        (stop as f32 * self.per_stop() as f32 + beside) / self.columns() as f32
    }

    /// The current up to the wall, and the splash where it hits. Stops are
    /// kept clear on the middle line.
    fn marks(self, phase: f32) -> Vec<Mark> {
        let (columns, per_stop, wall) = (self.columns() as f32, self.per_stop(), self.wall());
        let force = wall as f32 / columns;
        let reach = if force < 0.6 { 2 } else { 3 };
        let byte = |weight: f32| {
            let at = (weight * RAMP.len() as f32).floor() as usize;
            RAMP[at.clamp(1, RAMP.len() - 1)]
        };
        let mut marks = vec![];
        for x in -LEAD..=wall {
            let along = x.max(0) as f32 / columns;
            let back = wall - x;
            // One line up to the first stop, then one more with every quarter
            // of the scale, up to five.
            let lines = 1 + (along * 4.).ceil() as i32;
            let half = (lines - 1) as f32 / 2.;
            // Tallest against the wall, falling away behind it, with a few
            // drops thrown back.
            let pile = if back <= 2 { reach - back } else { -1 };
            for row in -reach..=reach {
                let off = row.abs();
                let mark = if off <= pile {
                    let weight = 0.62 + force * 0.38
                        - off as f32 / (reach + 1) as f32 * 0.3
                        - back as f32 * 0.06;
                    (byte(weight), 1.)
                } else if off as f32 > half + 0.5
                    && off == reach
                    && (back == 1 || back == 2)
                    && grain(f64::from(x as f32 + phase), f64::from(row))
                        < if back == 1 { 0.8 } else { 0.5 }
                {
                    (if row < 0 { DROP } else { RAMP[0] }, 0.9)
                } else {
                    continue;
                };
                marks.push(Mark {
                    x,
                    row: row as f32,
                    byte: mark.0,
                    ink: mark.1,
                    lift: 0.,
                });
            }
            let nearest = (x as f32 / per_stop as f32 + 0.5).floor() as i32 * per_stop;
            let at_stop = x >= -1 && back > 1 && (x - nearest).abs() <= 1;
            for line in 0..lines {
                let row = line as f32 - half;
                let off = row.abs();
                if off < pile as f32 + 0.6 || (at_stop && off < 1.) {
                    continue;
                }
                let u = x as f32 - phase;
                let crest = swell(u, row * 1.5);
                // Still at the source and at the wall, rolling in between,
                // and never into a stop.
                let lift =
                    -swell(u, 0.) * 1.6_f32.min(x.max(0) as f32 * 0.5).min(back as f32 * 0.4);
                marks.push(Mark {
                    x,
                    row,
                    byte: byte(
                        0.28 + along * 0.44 + crest * 0.11 + (streak(u, row) - 0.5) * 0.22
                            - off * 0.04,
                    ),
                    ink: (0.76 + along * 0.18 + crest * 0.12).min(1.),
                    lift: if at_stop && lift * row < 0. { 0. } else { lift },
                });
            }
        }
        marks
    }
}

/// How one character of the ramp is drawn.
#[derive(Clone, Copy)]
struct Shape {
    font: FontId,
    glyph: GlyphId,
    at: Point<Pixels>,
    width: Pixels,
}

struct Painted {
    layer: LiveLayer,
    area: Bounds<Pixels>,
    color: Hsla,
}

pub(super) struct Current {
    pub scale: Scale,
    phase: f32,
    /// The family and the glyph of each byte that the current uses.
    shapes: Option<(SharedString, Vec<(u8, Shape)>)>,
    painted: Option<Painted>,
}

impl Current {
    pub(super) fn new(scale: Scale) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self {
            scale,
            phase: 0.,
            shapes: None,
            painted: None,
        }))
    }

    fn shape(&mut self, family: &SharedString, cx: &App) {
        if self
            .shapes
            .as_ref()
            .is_some_and(|(shown, _)| shown == family)
        {
            return;
        }
        let text = gpui::WindowTextSystem::new(cx.text_system().clone());
        let font = gpui::Font {
            weight: FontWeight::MEDIUM,
            ..gpui::font(family.clone())
        };
        let shapes = RAMP
            .iter()
            .chain([&DROP])
            .filter_map(|&byte| {
                let run = gpui::TextRun {
                    len: 1,
                    font: font.clone(),
                    color: black(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let line =
                    text.shape_line(char::from(byte).to_string().into(), px(SIZE), &[run], None);
                let run = line.runs.first()?;
                let glyph = run.glyphs.first()?;
                let shape = Shape {
                    font: run.font_id,
                    glyph: glyph.id,
                    at: glyph.position,
                    width: line.width,
                };
                Some((byte, shape))
            })
            .collect();
        self.shapes = Some((family.clone(), shapes));
    }

    fn glyphs(&self, area: Bounds<Pixels>, color: Hsla, painter: &mut GlyphPainter) {
        let Some((_, shapes)) = &self.shapes else {
            return;
        };
        let columns = self.scale.columns() as f32;
        for mark in self.scale.marks(self.phase) {
            let Some((_, shape)) = shapes.iter().find(|(byte, _)| *byte == mark.byte) else {
                continue;
            };
            // A period hangs on the baseline. The others sit around the
            // middle of their line.
            let drop = if mark.byte == RAMP[0] { 0.1 } else { 0.34 };
            let origin = point(
                area.left() + area.size.width * (mark.x as f32 / columns) - shape.width / 2.,
                area.center().y + px(mark.row * ROW_PITCH + mark.lift + SIZE * drop),
            );
            let ink = color.opacity(mark.ink);
            let _ = painter.paint_glyph(origin + shape.at, shape.font, shape.glyph, px(SIZE), ink);
        }
    }

    /// Paints the current over the whole scale, from its first stop to its last.
    fn paint(
        &mut self,
        area: Bounds<Pixels>,
        color: Hsla,
        family: &SharedString,
        window: &mut Window,
        cx: &App,
    ) {
        self.shape(family, cx);
        let room = Bounds::from_corners(
            point(area.left() - px(LEFT + 4.), area.top() - px(4.)),
            point(area.right() + px(8.), area.bottom() + px(4.)),
        );
        let layer = window.paint_live_layer(room, |painter| self.glyphs(area, color, painter));
        self.painted = Some(Painted { layer, area, color });
    }

    /// One step on. Returns false when only a drawing can show it.
    pub(super) fn step(&mut self, window: &mut Window, cx: &App) -> bool {
        self.phase += 1.;
        let Some(painted) = &self.painted else {
            return false;
        };
        window.repaint_live_layer(&painted.layer, cx, |painter| {
            self.glyphs(painted.area, painted.color, painter)
        })
    }
}

/// The current over its parent, which spans the scale.
pub(super) fn drawing(current: Rc<RefCell<Current>>, color: Hsla, cx: &App) -> impl IntoElement {
    let family = cx.global::<Appearance>().mono.clone();
    canvas(
        |_, _, _| (),
        move |area, _, window, cx| current.borrow_mut().paint(area, color, &family, window, cx),
    )
    .absolute()
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::Scale;

    /// The drawing of one line at rest, as the approved picture has it.
    fn line(scale: Scale, row: f32) -> String {
        let mut marks: Vec<_> = scale.marks(0.);
        marks.retain(|mark| mark.row == row);
        marks.sort_by_key(|mark| mark.x);
        marks.iter().map(|mark| char::from(mark.byte)).collect()
    }

    #[::core::prelude::v1::test]
    fn the_current_at_rest_is_the_approved_one() {
        // Read from `docs/images/effort-current-dark.png`.
        let seven = |index| Scale { index, last: 6 };
        assert_eq!(line(seven(0), 0.), "--+**");
        assert_eq!(line(seven(0), -2.), "=");
        assert_eq!(line(seven(0), 2.), "..=");
        assert_eq!(line(seven(1), 0.), "---**#");
        assert_eq!(line(seven(1), -0.5), "=+");
        assert_eq!(line(seven(6), 3.), "..#");
    }
}
