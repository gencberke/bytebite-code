//! The New session ASCII scene backdrop and ByteBite ASCII art, for native GPUI.
//!
//! The backdrop draws Worm Road, user-supplied JSON and the five embedded scenes in
//! `apps/desktop/src/components/brand/scenes`, the shape sheet, figure placements, field shaders,
//! quiet zone, ink strengths, theme colors and motion settings from `scene-backdrop.tsx`,
//! `scene-renderer.ts`, `scene-shapes.ts`, `scene-cast.ts`, `scene-fields.ts` and
//! `lib/color-themes.json`. It draws with GPUI text glyphs; there is no HTML, JS or web context.
//!
//! [`Scene`] is the backdrop only. The greeting, composer and application controls are composed
//! separately above it, and the ASCII brand drawings live in [`art`] as their own GPUI elements/views.
//! Put the backdrop behind the composer, e.g.
//!
//! ```ignore
//! div()
//!     .relative()
//!     .size_full()
//!     .child(scene_backdrop) // Scene: .absolute().inset_0(), non-interactive
//!     .child(new_session_column)
//! ```
//!
//! A hidden or reduced-motion scene draws no timer at all; a moving scene wakes at 8 frames per
//! second, and only while the view is visible, the window is active and the quiet zone does not
//! cover the whole view, matching the desktop stage.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use bytebite_code_contracts::SettingsSnapshot;
use gpui::{
    App, Context, EventEmitter, FontWeight, Hsla, IntoElement, ParentElement, Pixels, Render, Rgba,
    SharedString, Styled, Subscription, Task, TextRun, Window, WindowVisibility, canvas, div, font,
    point, px,
};

use definition::SceneId;
use frame::{Cell, CellMetrics, FRAMES_PER_SECOND, QuietRect};

use theme::SceneChoice;

mod art;
mod art_data;
mod cast;
mod custom;
mod definition;
mod fields;
mod frame;
mod shapes;
pub mod theme;
mod worm_road;

pub use art::{
    AsciiArt, AsciiSize, AsciiSlot, ByteBiteFace, ByteBitePose, CrewMember, CrewSketch,
    ascii_art_element, bytebite_crew, bytebite_face, bytebite_pose, bytebite_swimming, crew_sketch,
    hammerhead_turn, ink_alpha, mono_font_family,
};
pub use definition::SceneId as BuiltInScene;
pub use frame::{FONT_SIZE, QuietRect as SceneQuietRect};

pub struct SceneCatalogChanged;
impl EventEmitter<SceneCatalogChanged> for Scene {}

#[derive(Clone)]
enum Picture {
    BuiltIn(SceneId),
    WormRoad,
    Custom(Arc<custom::Drawing>),
}

impl Picture {
    fn start(&self, moment: Option<usize>) -> f64 {
        match self {
            Self::BuiltIn(id) => frame::start_time(definition::scene_definition(*id), moment),
            Self::WormRoad => worm_road::MOMENTS[moment.unwrap_or(0) % worm_road::MOMENTS.len()],
            Self::Custom(d) => frame::start_time(&d.definition, moment),
        }
    }
}

#[derive(Default)]
struct Cache {
    #[cfg(feature = "driver")]
    frames: u64,
    #[cfg(feature = "driver")]
    layouts_ns: u64,
    #[cfg(feature = "driver")]
    paints_ns: u64,
    last: Option<([f64; 5], Rc<PrepaintedScene>)>,
    land: Option<worm_road::Land>,
    grid: Option<frame::Grid>,
}
type FrameCache = Rc<RefCell<Cache>>;

/// A prepared frame of the backdrop. Cells are computed once per prepaint and painted as ordinary
/// GPUI glyphs in the paint pass.
struct PrepaintedScene {
    metrics: CellMetrics,
    cells: Vec<Cell>,
    glyphs: Rc<[GlyphPlacement]>,
    font_size: f32,
}

