//! One place a scene is drawn. The [`Scene`] owns what every place shares: the choice, its colors
//! and the clock. A place owns what depends on where it stands: the character grid, the quiet zone,
//! whether it can move there, and the drawn frame. All of that goes away when the place does.
//!
//! A frame is made in two steps. [`Surface::frame`] turns the scene's time into a list of placed
//! glyphs and needs no window, only the grid that the last layout measured. Painting hands that
//! list to GPUI. A redraw for another reason replays the painted view and does neither. A place that
//! only moved, as in a scrolled page, puts the characters it already has at their new position.

use std::{cell::Cell, rc::Rc};

use gpui::{
    App, AppContext, Bounds, Context, Entity, FontId, FontWeight, GlyphId, Hsla, IntoElement,
    ParentElement, Pixels, Point, Render, RenderOnce, Rgba, SharedString, Size, StyleRefinement,
    Styled, Subscription, TextRun, Window, canvas, div, font, point, px,
};

use super::{
    Picture, Scene, Shown,
    frame::{self, CellMetrics, FONT_SIZE, Grid, Mark, QUIET_MARGIN, QuietRect, SceneQuiet},
    shapes, worm_road,
};

/// What stands in front of a scene, and so where it stays quiet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// New session: the greeting and the composer.
    Launch,
    /// A conversation: the text column, centered in the first `room` pixels of the view and taller
    /// than it, so the scene fades toward the sides and never at the top or bottom.
    Conversation { room: f32 },
    /// Nothing at all, as beside the first-run steps.
    Open,
    /// The picture of the app in Appearance: a window drawn at `zoom`, holding still.
    Picture { zoom: f32 },
}

/// The widest a conversation's text column gets.
const TEXT_COLUMN: f32 = 736.0;
/// The same column in the picture of the app.
const PICTURED_COLUMN: f32 = 640.0;

/// Draws `scene` over the whole of its parent, behind what follows it.
#[derive(IntoElement)]
pub struct SceneBackdrop {
    scene: Entity<Scene>,
    place: Place,
    in_use: bool,
}

impl SceneBackdrop {
    pub fn new(scene: &Entity<Scene>, place: Place) -> Self {
        Self {
            scene: scene.clone(),
            place,
            in_use: true,
        }
    }

    /// The scene moves only in the pane in use. Elsewhere it holds its last frame.
    pub fn in_use(mut self, in_use: bool) -> Self {
        self.in_use = in_use;
        self
    }
}

/// Keeps a surface for as long as its place is drawn. It never notifies, so a tick of the surface
/// inside does not also redraw whoever holds it.
struct Mounted(Entity<Surface>);

impl RenderOnce for SceneBackdrop {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            scene,
            place,
            in_use,
        } = self;
        let mounted = window.use_keyed_state(("scene-surface", scene.entity_id()), cx, |_, cx| {
            Mounted(cx.new(|cx| Surface::new(scene, place, in_use, cx)))
        });
        let surface = mounted.read(cx).0.clone();
        let missed = surface.update(cx, |surface, cx| {
            let moved = (surface.place, surface.in_use) != (place, in_use);
            (surface.place, surface.in_use) = (place, in_use);
            moved || (!surface.told && !surface.current(cx))
        });
        let backdrop = div().absolute().inset_0();
        if missed {
            // Something changed during this very draw, where a notification arrives too late to
            // drop the painted view. Draw without it.
            backdrop.child(surface)
        } else {
            backdrop.child(surface.cached(StyleRefinement::default().size_full()))
        }
    }
}

/// One character of a frame, ready to paint: its baseline origin in the window, the face it shows
/// and its color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneGlyph {
    pub origin: Point<Pixels>,
    pub face: u8,
    pub color: Hsla,
}

/// One character of the scene's alphabet in its font.
#[derive(Clone, Copy, Debug)]
pub struct SceneFace {
    pub font_id: FontId,
    pub glyph_id: GlyphId,
    advance: f32,
    baseline: f32,
}

/// A drawn frame: every visible character, row by row.
#[derive(Clone, Debug)]
pub struct SceneFrame {
    pub glyphs: Vec<SceneGlyph>,
    pub faces: Rc<[SceneFace]>,
    pub font_size: Pixels,
}

