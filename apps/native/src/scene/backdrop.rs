//! One place a scene is drawn. The [`Scene`] owns what every place shares: the choice, its colors
//! and the clock. A place owns what depends on where it stands: the character grid, the quiet zone,
//! whether it can move there, and the drawn frame. All of that goes away when the place does.
//!
//! A frame is made in two steps. [`Raster::render`] brings the characters to the scene's time and
//! needs no window, only the grid that the last layout measured. Painting hands them to GPUI as a
//! live layer. A tick of the clock changes only the cells of it that differ, in the window's last
//! frame: no view is drawn for it. A redraw for another reason replays the painted view with its
//! newest glyphs. A place that only moved, as in a scrolled page, puts the characters it already
//! has at their new position.

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyWindowHandle, App, AppContext, Bounds, Context, Entity, FontId, FontWeight, GlyphId,
    GlyphPainter, Hsla, IntoElement, LiveLayer, ParentElement, Pixels, Point, Render, RenderOnce,
    Rgba, SharedString, Size, StyleRefinement, Styled, Subscription, Task, TextRun, Window, canvas,
    div, font, point, px, size,
};

use super::{
    Picture, Scene, Shown, Ticked,
    cells::Cells,
    frame::{self, CellMetrics, FONT_SIZE, Grid, Mark, QUIET_MARGIN, QuietRect, SceneQuiet},
    shapes, worm_road,
};

/// What stands in front of a scene, and so where it stays quiet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// New session: the greeting and the composer.
    Launch,
    /// A conversation: the text column, centered in the first `room` pixels of the view and taller
    /// than it, so the scene fades toward the sides and never at the top or bottom. With Session
    /// details `beside` it, the quiet goes on to the right edge.
    Conversation {
        room: f32,
        beside: bool,
        column: f32,
    },
    /// Nothing at all, as beside the first-run steps.
    Open,
    /// The picture of the app in Appearance: a window drawn at `zoom`, holding still.
    Picture { zoom: f32, column: f32 },
}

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

/// One character, ready to paint: its baseline origin in the window, the face it shows and its
/// color.
#[derive(Clone, Copy, Debug, PartialEq)]
struct SceneGlyph {
    origin: Point<Pixels>,
    face: u8,
    color: Hsla,
}

/// One character of the scene's alphabet in its font.
#[derive(Clone, Copy, Debug)]
struct SceneFace {
    font_id: FontId,
    glyph_id: GlyphId,
    advance: f32,
    baseline: f32,
}