#[derive(Clone, Copy)]
struct GlyphPlacement {
    font_id: gpui::FontId,
    glyph_id: gpui::GlyphId,
    advance: f32,
    baseline: f32,
}

#[derive(Clone)]
struct RenderSnapshot {
    picture: Picture,
    thumbnail: bool,
    cache: FrameCache,
    time: f64,
    kept: f32,
    quiet_override: Option<QuietRect>,
    preview: Option<bool>,
    ink: [f32; 3],
    field_rgb: [f32; 3],
    field_strength: f32,
    ink_strength: f32,
    mono_family: SharedString,
}

/// The native New session scene backdrop.
pub struct Scene {
    choice: SceneChoice,
    picture: Option<Picture>,
    folder: Option<PathBuf>,
    catalog: Arc<custom::Catalog>,
    problems: Vec<String>,
    loaded: bool,
    loading: Option<Task<()>>,
    preparing: Option<Task<()>>,
    cache: FrameCache,
    follow_system: bool,
    time: f64,
    pace: f64,
    kept: f32,
    allow_motion: bool,
    visible: bool,
    window_visible: bool,
    focused: bool,
    paused_by_layout: bool,
    ink: [f32; 3],
    field_rgb: [f32; 3],
    field_strength: f32,
    ink_strength: f32,
    quiet_override: Option<QuietRect>,
    preview: Option<bool>,
    moment: Option<usize>,
    mono_family: SharedString,
    task: Option<Task<()>>,
    last_tick: Option<Instant>,
    observers: Option<(Subscription, Subscription)>,
}

impl Scene {
    /// Creates the scene with the product defaults: Ocean, dark/light from the caller later, moving,
    /// Standard strength and Clear behind text.
    pub fn new(folder: PathBuf, cx: &mut Context<Self>) -> Self {
        let mut scene = Self::still(cx);
        scene.folder = Some(folder);
        scene
    }

    /// Displays a single composed moment without a timer, quiet zone or file access.
    pub fn still(cx: &mut Context<Self>) -> Self {
        let defaults = SettingsSnapshot {
            sequence: 0,
            settings: Vec::new(),
        };
        let resolved = theme::resolve(&defaults, false);
        let definition = definition::scene_definition(SceneId::Ocean);
        let time = frame::start_time(definition, None);
        Self {
            choice: resolved.choice,
            picture: Some(Picture::BuiltIn(SceneId::Ocean)),
            folder: None,
            catalog: Arc::default(),
            problems: Vec::new(),
            loaded: false,
            loading: None,
            preparing: None,
            cache: FrameCache::default(),
            follow_system: resolved.follow_system,
            time,
            pace: resolved.pace,
            kept: resolved.kept,
            allow_motion: false,
            visible: true,
            window_visible: true,
            focused: true,
            paused_by_layout: false,
            ink: resolved.ink,
            field_rgb: resolved.field,
            field_strength: resolved.field_strength,
            ink_strength: resolved.ink_strength,

            quiet_override: None,
            preview: None,
            moment: None,
            mono_family: art::mono_font_family(cx),
            task: None,
            last_tick: None,
            observers: None,
        }
    }

    /// Applies the Appearance settings from a settings snapshot, the effective dark mode and whether
    /// the New session surface is visible. Keeps the scene time when the same scene stays selected;
    /// resets to its first composed moment when the scene changes.
    pub fn configure(
        &mut self,
        settings: &SettingsSnapshot,
        dark: bool,
        visible: bool,
        cx: &mut Context<Self>,
    ) {
        self.configure_resolved(theme::resolve(settings, dark), visible, cx);
    }