/// What the grid of one place follows. Where the place stands in the window is not part of it.
#[derive(PartialEq)]
struct Measured {
    size: Size<Pixels>,
    scale: f32,
    place: Place,
    preview: Option<bool>,
    kept: f32,
    family: SharedString,
}

struct Layout {
    measured: Measured,
    origin: Point<Pixels>,
    metrics: CellMetrics,
    quiet: Option<SceneQuiet>,
    faces: Rc<[SceneFace]>,
    font_size: f32,
}

/// The last frame, with the time, the look and the position it was drawn for.
struct Drawn {
    time: f64,
    shown: Shown,
    origin: Point<Pixels>,
    frame: Rc<SceneFrame>,
}

pub struct Surface {
    scene: Entity<Scene>,
    place: Place,
    in_use: bool,
    /// Whether the scene moves here, shared with the scene's clock.
    moving: Rc<Cell<bool>>,
    /// Scene time here while it holds still, and how far this place runs behind the shared time
    /// after having held still.
    held: f64,
    behind: f64,
    visit: u64,
    picture: Option<Picture>,
    layout: Option<Layout>,
    grid: Option<Grid>,
    land: Option<worm_road::Land>,
    marks: Vec<Mark>,
    /// The time `marks` were computed for in this layout.
    computed: Option<f64>,
    drawn: Option<Drawn>,
    /// Whether the window knows that the painted view is out of date.
    told: bool,
    #[cfg(test)]
    computations: usize,
    _scene_changed: Subscription,
}

impl Surface {
    fn new(scene: Entity<Scene>, place: Place, in_use: bool, cx: &mut Context<Self>) -> Self {
        // Every tick of the clock and every change of the look comes through here.
        let changed = cx.observe(&scene, |surface, _, cx| {
            if !surface.current(cx) {
                surface.told = true;
                cx.notify();
            }
        });
        let moving = Rc::new(Cell::new(false));
        let (held, visit) = scene.update(cx, |scene, _| {
            scene.places.push(Rc::downgrade(&moving));
            (scene.time, scene.visit)
        });
        Self {
            scene,
            place,
            in_use,
            moving,
            held,
            behind: 0.0,
            visit,
            picture: None,
            layout: None,
            grid: None,
            land: None,
            marks: Vec::new(),
            computed: None,
            drawn: None,
            told: true,
            #[cfg(test)]
            computations: 0,
            _scene_changed: changed,
        }
    }

    /// Whether the last frame is still what the scene looks like here.
    fn current(&self, cx: &App) -> bool {
        let scene = self.scene.read(cx);
        self.visit == scene.visit
            && match &self.drawn {
                Some(drawn) => drawn.time == self.time(scene.time) && drawn.shown == scene.shown(),
                None => scene.drawable().is_none(),
            }
    }

    /// The scene time to draw here.
    fn time(&self, shared: f64) -> f64 {
        if let (Place::Picture { .. }, Some(picture)) = (self.place, &self.picture) {
            picture.start(Some(0))
        } else if self.moving.get() {
            shared - self.behind
        } else {
            self.held
        }
    }

    fn set_moving(&mut self, moving: bool, cx: &mut Context<Self>) {
        if self.moving.get() == moving {
            return;
        }
        let shared = self.scene.read(cx).time;
        if moving {
            self.behind = shared - self.held;
        } else {
            self.held = self.time(shared);
        }
        self.moving.set(moving);
        self.scene.update(cx, |scene, cx| scene.refresh_motion(cx));
    }