/// What the grid of one place follows. Where the place stands in the window is not part of it.
#[derive(PartialEq)]
struct Measured {
    size: Size<Pixels>,
    scale: f32,
    place: Place,
    preview: Option<(bool, f32)>,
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

/// Where a window shows the characters, and how it does.
struct Painted {
    window: AnyWindowHandle,
    layer: LiveLayer,
    shown: Shown,
    origin: Point<Pixels>,
}

/// Only the numeric work of a frame. It can run without a window or access to the app.
#[derive(Default)]
struct Raster {
    grid: Option<Grid>,
    land: Option<worm_road::Land>,
    /// Worm Road lists its characters first.
    marks: Vec<Mark>,
    cells: Cells,
    #[cfg(feature = "driver")]
    elapsed_ns: u64,
}

impl Raster {
    fn render(
        &mut self,
        picture: &Picture,
        time: f64,
        metrics: CellMetrics,
        quiet: Option<&SceneQuiet>,
    ) -> bool {
        self.cells.resize(metrics.cols, metrics.rows);
        match picture {
            Picture::BuiltIn(id) => frame::render_cells(
                &mut self.grid,
                super::definition::scene_definition(*id),
                shapes::shapes_for(*id),
                time,
                &metrics,
                quiet,
                &mut self.cells,
            ),
            Picture::Custom(drawing) => {
                let Some(sheet) = drawing.sheet.get() else {
                    return false;
                };
                frame::render_cells(
                    &mut self.grid,
                    &drawing.definition,
                    sheet,
                    time,
                    &metrics,
                    quiet,
                    &mut self.cells,
                )
            }
            Picture::WormRoad => {
                worm_road::render(&mut self.land, time, &metrics, quiet, &mut self.marks);
                self.cells.put_all(&self.marks);
            }
        }
        true
    }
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
    /// The last frame stays available for redraws while the next one is being prepared.
    cells: Cells,
    raster: Raster,
    pending: Option<Task<()>>,
    /// The time `cells` were computed for in this layout.
    computed: Option<f64>,
    /// The time and the look of the last frame.
    drawn: Option<(f64, Shown)>,
    painted: Option<Painted>,
    /// Whether the window knows that the painted view is out of date.
    told: bool,
    #[cfg(test)]
    computations: usize,
    /// How often only the cells that changed were painted.
    #[cfg(test)]
    changes: usize,
    _scene_changed: Subscription,
    _ticked: Subscription,
}

impl Surface {
    fn new(scene: Entity<Scene>, place: Place, in_use: bool, cx: &mut Context<Self>) -> Self {
        let changed = cx.observe(&scene, |surface, _, cx| {
            if !surface.current(cx) {
                // A palette change recolors the same cells. Only a new picture
                // or geometry makes the pending computation obsolete.
                let scene = surface.scene.read(cx);
                let look = scene.shown();
                if surface.visit != scene.visit
                    || surface.drawn.as_ref().is_none_or(|(_, old)| {
                        old.drawable != look.drawable
                            || old.kept != look.kept
                            || old.preview != look.preview
                            || old.mono_family != look.mono_family
                    })
                {
                    surface.pending = None;
                }
                surface.draw_again(cx);
            }
        });
        let ticked = cx.subscribe(&scene, |surface, _, _: &Ticked, cx| {
            // The clock can run for another place. A still place has no later frame, and one that
            // is clipped away has none at all.
            if surface.moving.get() && !surface.current(cx) {
                surface.prepare_next(cx);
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
            raster: Raster::default(),
            pending: None,
            cells: Cells::default(),
            computed: None,
            drawn: None,
            painted: None,
            told: true,
            #[cfg(test)]
            computations: 0,
            #[cfg(test)]
            changes: 0,
            _scene_changed: changed,
            _ticked: ticked,
        }
    }

    fn draw_again(&mut self, cx: &mut Context<Self>) {
        self.told = true;
        cx.notify();
    }

    /// A slow frame never queues another one. A change of grid, picture or visit drops the
    /// continuation so its cells can never replace a more recent drawing.
    fn prepare_next(&mut self, cx: &mut Context<Self>) {
        if self.pending.is_some() || self.told {
            return;
        }
        let (Some(layout), Some(picture), Some(_)) = (&self.layout, &self.picture, &self.painted)
        else {
            self.draw_again(cx);
            return;
        };
        let time = self.time(self.scene.read(cx).time);
        let (metrics, quiet, picture) = (layout.metrics, layout.quiet, picture.clone());
        let mut raster = std::mem::take(&mut self.raster);
        raster.cells.resume_from(&self.cells);
        let next = cx.background_executor().spawn(async move {
            #[cfg(feature = "driver")]
            let start = std::time::Instant::now();
            let ready = raster.render(&picture, time, metrics, quiet.as_ref());
            #[cfg(feature = "driver")]
            {
                raster.elapsed_ns = start.elapsed().as_nanos() as u64;
            }
            ready.then_some(raster)
        });
        self.pending = Some(cx.spawn(async move |this, cx| {
            let next = next.await;
            let _ = this.update(cx, |surface, cx| {
                surface.pending = None;
                let Some(raster) = next else {
                    surface.draw_again(cx);
                    return;
                };
                surface.raster = raster;
                let scene = surface.scene.read(cx);
                if cx.reduce_motion()
                    || !surface.moving.get()
                    || surface.visit != scene.visit
                    || !scene.animation_active()
                {
                    return;
                }
                let behind = time != surface.time(scene.time);
                surface.accept(time, scene.shown());
                if !surface.show_next(cx) {
                    surface.draw_again(cx);
                } else if behind {
                    // More than one tick may have elapsed. Catch up directly
                    // to the latest one, without replaying skipped frames.
                    surface.prepare_next(cx);
                }
            });
        }));
    }

    fn accept(&mut self, time: f64, shown: Shown) {
        std::mem::swap(&mut self.cells, &mut self.raster.cells);
        self.computed = Some(time);
        self.drawn = Some((time, shown));
        #[cfg(test)]
        {
            self.computations += 1;
        }
    }

    /// Puts the frame for the scene's present time into the last frame of the window. Returns
    /// whether the window could take it.
    fn show_next(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(mut painted) = self.painted.take() else {
            return false;
        };
        let is_shown = painted
            .window
            .update(cx, |_, window, cx| {
                #[cfg(feature = "driver")]
                let start = std::time::Instant::now();
                let (Some(layout), Some((_, look))) = (&self.layout, &self.drawn) else {
                    return false;
                };
                let (layer, cells) = (&painted.layer, &self.cells);
                let only_cells = painted.shown == *look && painted.origin == layout.origin;
                if only_cells && !cells.has_changes() {
                    return true;
                }
                let changed = only_cells
                    && window.change_live_layer(layer, cx, |painter| {
                        layout.paint(cells, cells.changed(), look, painter)
                    });
                #[cfg(test)]
                {
                    self.changes += usize::from(changed);
                }
                let shown = changed
                    || window.repaint_live_layer(layer, cx, |painter| {
                        layout.paint(cells, cells.drawn(), look, painter)
                    });
                #[cfg(feature = "driver")]
                if shown {
                    self.scene.update(cx, |scene, _| {
                        scene.work.frames += 1;
                        scene.work.live_frames += 1;
                        scene.work.layouts_ns += self.raster.elapsed_ns;
                        scene.work.paints_ns += start.elapsed().as_nanos() as u64;
                    });
                }
                (painted.shown, painted.origin) = (look.clone(), layout.origin);
                shown
            })
            .unwrap_or(false);
        if is_shown {
            self.cells.painted();
            self.painted = Some(painted);
        }
        is_shown
    }

    /// Whether the last frame is still what the scene looks like here.
    fn current(&self, cx: &App) -> bool {
        let scene = self.scene.read(cx);
        self.visit == scene.visit
            && match &self.drawn {
                Some((time, shown)) => {
                    (self.pending.is_some() || *time == self.time(scene.time))
                        && *shown == scene.shown()
                }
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
            self.pending = None;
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
            self.pending = None;
            self.visit = scene.visit;
            self.held = scene.time;
            self.behind = 0.0;
        }
        if !same {
            self.pending = None;
            self.raster = Raster::default();
            self.layout = None;
            self.cells = Cells::default();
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
        self.pending = None;
        self.computed = None;
        self.drawn = None;
        let (alphabet, size) = if matches!(picture, Picture::WormRoad) {
            (worm_road::GLYPHS, 5.0)
        } else {
            (frame::GLYPHS, FONT_SIZE)
        };
        let font_size = if thumbnail {
            size / 4.0
        } else if let Place::Picture { zoom, .. } = self.place {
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

    /// Brings the characters to the scene's present time in the place it was last laid out. Computes
    /// them at most once for a time and a layout, whatever the colors and the position. Returns
    /// whether there are any, as not before the first layout.
    fn compute(&mut self, cx: &App) -> bool {
        let scene = self.scene.read(cx);
        let Some(layout) = &self.layout else {
            return false;
        };
        // A redraw during a tick uses the existing picture, even if the pane moved.
        let time = self
            .computed
            .filter(|_| self.pending.is_some())
            .unwrap_or_else(|| self.time(scene.time));
        if self.computed != Some(time) {
            let Some(picture) = &self.picture else {
                return false;
            };
            if !self
                .raster
                .render(picture, time, layout.metrics, layout.quiet.as_ref())
            {
                return false;
            }
            self.accept(time, scene.shown());
            return true;
        }
        self.drawn = Some((time, scene.shown()));
        true
    }

    /// Everything the characters can cover, in the window. The last column and row may reach past
    /// the place, and a character a little past its cell.
    fn extent(&self) -> Bounds<Pixels> {
        self.layout.as_ref().map_or_else(Bounds::default, |layout| {
            let metrics = &layout.metrics;
            Bounds {
                origin: layout.origin,
                size: size(
                    px(metrics.cols as f32 * metrics.cell_w),
                    px(metrics.rows as f32 * metrics.cell_h),
                ),
            }
            .dilate(px(metrics.cell_h))
        })
    }

    /// Where the scene stays quiet, in pixels from its top left corner.
    fn zone(&self, preview: Option<(bool, f32)>, width: f32, height: f32) -> Option<QuietRect> {
        match self.place {
            Place::Open => None,
            Place::Conversation {
                room,
                beside,
                column,
            } => {
                let half = room.clamp(0.0, column) / 2.0 + QUIET_MARGIN;
                let left = room / 2.0 - half;
                let right = if beside {
                    width + QUIET_MARGIN
                } else {
                    room / 2.0 + half
                };
                Some(QuietRect {
                    center_x: (left + right) / 2.0,
                    center_y: height / 2.0,
                    half_width: (right - left) / 2.0,
                    half_height: 1.5 * height + QUIET_MARGIN,
                })
            }
            Place::Picture { zoom, column } => Some(QuietRect {
                center_x: width / 2.0,
                center_y: height / 2.0,
                half_width: (column / 2.0 + QUIET_MARGIN) * zoom,
                half_height: height / 2.0 + QUIET_MARGIN * zoom,
            }),
            // The chooser previews a 1200 x 500 window scaled to its own bounds.
            Place::Launch => Some(match preview {
                None => frame::default_quiet_rect(width, height),
                Some((session, column)) => {
                    let zoom = width / 1200.0;
                    QuietRect {
                        center_x: width / 2.0,
                        center_y: if session {
                            height / 2.0
                        } else {
                            height - (48.0 + 100.0) * zoom
                        },
                        half_width: ((if session { column / 2. } else { 448.0 }) + QUIET_MARGIN)
                            * zoom,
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
    /// Places and colors characters, or tells which cells stay empty.
    fn glyphs(
        &self,
        marks: impl Iterator<Item = Mark>,
        shown: &Shown,
        mut show: impl FnMut(Mark, Option<SceneGlyph>),
    ) {
        let metrics = &self.metrics;
        let left = self.origin.x.as_f32();
        let top = self.origin.y.as_f32();
        // Neighbors nearly always share a tone, and the conversion is the costly part.
        let mut tone = f32::NAN;
        let mut color = Hsla::default();
        for mark in marks {
            let alpha = (mark.ink
                * (shown.field_strength + mark.tone * (shown.ink_strength - shown.field_strength)))
                .clamp(0.0, 1.0);
            if alpha < 0.5 / 255.0 {
                show(mark, None);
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
            let glyph = SceneGlyph {
                origin: point(
                    px(left
                        + mark.col as f32 * metrics.cell_w
                        + (metrics.cell_w - face.advance) / 2.0),
                    px(top + mark.row as f32 * metrics.cell_h + face.baseline),
                ),
                face: mark.glyph,
                color: Hsla { a: alpha, ..color },
            };
            show(mark, Some(glyph));
        }
    }

    fn paint(
        &self,
        cells: &Cells,
        marks: impl Iterator<Item = Mark>,
        shown: &Shown,
        painter: &mut GlyphPainter,
    ) {
        let font_size = px(self.font_size);
        self.glyphs(marks, shown, |mark, glyph| {
            let cell = cells.number(&mark);
            let Some(SceneGlyph {
                origin,
                face,
                color,
            }) = glyph
            else {
                return painter.clear_cell(cell);
            };
            let face = &self.faces[face as usize];
            let painted =
                painter.paint_cell(cell, origin, face.font_id, face.glyph_id, font_size, color);
            if painted.is_err() {
                painter.clear_cell(cell);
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
        let painted = surface.clone();
        canvas(
            move |bounds, window, cx| {
                #[cfg(feature = "driver")]
                let start = std::time::Instant::now();
                let is_shown = surface.update(cx, |surface, cx| {
                    surface.lay_out(bounds, window, cx) && surface.compute(cx)
                });
                #[cfg(feature = "driver")]
                surface.read(cx).scene.clone().update(cx, |scene, _| {
                    scene.work.layouts_ns += start.elapsed().as_nanos() as u64;
                });
                is_shown
            },
            move |_, is_shown, window, cx| {
                painted.update(cx, |surface, _cx| {
                    #[cfg(feature = "driver")]
                    let start = std::time::Instant::now();
                    let frame = surface.layout.as_ref().zip(surface.drawn.as_ref());
                    let extent = surface.extent();
                    surface.painted = frame.filter(|_| is_shown).map(|(layout, (_, shown))| {
                        let cells = &surface.cells;
                        Painted {
                            window: window.window_handle(),
                            layer: window.paint_live_layer(extent, |painter| {
                                layout.paint(cells, cells.drawn(), shown, painter)
                            }),
                            shown: shown.clone(),
                            origin: layout.origin,
                        }
                    });
                    surface.cells.painted();
                    #[cfg(feature = "driver")]
                    if surface.painted.is_some() {
                        surface.scene.update(_cx, |scene, _| {
                            scene.work.frames += 1;
                            scene.work.paints_ns += start.elapsed().as_nanos() as u64;
                        });
                    }
                });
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
        renders: usize,
    }

    impl Render for Split {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.renders += 1;
            let pane = |id: &'static str, width, place| {
                div()
                    .id(id)
                    .relative()
                    .flex_none()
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
                renders: 0,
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

    /// Every visible character of a place, row by row.
    fn glyphs(surface: &Entity<Surface>, cx: &mut App) -> Vec<SceneGlyph> {
        surface.update(cx, |surface, cx| {
            assert!(surface.compute(cx));
            let mut glyphs = Vec::new();
            let (Some(layout), Some((_, shown))) = (&surface.layout, &surface.drawn) else {
                return glyphs;
            };
            layout.glyphs(surface.cells.drawn(), shown, |_, glyph| {
                glyphs.extend(glyph)
            });
            glyphs
        })
    }

    #[gpui::test]
    fn a_pane_without_room_does_not_hold_the_other_still(cx: &mut TestAppContext) {
        // The text column fills a pane this narrow.
        let narrow = Place::Conversation {
            room: 300.,
            column: 736.,
            beside: false,
        };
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
    fn a_tick_draws_no_view(cx: &mut TestAppContext) {
        let (split, scene, cx) = open(Some(Place::Open), Some(Place::Launch), cx);
        assert!(moves(&scene, cx));
        let count = |cx: &mut VisualTestContext| {
            let work = scene.read_with(cx, |scene, _| (scene.work.frames, scene.work.live_frames));
            (split.read_with(cx, |split, _| split.renders), work)
        };
        let (renders, (frames, live)) = count(cx);
        for _ in 0..8 {
            cx.executor().advance_clock(Duration::from_millis(125));
            cx.run_until_parked();
        }
        // Both panes follow the one clock.
        assert_eq!(count(cx), (renders, (frames + 16, live + 16)));
    }

    #[gpui::test]
    fn changing_the_scene_before_paint_discards_the_old_tick(cx: &mut TestAppContext) {
        let (_, scene, cx) = open(None, Some(Place::Launch), cx);
        assert!(moves(&scene, cx));
        let frames =
            |cx: &mut VisualTestContext| scene.read_with(cx, |scene, _| scene.work.live_frames);
        let before = frames(cx);
        // The user chooses another moment before the window gets its next frame.
        scene.update(cx, |scene, cx| {
            scene.time += 0.125;
            cx.emit(Ticked);
        });
        scene.update(cx, |scene, cx| scene.set_moment(Some(1), cx));
        cx.run_until_parked();
        assert_eq!(frames(cx), before, "a superseded frame was presented");
        for _ in 0..2 {
            cx.executor().advance_clock(Duration::from_millis(125));
            cx.run_until_parked();
        }
        assert!(frames(cx) > before, "the new scene must keep moving");
    }

    #[gpui::test]
    fn several_ticks_before_the_next_frame_do_not_queue_a_replay(cx: &mut TestAppContext) {
        let (_, scene, cx) = open(None, Some(Place::Launch), cx);
        assert!(moves(&scene, cx));
        let frames =
            |cx: &mut VisualTestContext| scene.read_with(cx, |scene, _| scene.work.live_frames);
        let before = frames(cx);
        for _ in 0..5 {
            scene.update(cx, |scene, cx| {
                scene.time += 0.125;
                cx.emit(Ticked);
            });
        }
        cx.run_until_parked();
        // At most the frame in flight and the latest frame are useful.
        assert!((1..=2).contains(&(frames(cx) - before)));
    }

    #[gpui::test]
    fn a_tick_waits_for_the_next_frame_of_a_window_that_is_drawn_steadily(cx: &mut TestAppContext) {
        let (split, scene, cx) = open(None, Some(Place::Launch), cx);
        assert!(moves(&scene, cx));
        let count = |cx: &mut VisualTestContext| {
            scene.read_with(cx, |scene, cx| {
                let waits = &cx.debug_state()["windows"][0]["frame"]["layers_wait"];
                (scene.work.live_frames, waits.as_bool().unwrap())
            })
        };
        // Nothing else draws, so a tick is shown at once.
        let (mut ticks, _) = count(cx);
        cx.executor().advance_clock(Duration::from_millis(125));
        cx.run_until_parked();
        ticks += 1;
        assert_eq!(count(cx), (ticks, false));
        // Text streams in, a step every 75 ms, which a display
        // of 60 Hz shows after 67 or 83.
        let before = ticks;
        for step in 0..16 {
            split.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
            cx.executor().advance_clock(Duration::from_millis(83));
            cx.run_until_parked();
            let (now, waits) = count(cx);
            assert!(now == ticks || waits || step < 2, "a frame of its own");
            ticks = now;
        }
        assert!((9..=11).contains(&(ticks - before)), "{ticks}");
        // The last one does not wait for a frame that never comes.
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        assert!(!count(cx).1);
    }

    #[gpui::test]
    fn a_pane_clipped_away_draws_nothing_on_a_tick(cx: &mut TestAppContext) {
        let (split, scene, cx) = open(Some(Place::Open), Some(Place::Launch), cx);
        // Only the left pane fits.
        cx.simulate_resize(size(px(300.), px(500.)));
        cx.run_until_parked();
        assert!(moves(&scene, cx));
        let count = |cx: &mut VisualTestContext| {
            let frames = scene.read_with(cx, |scene, _| scene.work.frames);
            (split.read_with(cx, |split, _| split.renders), frames)
        };
        let (renders, frames) = count(cx);
        for _ in 0..8 {
            cx.executor().advance_clock(Duration::from_millis(125));
            cx.run_until_parked();
        }
        assert_eq!(count(cx), (renders, frames + 8));
        // Room for both again, and both follow the clock.
        cx.simulate_resize(size(px(1500.), px(900.)));
        cx.run_until_parked();
        let (renders, frames) = count(cx);
        cx.executor().advance_clock(Duration::from_millis(125));
        cx.run_until_parked();
        assert_eq!(count(cx), (renders, frames + 2));
    }

    /// Characters that need no font from the system, which only the main thread can open. Each has
    /// its own raster, which also follows where it stands between pixels and how light it is, and
    /// reaches into the neighboring cells.
    #[cfg(target_os = "macos")]
    struct Blocks(gpui::NoopTextSystem);

    #[cfg(target_os = "macos")]
    impl gpui::PlatformTextSystem for Blocks {
        fn add_fonts(&self, _: Vec<std::borrow::Cow<'static, [u8]>>) -> gpui::Result<()> {
            Ok(())
        }
        fn all_font_names(&self) -> Vec<String> {
            Vec::new()
        }
        fn font_id(&self, font: &gpui::Font) -> gpui::Result<FontId> {
            self.0.font_id(font)
        }
        fn font_metrics(&self, font_id: FontId) -> gpui::FontMetrics {
            self.0.font_metrics(font_id)
        }
        fn typographic_bounds(
            &self,
            font_id: FontId,
            glyph_id: GlyphId,
        ) -> gpui::Result<Bounds<f32>> {
            self.0.typographic_bounds(font_id, glyph_id)
        }
        fn advance(&self, _: FontId, _: GlyphId) -> gpui::Result<Size<f32>> {
            Ok(size(610., 0.))
        }
        fn glyph_for_char(&self, _: FontId, character: char) -> Option<GlyphId> {
            Some(GlyphId(character as u32))
        }
        fn glyph_raster_bounds(
            &self,
            params: &gpui::RenderGlyphParams,
        ) -> gpui::Result<Bounds<gpui::DevicePixels>> {
            let em = (f32::from(params.font_size) * params.scale_factor) as i32;
            Ok(Bounds {
                origin: point((-1).into(), (-em).into()),
                size: size((em + 2).into(), (em + 3).into()),
            })
        }
        fn rasterize_glyph(
            &self,
            params: &gpui::RenderGlyphParams,
            bounds: Bounds<gpui::DevicePixels>,
        ) -> gpui::Result<(Size<gpui::DevicePixels>, Vec<u8>)> {
            let area = i32::from(bounds.size.width) * i32::from(bounds.size.height);
            let look = params.glyph_id.0 * 31
                + u32::from(params.subpixel_variant.x) * 7
                + u32::from(params.dilation) * 13;
            Ok((
                bounds.size,
                (0..area as u32).map(|at| (at * look) as u8).collect(),
            ))
        }
        fn layout_line(
            &self,
            text: &str,
            font_size: Pixels,
            runs: &[gpui::FontRun],
        ) -> gpui::LineLayout {
            let mut line = self.0.layout_line(text, font_size, runs);
            let mut characters = text.chars();
            for run in &mut line.runs {
                for glyph in std::mem::take(&mut run.glyphs).iter() {
                    let mut glyph = glyph.clone();
                    glyph.id = GlyphId(characters.next().unwrap() as u32);
                    run.glyphs.push(glyph);
                }
            }
            line
        }
        fn recommended_rendering_mode(&self, _: FontId, _: Pixels) -> gpui::TextRenderingMode {
            gpui::TextRenderingMode::Grayscale
        }
        fn glyph_dilation_for_color(&self, color: Hsla) -> u8 {
            (color.l * 4.) as u8
        }
    }

    /// Two panes on one clock under a sheet, as the real renderer draws them.
    #[cfg(target_os = "macos")]
    struct Pictured {
        surfaces: [Entity<Surface>; 2],
        /// Paints the same characters without a live layer.
        plain: bool,
        opacity: f32,
        renders: usize,
    }

    #[cfg(target_os = "macos")]
    impl Render for Pictured {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.renders += 1;
            let plain = self.plain;
            let panes = self.surfaces.clone().map(|surface| {
                let pane = div().relative().w(px(403.)).h(px(500.));
                if !plain {
                    return pane.child(surface.cached(StyleRefinement::default().size_full()));
                }
                pane.child(
                    canvas(
                        |_, _, _| {},
                        move |_, _, window, cx| {
                            let glyphs = glyphs(&surface, cx);
                            let (faces, font_size) = {
                                let layout = surface.read(cx).layout.as_ref().unwrap();
                                (layout.faces.clone(), px(layout.font_size))
                            };
                            window.paint_layer(|window| {
                                for glyph in &glyphs {
                                    let face = &faces[glyph.face as usize];
                                    window
                                        .paint_glyph(
                                            glyph.origin,
                                            face.font_id,
                                            face.glyph_id,
                                            font_size,
                                            glyph.color,
                                        )
                                        .unwrap();
                                }
                            });
                        },
                    )
                    .size_full(),
                )
            });
            div()
                .size_full()
                .bg(gpui::white())
                .flex()
                .gap(px(5.))
                .opacity(self.opacity)
                .children(panes)
                .child(
                    div()
                        .absolute()
                        .top(px(120.))
                        .left(px(250.))
                        .w(px(300.))
                        .h(px(90.))
                        .bg(gpui::hsla(0.6, 0.5, 0.5, 0.4))
                        .child("A sheet in front of both"),
                )
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_tick_shows_what_a_full_drawing_shows() {
        let mut cx = gpui::HeadlessAppContext::with_platform(
            std::sync::Arc::new(Blocks(gpui::NoopTextSystem::new())),
            std::sync::Arc::new(()),
            gpui_platform::current_headless_renderer,
        );
        let scene = cx.new(|cx| {
            let mut scene = Scene::new("scenes".into(), cx);
            let settings = SettingsSnapshot {
                sequence: 0,
                settings: Vec::new(),
            };
            scene.configure(&settings, false, true, cx);
            scene
        });
        let window = cx
            .open_window(size(px(811.), px(500.)), |window, cx| {
                window.activate_window();
                let surfaces = [Place::Open, Place::Launch]
                    .map(|place| cx.new(|cx| Surface::new(scene.clone(), place, true, cx)));
                cx.new(|_| Pictured {
                    surfaces,
                    plain: false,
                    opacity: 1.,
                    renders: 0,
                })
            })
            .unwrap();
        cx.run_until_parked();
        let any = window.into();
        for (scale, opacity) in [(2., 1.), (1., 0.7)] {
            cx.simulate_window_scale_factor_change(any, scale);
            cx.update(|cx| {
                window.update(cx, |root, _, cx| {
                    root.opacity = opacity;
                    cx.notify();
                })
            })
            .unwrap();
            cx.run_until_parked();
            let renders = |cx: &mut gpui::HeadlessAppContext| {
                cx.update(|cx| window.read(cx).unwrap().renders)
            };
            let changes = |cx: &mut gpui::HeadlessAppContext| {
                cx.update(|cx| {
                    let surfaces = window.read(cx).unwrap().surfaces.clone();
                    surfaces.map(|surface| surface.read(cx).changes)
                })
            };
            let before = (renders(&mut cx), cx.capture_screenshot(any).unwrap());
            let changed = changes(&mut cx).map(|count| count + 4);
            for _ in 0..4 {
                cx.advance_clock(Duration::from_millis(125));
                cx.run_until_parked();
            }
            let ticked = cx.capture_screenshot(any).unwrap();
            assert_eq!(renders(&mut cx), before.0);
            assert_eq!(changes(&mut cx), changed, "all glyphs were painted");
            assert!(ticked != before.1, "the scene did not move");
            // The panes replayed around a changed view, then everything drawn afresh.
            cx.update(|cx| window.update(cx, |_, _, cx| cx.notify()))
                .unwrap();
            cx.run_until_parked();
            assert_eq!(renders(&mut cx), before.0 + 1);
            assert!(cx.capture_screenshot(any).unwrap() == ticked, "replayed");
            cx.update(|cx| window.update(cx, |_, window, _| window.refresh()))
                .unwrap();
            cx.run_until_parked();
            assert!(cx.capture_screenshot(any).unwrap() == ticked, "refreshed");
            // And as ordinary glyphs in one layer.
            let mut plain = |plain| {
                cx.update(|cx| {
                    window.update(cx, |root, _, cx| {
                        root.plain = plain;
                        cx.notify();
                    })
                })
                .unwrap();
                cx.run_until_parked();
                cx.capture_screenshot(any).unwrap()
            };
            assert!(plain(true) == ticked, "plain");
            assert!(plain(false) == ticked, "live again");
        }
    }

    #[gpui::test]
    fn a_place_that_only_moves_keeps_its_characters(cx: &mut TestAppContext) {
        let (_split, scene, cx) = open(None, None, cx);
        let surface = cx.new(|cx| Surface::new(scene, Place::Launch, true, cx));
        let mut draw = |x: f32, y: f32, width: f32| {
            cx.draw(point(px(x), px(y)), size(px(width), px(700.)), |_, _| {
                surface.clone().into_any_element()
            });
            cx.update(|_, cx| {
                let shown = glyphs(&surface, cx);
                (surface.read(cx).computations, shown)
            })
        };
        let (first, before) = draw(0., 0., 1300.);
        let (scrolled, after) = draw(24., 40., 1300.);
        assert_eq!(scrolled, first);
        assert!(!before.is_empty());
        assert_eq!(before.len(), after.len());
        for (before, after) in before.iter().zip(&after) {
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
        let (_split, scene, cx) = open(
            None,
            Some(Place::Picture {
                zoom: 0.5,
                column: 736.,
            }),
            cx,
        );
        assert!(!moves(&scene, cx));
    }

    #[gpui::test]
    fn a_conversation_shows_nothing_behind_its_text(cx: &mut TestAppContext) {
        let (_split, scene, cx) = open(None, None, cx);
        let (room, width) = (1000.0, 1300.0);
        for beside in [false, true] {
            let column = 736.;
            let place = Place::Conversation {
                room,
                beside,
                column,
            };
            let surface = cx.new(|cx| Surface::new(scene.clone(), place, true, cx));
            cx.draw(point(px(0.), px(0.)), size(px(width), px(700.)), |_, _| {
                surface.clone().into_any_element()
            });
            let glyphs = cx.update(|_, cx| glyphs(&surface, cx));
            // The text keeps to the middle of the room, at any height. Session details stand
            // in the rest.
            let text = (room - column) / 2.0..(room + column) / 2.0;
            let quiet = text.start..if beside { width } else { text.end };
            let at = |glyph: &SceneGlyph| f32::from(glyph.origin.x);
            // At the edges of the wider zone the characters are only nearly gone.
            let seen = |glyph: &SceneGlyph| !beside || glyph.color.a > 0.02;
            assert!(glyphs.iter().all(|glyph| {
                !seen(glyph) || at(glyph) > quiet.end || at(glyph) + 4.0 < quiet.start
            }));
            assert!(glyphs.iter().any(|glyph| at(glyph) < quiet.start));
            let right = (glyphs.iter()).any(|glyph| seen(glyph) && at(glyph) > text.end);
            assert_eq!(right, !beside);
        }
    }
}