    pub fn configure_resolved(
        &mut self,
        resolved: theme::ResolvedSettings,
        visible: bool,
        cx: &mut Context<Self>,
    ) {
        self.preview = None;
        self.follow_system = resolved.follow_system;
        let revealed = !self.visible && visible;
        self.visible = visible;
        self.ink = resolved.ink;
        self.field_rgb = resolved.field;
        self.field_strength = resolved.field_strength;
        self.ink_strength = resolved.ink_strength;
        if self.kept != resolved.kept {
            self.cache.borrow_mut().last = None;
        }
        self.kept = resolved.kept;
        self.pace = resolved.pace;
        let changed = self.choice != resolved.choice;
        self.choice = resolved.choice;
        if matches!(self.choice, SceneChoice::Custom(_))
            && (!self.loaded || revealed || changed)
            && self.visible
        {
            self.refresh_custom(cx);
        }
        self.select(changed, cx);
        self.update_motion(cx);
        cx.notify();
    }

    /// The chooser previews a 1200 × 500 window scaled to its own bounds.
    /// Configure restores the live surface, so a preview cannot affect the next tab.
    pub fn set_preview(&mut self, session: bool, cx: &mut Context<Self>) {
        self.preview = Some(session);
        cx.notify();
    }

    pub fn custom_scenes(&self) -> &[(String, String)] {
        &self.catalog.names
    }
    pub fn problems(&self) -> &[String] {
        &self.problems
    }
    pub fn folder(&self) -> &Path {
        self.folder.as_deref().unwrap_or(Path::new(""))
    }
    pub fn copy_custom_from(&mut self, source: &Scene) {
        if self.folder.is_none() {
            self.catalog = source.catalog.clone();
            self.loaded = true;
        }
    }

    pub fn open_folder(&mut self, cx: &mut Context<Self>) {
        let Some(path) = &self.folder else { return };
        let created = std::fs::create_dir(path);
        if (created.is_ok()
            || created.is_err_and(|e| e.kind() == std::io::ErrorKind::AlreadyExists))
            && custom::directory(path).is_ok()
        {
            cx.open_with_system(path);
        } else {
            self.problems.clone_from(&self.catalog.problems);
            self.problems
                .push("The scenes folder could not be opened.".into());
            cx.emit(SceneCatalogChanged);
            cx.notify();
        }
    }

    pub fn refresh_custom(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.folder.clone() else {
            return;
        };
        if self.loading.is_some() {
            return;
        }
        let old = self.catalog.clone();
        let read = cx
            .background_executor()
            .spawn(async move { Arc::new(old.load(&path)) });
        self.loading = Some(cx.spawn(async move |this, cx| {
            let catalog = read.await;
            let _ = this.update(cx, |scene, cx| {
                scene.loading = None;
                scene.loaded = true;
                scene.catalog = catalog;
                scene.select(false, cx);
                scene.update_motion(cx);
                cx.emit(SceneCatalogChanged);
                cx.notify();
            });
        }));
    }

    fn select(&mut self, changed: bool, cx: &mut Context<Self>) {
        self.problems.clone_from(&self.catalog.problems);
        let next = match &self.choice {
            SceneChoice::None => None,
            SceneChoice::WormRoad => Some(Picture::WormRoad),
            SceneChoice::BuiltIn(id) => Some(Picture::BuiltIn(*id)),
            SceneChoice::Custom(file) => {
                if let Some(drawing) = self.catalog.drawings.get(file) {
                    Some(Picture::Custom(drawing.clone()))
                } else {
                    if self.loaded {
                        self.problems.push(format!(
                            "Could not load {}. Showing Ocean.",
                            file.chars().take(200).collect::<String>()
                        ));
                    }
                    Some(Picture::BuiltIn(SceneId::Ocean))
                }
            }
        };
        let same = match (&self.picture, &next) {
            (Some(Picture::Custom(a)), Some(Picture::Custom(b))) => Arc::ptr_eq(a, b),
            (Some(Picture::BuiltIn(a)), Some(Picture::BuiltIn(b))) => a == b,
            (Some(Picture::WormRoad), Some(Picture::WormRoad)) | (None, None) => true,
            _ => false,
        };
        if !same || changed {
            self.preparing = None;
            self.picture = next;
            self.cache = FrameCache::default();
            self.time = self.picture.as_ref().map_or(0., |p| p.start(self.moment));
            self.last_tick = None;
        }
        if self.visible
            && self.preparing.is_none()
            && let Some(Picture::Custom(drawing)) = &self.picture
            && drawing.sheet.get().is_none()
        {
            let drawing = drawing.clone();
            let work = cx.background_executor().spawn(async move {
                drawing
                    .sheet
                    .get_or_init(|| shapes::draw_shapes(&drawing.definition.shapes));
            });
            self.preparing = Some(cx.spawn(async move |this, cx| {
                work.await;
                let _ = this.update(cx, |scene, cx| {
                    scene.preparing = None;
                    scene.update_motion(cx);
                    cx.notify();
                });
            }));
        }
    }