    /// Fits the grid to `bounds` and decides whether the scene can move here. Returns whether there
    /// is anything to draw.
    fn lay_out(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let width = bounds.size.width.as_f32();
        let height = bounds.size.height.as_f32();
        let scene = self.scene.read(cx);
        let thumbnail = scene.folder.is_none();
        let (preview, family) = (scene.preview, scene.mono_family.clone());
        let picture = scene.drawable();
        let same = match (&self.picture, &picture) {
            (Some(before), Some(now)) => before.same(now),
            (None, None) => true,
            _ => false,
        };
        let kept = match self.place {
            Place::Picture { .. } => 0.3,
            _ => scene.kept,
        };
        if self.visit != scene.visit {
            // Another scene or another moment starts afresh everywhere.
            self.visit = scene.visit;
            self.held = scene.time;
            self.behind = 0.0;
        }
        if !same {
            self.grid = None;
            self.land = None;
            self.layout = None;
            self.computed = None;
            self.drawn = None;
            self.picture = picture;
        }
        let zone = if thumbnail {
            None
        } else {
            self.zone(preview, width, height)
        };
        let clipped = bounds.intersect(&window.content_mask().bounds).is_empty()
            || width < 1.0
            || height < 1.0;
        let covered = zone.is_some_and(|zone| frame::crowded(zone, width, height, kept));
        self.set_moving(
            self.in_use
                && !clipped
                && !covered
                && !thumbnail
                && !matches!(self.place, Place::Picture { .. }),
            cx,
        );
        let Some(picture) = self.picture.as_ref().filter(|_| !clipped) else {
            return false;
        };
        let measured = Measured {
            size: bounds.size,
            scale: window.scale_factor(),
            place: self.place,
            preview,
            kept,
            family,
        };
        if let Some(layout) = &mut self.layout
            && layout.measured == measured
        {
            layout.origin = bounds.origin;
            return true;
        }
        self.computed = None;
        self.drawn = None;
        let (alphabet, size) = if matches!(picture, Picture::WormRoad) {
            (worm_road::GLYPHS, 5.0)
        } else {
            (frame::GLYPHS, FONT_SIZE)
        };
        let font_size = if thumbnail {
            size / 4.0
        } else if let Place::Picture { zoom } = self.place {
            (size * zoom).max(1.0)
        } else if preview.is_some() {
            (size * width / 1200.0).max(1.0)
        } else {
            size
        };
        let text_system = window.text_system();
        let mut scene_font = font(measured.family.clone());
        scene_font.weight = FontWeight(500.0);
        let shape = |text: &str| {
            let run = TextRun {
                len: text.len(),
                font: scene_font.clone(),
                color: gpui::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            text_system.layout_line(text, px(font_size), &[run], None)
        };
        // `measureText('M')` in the desktop glyph sheet: the cell width is the rounded advance of M.
        let Some(metrics) = frame::cell_metrics(
            width,
            height,
            if thumbnail { 4.0 } else { measured.scale },
            shape("M").width.as_f32(),
            font_size,
        ) else {
            self.layout = None;
            return false;
        };
        // Resizing keeps the characters, so their shapes only follow the font and the cell.
        let known = self
            .layout
            .take()
            .filter(|layout| {
                layout.font_size == font_size
                    && layout.metrics.cell_h == metrics.cell_h
                    && layout.measured.family == measured.family
            })
            .map(|layout| layout.faces);
        let faces = known.unwrap_or_else(|| {
            alphabet
                .chars()
                .map(|character| {
                    let line = shape(character.encode_utf8(&mut [0; 4]));
                    let run = line.runs.first();
                    let font_id = run.map_or(FontId(0), |run| run.font_id);
                    SceneFace {
                        font_id,
                        glyph_id: run
                            .and_then(|run| run.glyphs.first())
                            .map_or(GlyphId(0), |glyph| glyph.id),
                        advance: line.width.as_f32(),
                        baseline: text_system
                            .baseline_offset(font_id, px(font_size), px(metrics.cell_h))
                            .as_f32(),
                    }
                })
                .collect()
        });
        self.layout = Some(Layout {
            quiet: frame::scene_quiet(zone, width, height, &metrics, kept),
            measured,
            origin: bounds.origin,
            metrics,
            faces,
            font_size,
        });
        true
    }

    /// The frame for the scene's present time in the place it was last laid out, or nothing before
    /// that. Computes the cells at most once for a time and a layout, whatever the colors and the
    /// position.
    pub fn frame(&mut self, cx: &App) -> Option<Rc<SceneFrame>> {
        let scene = self.scene.read(cx);
        let layout = self.layout.as_ref()?;
        let time = self.time(scene.time);
        let shown = scene.shown();
        if let Some(drawn) = &self.drawn
            && drawn.time == time
            && drawn.shown == shown
            && drawn.origin == layout.origin
        {
            return Some(drawn.frame.clone());
        }
        if self.computed != Some(time) {
            let quiet = layout.quiet.as_ref();
            match self.picture.as_ref()? {
                Picture::BuiltIn(id) => frame::render_cells(
                    &mut self.grid,
                    super::definition::scene_definition(*id),
                    shapes::shapes_for(*id),
                    time,
                    &layout.metrics,
                    quiet,
                    &mut self.marks,
                ),
                Picture::Custom(drawing) => frame::render_cells(
                    &mut self.grid,
                    &drawing.definition,
                    drawing.sheet.get()?,
                    time,
                    &layout.metrics,
                    quiet,
                    &mut self.marks,
                ),
                Picture::WormRoad => worm_road::render(
                    &mut self.land,
                    time,
                    &layout.metrics,
                    quiet,
                    &mut self.marks,
                ),
            }
            self.computed = Some(time);
            #[cfg(test)]
            {
                self.computations += 1;
            }
        }
        // Take the last list back unless a frame still being drawn holds it.
        let mut glyphs = self
            .drawn
            .take()
            .and_then(|drawn| Rc::try_unwrap(drawn.frame).ok())
            .map_or_else(Vec::new, |frame| frame.glyphs);
        layout.glyphs(&self.marks, &shown, &mut glyphs);
        let frame = Rc::new(SceneFrame {
            glyphs,
            faces: layout.faces.clone(),
            font_size: px(layout.font_size),
        });
        self.drawn = Some(Drawn {
            time,
            shown,
            origin: layout.origin,
            frame: frame.clone(),
        });
        Some(frame)
    }

    /// Where the scene stays quiet, in pixels from its top left corner.
    fn zone(&self, preview: Option<bool>, width: f32, height: f32) -> Option<QuietRect> {
        match self.place {
            Place::Open => None,
            Place::Conversation { room } => Some(QuietRect {
                center_x: room / 2.0,
                center_y: height / 2.0,
                half_width: room.clamp(0.0, TEXT_COLUMN) / 2.0 + QUIET_MARGIN,
                half_height: 1.5 * height + QUIET_MARGIN,
            }),
            Place::Picture { zoom } => Some(QuietRect {
                center_x: width / 2.0,
                center_y: height / 2.0,
                half_width: (PICTURED_COLUMN / 2.0 + QUIET_MARGIN) * zoom,
                half_height: height / 2.0 + QUIET_MARGIN * zoom,
            }),
            // The chooser previews a 1200 x 500 window scaled to its own bounds.
            Place::Launch => Some(match preview {
                None => frame::default_quiet_rect(width, height),
                Some(session) => {
                    let zoom = width / 1200.0;
                    QuietRect {
                        center_x: width / 2.0,
                        center_y: if session {
                            height / 2.0
                        } else {
                            height - (48.0 + 100.0) * zoom
                        },
                        half_width: ((if session { 368.0 } else { 448.0 }) + QUIET_MARGIN) * zoom,
                        half_height: if session {
                            1.5 * height + QUIET_MARGIN * zoom
                        } else {
                            (100.0 + QUIET_MARGIN) * zoom
                        },
                    }
                }
            }),
        }
    }
}

impl Layout {
    /// Places and colors the visible cells.
    fn glyphs(&self, marks: &[Mark], shown: &Shown, glyphs: &mut Vec<SceneGlyph>) {
        let metrics = &self.metrics;
        let left = self.origin.x.as_f32();
        let top = self.origin.y.as_f32();
        glyphs.clear();
        glyphs.reserve(marks.len());
        // Neighbors nearly always share a tone, and the conversion is the costly part.
        let mut tone = f32::NAN;
        let mut color = Hsla::default();
        for mark in marks {
            let alpha = (mark.ink
                * (shown.field_strength + mark.tone * (shown.ink_strength - shown.field_strength)))
                .clamp(0.0, 1.0);
            if alpha < 0.5 / 255.0 {
                continue;
            }
            if tone != mark.tone {
                tone = mark.tone;
                let [r, g, b]: [f32; 3] = std::array::from_fn(|channel| {
                    shown.field[channel] + tone * (shown.ink[channel] - shown.field[channel])
                });
                color = Rgba { r, g, b, a: 1.0 }.into();
            }
            let face = &self.faces[mark.glyph as usize];
            glyphs.push(SceneGlyph {
                origin: point(
                    px(left
                        + mark.col as f32 * metrics.cell_w
                        + (metrics.cell_w - face.advance) / 2.0),
                    px(top + mark.row as f32 * metrics.cell_h + face.baseline),
                ),
                face: mark.glyph,
                color: Hsla { a: alpha, ..color },
            });
        }
    }
}

impl SceneFrame {
    /// Paints the frame as ordinary glyphs, without any element or layout node for a cell.
    fn paint(&self, window: &mut Window) {
        // Like GPUI text runs, the backdrop's glyphs share a draw order.
        // Insert one layer into the window's bounds tree instead of one entry per cell.
        window.paint_layer(|window| {
            for glyph in &self.glyphs {
                let face = &self.faces[glyph.face as usize];
                let _ = window.paint_glyph(
                    glyph.origin,
                    face.font_id,
                    face.glyph_id,
                    self.font_size,
                    glyph.color,
                );
            }
        });
    }
}

impl Render for Surface {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.told = false;
        self.scene.update(cx, |scene, cx| {
            scene.observe_window(window, cx);
            scene.update_motion(cx);
        });
        let surface = cx.entity();
        #[cfg(feature = "driver")]
        let scene = self.scene.clone();
        canvas(
            move |bounds, window, cx| {
                #[cfg(feature = "driver")]
                let start = std::time::Instant::now();
                let frame = surface.update(cx, |surface, cx| {
                    surface
                        .lay_out(bounds, window, cx)
                        .then(|| surface.frame(cx))
                        .flatten()
                });
                #[cfg(feature = "driver")]
                surface.read(cx).scene.clone().update(cx, |scene, _| {
                    scene.work.layouts_ns += start.elapsed().as_nanos() as u64;
                });
                frame
            },
            move |_, frame, window, _cx| {
                if let Some(frame) = frame {
                    #[cfg(feature = "driver")]
                    let start = std::time::Instant::now();
                    frame.paint(window);
                    #[cfg(feature = "driver")]
                    scene.update(_cx, |scene, _| {
                        scene.work.frames += 1;
                        scene.work.paints_ns += start.elapsed().as_nanos() as u64;
                    });
                }
            },
        )
        .size_full()
    }
}