    fn update_motion(&mut self, cx: &mut Context<Self>) {
        self.allow_motion = self.folder.is_some()
            && theme::moves(self.pace, self.follow_system, cx.reduce_motion());
        self.refresh_motion(cx);
    }

    /// Supplying the measured quiet rectangle (the greeting and composer plus 52 px margin, in pixels
    /// relative to the scene's top-left corner) aligns the superellipse exactly with the real column.
    /// `None` uses the desktop launch-column heuristic in `frame::default_quiet_rect`.
    pub fn set_quiet_rect(&mut self, rect: Option<QuietRect>, cx: &mut Context<Self>) {
        if self.quiet_override == rect {
            return;
        }
        self.cache.borrow_mut().last = None;
        self.quiet_override = rect;
        cx.notify();
    }

    /// Chooses which composed moment a visit starts from; `None` picks the first moment. Resets the
    /// scene time to that moment, as changing `moment` does in the desktop app.
    pub fn set_moment(&mut self, moment: Option<usize>, cx: &mut Context<Self>) {
        self.moment = moment;
        if let Some(picture) = &self.picture {
            self.time = picture.start(moment);
            self.last_tick = None;
        }
        cx.notify();
    }

    /// The built-in scene currently resolving, if any.
    pub fn visible_scene(&self) -> Option<SceneId> {
        match self.picture.as_ref() {
            Some(Picture::BuiltIn(id)) => Some(*id),
            _ => None,
        }
    }

    /// Whether the scene is currently allowed to move (before window focus/visibility checks).
    pub fn is_moving(&self) -> bool {
        self.allow_motion && self.picture.is_some()
    }

    /// Current scene time in seconds of scene time.
    pub fn scene_time(&self) -> f64 {
        self.time
    }

    /// Driver-only cumulative work for the current scene, without per-cell timing.
    #[cfg(feature = "driver")]
    pub fn measurements(&self) -> serde_json::Value {
        let cache = self.cache.borrow();
        serde_json::json!({
            "seconds":self.time, "moving":self.animation_active(), "frames":cache.frames,
            "layout_ns":cache.layouts_ns, "paint_ns":cache.paints_ns
        })
    }

    /// Whether the saved choice draws anything at all.
    pub fn is_empty(&self) -> bool {
        self.picture.is_none()
    }

    fn animation_active(&self) -> bool {
        self.visible
            && self.window_visible
            && self.focused
            && self.allow_motion
            && self.picture.is_some()
            && self.observers.is_some()
            && self.preparing.is_none()
            && !self.paused_by_layout
    }

    fn refresh_motion(&mut self, cx: &mut Context<Self>) {
        if self.animation_active() {
            if self.task.is_none() {
                self.start_task(cx);
            }
        } else {
            self.task = None;
            self.last_tick = None;
        }
    }

    fn start_task(&mut self, cx: &mut Context<Self>) {
        if self.task.is_some() {
            return;
        }
        self.last_tick = None;
        let interval = Duration::from_millis(1000 / FRAMES_PER_SECOND as u64);
        self.task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(interval).await;
                let Ok(()) = this.update(cx, |scene, cx| {
                    if !scene.animation_active() {
                        return;
                    }
                    scene.tick();
                    cx.notify();
                }) else {
                    break;
                };
            }
        }));
    }

    fn tick(&mut self) {
        let now = Instant::now();
        if let Some(last) = self.last_tick {
            // Scene time advances only while the scene moves, and never jumps after a pause.
            let elapsed = now.duration_since(last).as_secs_f64().min(0.25);
            self.time += elapsed * self.pace;
        }
        self.last_tick = Some(now);
    }

    /// Stop the clock immediately on close-to-hide. The selected surface and
    /// preview stay mounted. Window activation restores focus on return.
    pub fn suspend_until_activation(&mut self, cx: &mut Context<Self>) {
        self.focused = false;
        self.refresh_motion(cx);
    }

    fn observe_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.observers.is_some() {
            return;
        }
        self.mono_family = art::mono_font_family(cx);
        self.window_visible = window.visibility() == WindowVisibility::Visible;
        self.focused = window.is_window_active();
        let visibility = cx.observe_window_visibility(window, |this, visibility, _window, cx| {
            this.window_visible = visibility == WindowVisibility::Visible;
            this.refresh_motion(cx);
            cx.notify();
        });
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            this.focused = window.is_window_active();
            if this.focused && this.visible && matches!(this.choice, SceneChoice::Custom(_)) {
                this.refresh_custom(cx);
            }
            this.update_motion(cx);
            cx.notify();
        });
        self.observers = Some((visibility, activation));
    }

    fn snapshot(&self) -> Option<RenderSnapshot> {
        // An explicit paint can arrive before the window's visibility callback.
        // Keep the last composition on that frame. Only animation_active starts
        // the clock, so an occluded window never wakes itself to draw.
        if !self.visible || self.preparing.is_some() {
            return None;
        }
        let picture = self.picture.clone()?;
        let thumbnail = self.folder.is_none();
        let ink = if matches!(picture, Picture::WormRoad) {
            1.5
        } else {
            1.0
        } * if thumbnail { 2.4 } else { 1.0 };
        Some(RenderSnapshot {
            picture,
            thumbnail,
            cache: self.cache.clone(),
            time: self.time,
            kept: self.kept,
            quiet_override: self.quiet_override,
            preview: self.preview,
            ink: self.ink,
            field_rgb: self.field_rgb,
            field_strength: (self.field_strength * ink).min(1.),
            ink_strength: (self.ink_strength * ink).min(1.),
            mono_family: self.mono_family.clone(),
        })
    }
}

impl Render for Scene {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.observe_window(window, cx);
        let paused = self.paused_by_layout;
        let owner = cx.weak_entity();
        self.update_motion(cx);

        let root = div().absolute().inset_0();
        let Some(snapshot) = self.snapshot() else {
            return root;
        };
        let snapshot_for_paint = snapshot.clone();
        root.child(
            canvas(
                move |bounds, window, _cx| {
                    let width = bounds.size.width.as_f32();
                    let height = bounds.size.height.as_f32();
                    let clipped = bounds.intersect(&window.content_mask().bounds).is_empty();
                    let covered = frame::crowded(
                        snapshot.quiet_rect(width, height),
                        width,
                        height,
                        snapshot.kept,
                    );
                    let skip = clipped || width < 1. || height < 1.;
                    let pause = skip || covered;
                    if !snapshot.thumbnail && paused != pause {
                        window.on_next_frame(move |_, cx| {
                            let _ = owner.update(cx, |scene, cx| {
                                scene.paused_by_layout = pause;
                                scene.update_motion(cx);
                            });
                        });
                    }
                    if skip {
                        None
                    } else {
                        #[cfg(feature = "driver")]
                        let start = Instant::now();
                        let result = prepaint_scene(bounds, window, &snapshot);
                        #[cfg(feature = "driver")]
                        {
                            snapshot.cache.borrow_mut().layouts_ns +=
                                start.elapsed().as_nanos() as u64;
                        }
                        result
                    }
                },
                move |bounds, frame, window, _cx| {
                    if let Some(frame) = frame {
                        // Like GPUI text runs, the backdrop's glyphs share a draw order.
                        // Insert one layer into the window's bounds tree instead of one entry per cell.
                        #[cfg(feature = "driver")]
                        let start = Instant::now();
                        window.paint_layer(|window| {
                            paint_scene(bounds, &frame, &snapshot_for_paint, window);
                        });
                        #[cfg(feature = "driver")]
                        {
                            let elapsed = start.elapsed().as_nanos() as u64;
                            let mut cache = snapshot_for_paint.cache.borrow_mut();
                            cache.paints_ns += elapsed;
                            cache.frames += 1;
                        }
                    }
                },
            )
            .size_full(),
        )
    }
}