#[cfg(all(test, feature = "driver"))]
mod tests {
    use super::*;
    use bytebite_code_contracts::SettingsSnapshot;
    use gpui::{InteractiveElement, TestAppContext, VisualTestContext, size};
    use std::time::Duration;

    /// A window with the scene in up to two panes.
    struct Split {
        scene: Entity<Scene>,
        left: Option<Place>,
        right: Option<Place>,
    }

    impl Render for Split {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let pane = |id: &'static str, width, place| {
                div()
                    .id(id)
                    .relative()
                    .w(px(width))
                    .h(px(500.))
                    .child(SceneBackdrop::new(&self.scene, place))
            };
            div()
                .size_full()
                .flex()
                .children(self.left.map(|place| pane("left", 300., place)))
                .children(self.right.map(|place| pane("right", 900., place)))
        }
    }

    fn open(
        left: Option<Place>,
        right: Option<Place>,
        cx: &mut TestAppContext,
    ) -> (Entity<Split>, Entity<Scene>, &mut VisualTestContext) {
        let scene = cx.new(|cx| {
            let mut scene = Scene::new("scenes".into(), cx);
            let settings = SettingsSnapshot {
                sequence: 0,
                settings: Vec::new(),
            };
            scene.configure(&settings, false, true, cx);
            scene
        });
        let shown = scene.clone();
        let (split, cx) = cx.add_window_view(move |window, _| {
            window.activate_window();
            Split {
                scene: shown,
                left,
                right,
            }
        });
        cx.simulate_resize(size(px(1500.), px(900.)));
        cx.run_until_parked();
        (split, scene, cx)
    }

    /// Whether the scene still moves after a few frames.
    fn moves(scene: &Entity<Scene>, cx: &mut VisualTestContext) -> bool {
        let time = |cx: &mut VisualTestContext| scene.read_with(cx, |scene, _| scene.scene_time());
        // The first tick only starts the clock.
        for _ in 0..3 {
            cx.executor().advance_clock(Duration::from_millis(125));
            cx.run_until_parked();
        }
        let before = time(cx);
        for _ in 0..3 {
            cx.executor().advance_clock(Duration::from_millis(125));
            cx.run_until_parked();
        }
        time(cx) != before
    }

    #[gpui::test]
    fn a_pane_without_room_does_not_hold_the_other_still(cx: &mut TestAppContext) {
        // The text column fills a pane this narrow.
        let narrow = Place::Conversation { room: 300. };
        let (split, scene, cx) = open(Some(narrow), Some(Place::Launch), cx);
        assert!(moves(&scene, cx));
        split.update(cx, |split, cx| {
            split.right = None;
            cx.notify();
        });
        assert!(!moves(&scene, cx));
    }

    #[gpui::test]
    fn the_clock_stops_when_nothing_draws_the_scene(cx: &mut TestAppContext) {
        let (split, scene, cx) = open(None, Some(Place::Launch), cx);
        assert!(moves(&scene, cx));
        split.update(cx, |split, cx| {
            split.right = None;
            cx.notify();
        });
        assert!(!moves(&scene, cx));
        assert!(scene.read_with(cx, |scene, _| scene.task.is_none()));
        split.update(cx, |split, cx| {
            split.right = Some(Place::Launch);
            cx.notify();
        });
        assert!(moves(&scene, cx));
    }

    #[gpui::test]
    fn only_a_tick_paints_the_scene_again(cx: &mut TestAppContext) {
        let (split, scene, cx) = open(None, Some(Place::Launch), cx);
        assert!(moves(&scene, cx));
        let frames = |cx: &mut VisualTestContext| scene.read_with(cx, |scene, _| scene.work.frames);
        let before = frames(cx);
        for _ in 0..5 {
            split.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
        }
        assert_eq!(frames(cx), before);
        cx.executor().advance_clock(Duration::from_millis(125));
        cx.run_until_parked();
        assert_eq!(frames(cx), before + 1);
    }

    #[gpui::test]
    fn a_place_that_only_moves_keeps_its_characters(cx: &mut TestAppContext) {
        let (_split, scene, cx) = open(None, None, cx);
        let surface = cx.new(|cx| Surface::new(scene, Place::Launch, true, cx));
        let mut draw = |x: f32, y: f32, width: f32| {
            cx.draw(point(px(x), px(y)), size(px(width), px(700.)), |_, _| {
                surface.clone().into_any_element()
            });
            surface.update(cx, |surface, cx| {
                (surface.computations, surface.frame(cx).unwrap())
            })
        };
        let (first, before) = draw(0., 0., 1300.);
        let (scrolled, after) = draw(24., 40., 1300.);
        assert_eq!(scrolled, first);
        assert!(!before.glyphs.is_empty());
        assert_eq!(before.glyphs.len(), after.glyphs.len());
        for (before, after) in before.glyphs.iter().zip(&after.glyphs) {
            assert_eq!((before.face, before.color), (after.face, after.color));
            let moved = after.origin - before.origin;
            assert!((f32::from(moved.x) - 24.).abs() < 1e-3);
            assert!((f32::from(moved.y) - 40.).abs() < 1e-3);
        }
        // Another size is another grid.
        assert_eq!(draw(24., 40., 1200.).0, first + 1);
    }

    #[gpui::test]
    fn the_picture_of_the_app_holds_still(cx: &mut TestAppContext) {
        let (_split, scene, cx) = open(None, Some(Place::Picture { zoom: 0.5 }), cx);
        assert!(!moves(&scene, cx));
    }

    #[gpui::test]
    fn a_conversation_shows_nothing_behind_its_text(cx: &mut TestAppContext) {
        let (_split, scene, cx) = open(None, None, cx);
        let (room, width) = (1000.0, 1300.0);
        let surface = cx.new(|cx| Surface::new(scene, Place::Conversation { room }, true, cx));
        cx.draw(point(px(0.), px(0.)), size(px(width), px(700.)), |_, _| {
            surface.clone().into_any_element()
        });
        let frame = surface.update(cx, |surface, cx| surface.frame(cx).unwrap());
        assert!(!frame.glyphs.is_empty());
        // The text keeps to the middle of the room beside Session details, at any height.
        let text = (room - TEXT_COLUMN) / 2.0..(room + TEXT_COLUMN) / 2.0;
        assert!(frame.glyphs.iter().all(|glyph| {
            let x = f32::from(glyph.origin.x);
            x > text.end || x + 4.0 < text.start
        }));
        assert!(
            frame
                .glyphs
                .iter()
                .any(|glyph| f32::from(glyph.origin.x) < text.start)
        );
        assert!(
            frame
                .glyphs
                .iter()
                .any(|glyph| f32::from(glyph.origin.x) > text.end)
        );
    }
}