/// Shapes the scene's glyphs and computes the cell picture for the current bounds.
fn prepaint_scene(
    bounds: gpui::Bounds<Pixels>,
    window: &mut Window,
    snapshot: &RenderSnapshot,
) -> Option<Rc<PrepaintedScene>> {
    let width = bounds.size.width.as_f32();
    let height = bounds.size.height.as_f32();
    if width < 1.0 || height < 1.0 {
        return None;
    }
    let scale = window.scale_factor();
    let key = [
        width as f64,
        height as f64,
        scale as f64,
        snapshot.time,
        match snapshot.preview {
            None => 0.,
            Some(false) => 1.,
            Some(true) => 2.,
        },
    ];
    let mut cache = snapshot.cache.borrow_mut();
    if let Some((last, result)) = &cache.last
        && *last == key
    {
        return Some(result.clone());
    }
    let (alphabet, size) = if matches!(snapshot.picture, Picture::WormRoad) {
        (worm_road::GLYPHS, 5.)
    } else {
        (frame::GLYPHS, FONT_SIZE)
    };
    let font_size = if snapshot.thumbnail {
        size / 4.
    } else if snapshot.preview.is_some() {
        (size * width / 1200.).max(1.)
    } else {
        size
    };
    let text_system = window.text_system();
    let mut scene_font = font(snapshot.mono_family.clone());
    scene_font.weight = FontWeight(500.0);
    let run = |len: usize| TextRun {
        len,
        font: scene_font.clone(),
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    // `measureText('M')` in the desktop glyph sheet: the cell width is the rounded advance of M.
    let measure_m = text_system
        .layout_line("M", px(font_size), &[run(1)], None)
        .width
        .as_f32();
    let metrics = frame::cell_metrics(
        width,
        height,
        if snapshot.thumbnail { 4.0 } else { scale },
        measure_m,
        font_size,
    )?;
    let quiet = frame::scene_quiet(
        (!snapshot.thumbnail).then(|| snapshot.quiet_rect(width, height)),
        width,
        height,
        &metrics,
        snapshot.kept,
    );
    let cells = match &snapshot.picture {
        Picture::BuiltIn(id) => frame::render_cells(
            &mut cache.grid,
            definition::scene_definition(*id),
            shapes::shapes_for(*id),
            snapshot.time,
            &metrics,
            quiet.as_ref(),
        ),
        Picture::Custom(d) => frame::render_cells(
            &mut cache.grid,
            &d.definition,
            d.sheet.get()?,
            snapshot.time,
            &metrics,
            quiet.as_ref(),
        ),
        Picture::WormRoad => {
            worm_road::render(&mut cache.land, snapshot.time, &metrics, quiet.as_ref())
        }
    };
    // Shaping the same printable alphabet at animation speed is unnecessary.
    let glyphs = if let Some((_, frame)) = &cache.last
        && frame.metrics.cell_h == metrics.cell_h
        && frame.font_size == font_size
    {
        frame.glyphs.clone()
    } else {
        let mut glyphs = Vec::with_capacity(alphabet.chars().count());
        for character in alphabet.chars() {
            let mut buffer = [0u8; 4];
            let text: &str = character.encode_utf8(&mut buffer);
            let layout = text_system.layout_line(text, px(font_size), &[run(text.len())], None);
            let glyph = layout
                .runs
                .first()
                .and_then(|run| run.glyphs.first())
                .map(|glyph| GlyphPlacement {
                    font_id: layout.runs[0].font_id,
                    glyph_id: glyph.id,
                    advance: layout.width.as_f32(),
                    baseline: text_system
                        .baseline_offset(layout.runs[0].font_id, px(font_size), px(metrics.cell_h))
                        .as_f32(),
                })
                .unwrap_or(GlyphPlacement {
                    font_id: gpui::FontId(0),
                    glyph_id: gpui::GlyphId(0),
                    advance: 0.0,
                    baseline: 0.0,
                });
            glyphs.push(glyph);
        }
        Rc::from(glyphs)
    };
    let result = Rc::new(PrepaintedScene {
        metrics,
        cells,
        glyphs,
        font_size,
    });
    cache.last = Some((key, result.clone()));
    Some(result)
}

/// Paints every non-empty cell as a single GPUI glyph with its own alpha, avoiding any per-cell
/// element or layout node.
fn paint_scene(
    bounds: gpui::Bounds<Pixels>,
    frame: &PrepaintedScene,
    snapshot: &RenderSnapshot,
    window: &mut Window,
) {
    let metrics = &frame.metrics;
    let cols = metrics.cols;
    let rows = metrics.rows;
    let left = bounds.left().as_f32();
    let top = bounds.top().as_f32();
    let font_size = px(frame.font_size);
    for row in 0..rows {
        let cell_top = top + row as f32 * metrics.cell_h;
        for col in 0..cols {
            let cell = frame.cells[row * cols + col];
            if cell.glyph == 0 {
                continue;
            }
            let Some(glyph) = frame.glyphs.get(cell.glyph as usize) else {
                continue;
            };
            let alpha = (cell.ink
                * (snapshot.field_strength
                    + cell.tone * (snapshot.ink_strength - snapshot.field_strength)))
                .clamp(0., 1.);
            if alpha < 0.5 / 255. {
                continue;
            }
            let rgb: [f32; 3] = std::array::from_fn(|i| {
                snapshot.field_rgb[i] + cell.tone * (snapshot.ink[i] - snapshot.field_rgb[i])
            });
            let color = Hsla::from(Rgba {
                r: rgb[0],
                g: rgb[1],
                b: rgb[2],
                a: alpha,
            });
            let origin_x =
                left + col as f32 * metrics.cell_w + (metrics.cell_w - glyph.advance) / 2.0;
            let origin_y = cell_top + glyph.baseline;
            let _ = window.paint_glyph(
                point(px(origin_x), px(origin_y)),
                glyph.font_id,
                glyph.glyph_id,
                font_size,
                color,
            );
        }
    }
}

impl RenderSnapshot {
    fn quiet_rect(&self, width: f32, height: f32) -> QuietRect {
        if let Some(session) = self.preview {
            let zoom = width / 1200.;
            return QuietRect {
                center_x: width / 2.,
                center_y: if session {
                    height / 2.
                } else {
                    height - (48. + 100.) * zoom
                },
                half_width: ((if session { 368. } else { 448. }) + frame::QUIET_MARGIN) * zoom,
                half_height: if session {
                    1.5 * height + frame::QUIET_MARGIN * zoom
                } else {
                    (100. + frame::QUIET_MARGIN) * zoom
                },
            };
        }
        self.quiet_override
            .unwrap_or_else(|| frame::default_quiet_rect(width, height))
    }
}

/// Helper for callers that have an `App` and want the default monospace family as a `SharedString`.
pub fn default_mono_family(cx: &App) -> SharedString {
    art::mono_font_family(cx)
}
