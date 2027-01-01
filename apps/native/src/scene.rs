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
//! Put a [`SceneBackdrop`] behind the composer, e.g.
//!
//! ```ignore
//! div()
//!     .relative()
//!     .size_full()
//!     .child(SceneBackdrop::new(&scene, Place::Launch)) // fills its parent, non-interactive
//!     .child(new_session_column)
//! ```
//!
//! A hidden or reduced-motion scene draws no timer at all; a moving scene wakes at 8 frames per
//! second, and only while a place that shows it is drawn, the window is active and the quiet zone
//! there does not cover the whole view, matching the desktop stage.

use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Weak,
    sync::Arc,
    time::{Duration, Instant},
};

use bytebite_code_contracts::SettingsSnapshot;
use gpui::{
    App, Context, EventEmitter, IntoElement, Render, SharedString, Subscription, Task, WeakEntity,
    Window, WindowVisibility,
};

use definition::SceneId;
use frame::FRAMES_PER_SECOND;

use theme::SceneChoice;

mod art;
mod art_data;
mod backdrop;
mod cast;
mod cells;
mod custom;
mod definition;
mod estimate;
mod fields;
mod figures;
mod frame;
mod shapes;
mod soft;
pub mod theme;
mod worm_road;

pub use art::{
    AsciiArt, AsciiSize, AsciiSlot, ByteBiteFace, ByteBitePose, CrewMember, CrewSketch,
    ascii_art_element, bytebite_crew, bytebite_face, bytebite_pose, bytebite_swimming, crew_sketch,
    hammerhead_turn, ink_alpha, mono_font_family,
};
pub use backdrop::{Place, SceneBackdrop};
pub use definition::SceneId as BuiltInScene;
pub use frame::FONT_SIZE;
pub use soft::REST as SOFT_REST;

pub struct SceneCatalogChanged;
impl EventEmitter<SceneCatalogChanged> for Scene {}

/// The clock moved on. Each place then shows its next frame without a notification, which would
/// draw the whole window again.
pub struct Ticked;
impl EventEmitter<Ticked> for Scene {}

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

    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Custom(a), Self::Custom(b)) => Arc::ptr_eq(a, b),
            (Self::BuiltIn(a), Self::BuiltIn(b)) => a == b,
            (Self::WormRoad, Self::WormRoad) => true,
            _ => false,
        }
    }
}

/// Everything but its picture and time that decides how a scene looks.
#[derive(Clone, Debug, PartialEq)]
struct Shown {
    drawable: bool,
    preview: Option<bool>,
    kept: f32,
    ink: [f32; 3],
    field: [f32; 3],
    field_strength: f32,
    ink_strength: f32,
    mono_family: SharedString,
}

/// Driver-only cumulative work for the current scene, without per-cell timing.
#[cfg(feature = "driver")]
#[derive(Default)]
struct Work {
    frames: u64,
    /// The frames among them that were shown without drawing the window.
    live_frames: u64,
    layouts_ns: u64,
    paints_ns: u64,
}

/// The chosen scene, its colors and its clock. [`SceneBackdrop`] draws it.
pub struct Scene {
    choice: SceneChoice,
    picture: Option<Picture>,
    folder: Option<PathBuf>,
    catalog: Arc<custom::Catalog>,
    problems: Vec<String>,
    loaded: bool,
    loading: Option<Task<()>>,
    preparing: Option<Task<()>>,
    #[cfg(feature = "driver")]
    work: Work,
    follow_system: bool,
    time: f64,
    /// Counts the times the scene started again, at another picture or another moment.
    visit: u64,
    /// Whether the scene moves in each place that draws it. A place that is gone has dropped its.
    places: Vec<Weak<Cell<bool>>>,
    surfaces: Vec<WeakEntity<backdrop::Surface>>,
    soft: soft::Soft,
    pace: f64,
    kept: f32,
    allow_motion: bool,
    /// Whether a dialog covers the scene, which stays in sight and holds still.
    resting: bool,
    visible: bool,
    window_visible: bool,
    focused: bool,
    ink: [f32; 3],
    field_rgb: [f32; 3],
    field_strength: f32,
    ink_strength: f32,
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
            #[cfg(feature = "driver")]
            work: Work::default(),
            follow_system: resolved.follow_system,
            time,
            visit: 0,
            places: Vec::new(),
            surfaces: Vec::new(),
            soft: Default::default(),
            pace: resolved.pace,
            kept: resolved.kept,
            allow_motion: false,
            resting: false,
            visible: true,
            window_visible: true,
            focused: true,
            ink: resolved.ink,
            field_rgb: resolved.field,
            field_strength: resolved.field_strength,
            ink_strength: resolved.ink_strength,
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
        let before = (self.shown(), self.visit);
        self.preview = None;
        self.follow_system = resolved.follow_system;
        self.mono_family = art::mono_font_family(cx);
        let revealed = !self.visible && visible;
        self.visible = visible;
        self.ink = resolved.ink;
        self.field_rgb = resolved.field;
        self.field_strength = resolved.field_strength;
        self.ink_strength = resolved.ink_strength;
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
        // The desktop configures the scene on every change of its surface, mostly with the same
        // settings. Only a different look is worth a drawing.
        if before != (self.shown(), self.visit) {
            cx.notify();
        }
    }

    /// Holds the picture still while a dialog covers it, and goes on from there.
    pub fn rest(&mut self, resting: bool, cx: &mut Context<Self>) {
        if self.resting != resting {
            self.resting = resting;
            self.refresh_motion(cx);
        }
    }

    /// The chooser previews a 1200 × 500 window scaled to its own bounds.
    /// Configure restores the live surface, so a preview cannot affect the next tab.
    pub fn set_preview(&mut self, session: bool, cx: &mut Context<Self>) {
        self.preview = Some(session);
        cx.notify();
    }

    fn shown(&self) -> Shown {
        // Worm Road is drawn finer, and a thumbnail far smaller, so both need stronger ink.
        let weight = if matches!(self.picture, Some(Picture::WormRoad)) {
            1.5
        } else {
            1.0
        } * if self.folder.is_none() { 2.4 } else { 1.0 };
        Shown {
            drawable: self.visible && self.preparing.is_none(),
            preview: self.preview,
            kept: self.kept,
            ink: self.ink,
            field: self.field_rgb,
            field_strength: (self.field_strength * weight).min(1.),
            ink_strength: (self.ink_strength * weight).min(1.),
            mono_family: self.mono_family.clone(),
        }
    }

    /// The picture to draw now. An explicit paint can arrive before the window's visibility
    /// callback; keep the last composition on that frame. Only `animation_active` starts the clock,
    /// so an occluded window never wakes itself to draw.
    fn drawable(&self) -> Option<Picture> {
        self.picture.clone().filter(|_| self.shown().drawable)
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
                let problems = std::mem::take(&mut scene.problems);
                let changed = !scene.catalog.same(&catalog);
                scene.catalog = catalog;
                scene.select(false, cx);
                scene.update_motion(cx);
                // The folder is read again whenever the window gets focus, and is rarely different.
                if changed || scene.problems != problems {
                    cx.emit(SceneCatalogChanged);
                    cx.notify();
                }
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
            (Some(before), Some(next)) => before.same(next),
            (before, next) => before.is_none() && next.is_none(),
        };
        if !same || changed {
            self.preparing = None;
            self.picture = next;
            #[cfg(feature = "driver")]
            {
                self.work = Work::default();
            }
            self.time = self.picture.as_ref().map_or(0., |p| p.start(self.moment));
            self.visit += 1;
            self.last_tick = None;
        }
        // Start on the shapes now, so the first frame finds them drawn or nearly so.
        if self.visible
            && let Some(Picture::BuiltIn(id)) = self.picture
            && !shapes::drawn(id)
        {
            cx.background_executor()
                .spawn(async move {
                    shapes::shapes_for(id);
                })
                .detach();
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

    /// Chooses which composed moment a visit starts from; `None` picks the first moment. Resets the
    /// scene time to that moment, as changing `moment` does in the desktop app.
    pub fn set_moment(&mut self, moment: Option<usize>, cx: &mut Context<Self>) {
        self.moment = moment;
        if let Some(picture) = &self.picture {
            self.time = picture.start(moment);
            self.visit += 1;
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
        serde_json::json!({
            "seconds":self.time, "moving":self.animation_active(), "frames":self.work.frames, "live_frames":self.work.live_frames,
            "layout_ns":self.work.layouts_ns, "paint_ns":self.work.paints_ns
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
            && !self.resting
            && self.picture.is_some()
            && self.observers.is_some()
            && self.preparing.is_none()
            && self
                .places
                .iter()
                .any(|place| place.upgrade().is_some_and(|moving| moving.get()))
    }

    fn refresh_motion(&mut self, cx: &mut Context<Self>) {
        self.places.retain(|place| place.strong_count() > 0);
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
        // The first step shows the time since now, not this same frame again.
        self.last_tick = Some(Instant::now());
        let interval = Duration::from_millis(1000 / FRAMES_PER_SECOND as u64);
        self.task = Some(cx.spawn(async move |this, cx| {
            let mut next = cx.background_executor().now() + interval;
            loop {
                let now = cx.background_executor().now();
                if let Some(wait) = next.checked_duration_since(now) {
                    cx.background_executor().timer(wait).await;
                }
                let fired = cx.background_executor().now();
                next = next_tick_deadline(next, fired, interval);
                let ticked = this.update(cx, |scene, cx| {
                    if !scene.animation_active() {
                        // Nothing says so when the last place that drew the scene goes away. The
                        // next one to appear starts the clock again.
                        if let Some(task) = scene.task.take() {
                            task.detach();
                        }
                        scene.last_tick = None;
                        return false;
                    }
                    scene.advance(Instant::now());
                    cx.emit(Ticked);
                    true
                });
                if !matches!(ticked, Ok(true)) {
                    break;
                }
            }
        }));
    }

    /// Moves the scene's clock on to `now`. Each place then has another frame to list.
    fn advance(&mut self, now: Instant) {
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
}

/// A scene mounted as it is stands behind New session.
impl Render for Scene {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        SceneBackdrop::new(&cx.entity(), Place::Launch)
    }
}

/// Schedules the next tick on the fixed `interval` grid so wake and render
/// jitter do not drift the frame rate below 8 Hz, while skipping catch-up
/// bursts after a stall longer than one interval.
fn next_tick_deadline(previous: Instant, fired: Instant, interval: Duration) -> Instant {
    let candidate = previous + interval;
    if fired >= candidate {
        fired + interval
    } else {
        candidate
    }
}

/// Helper for callers that have an `App` and want the default monospace family as a `SharedString`.
pub fn default_mono_family(cx: &App) -> SharedString {
    art::mono_font_family(cx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{AppContext, TestAppContext};

    #[gpui::test]
    fn a_code_font_change_refreshes_the_scene_family(cx: &mut TestAppContext) {
        let scene = cx.update(|cx| {
            gpui_component::init(cx);
            cx.new(Scene::still)
        });
        let before = cx.update(|cx| scene.read(cx).mono_family.clone());
        let next: SharedString = "Scene Test Mono".into();
        cx.update(|cx| {
            gpui_component::Theme::update(cx, |theme| {
                theme.mono_font_family = next.clone();
            });
        });
        let settings = SettingsSnapshot {
            sequence: 0,
            settings: Vec::new(),
        };
        scene.update(cx, |scene, cx| {
            scene.configure_resolved(theme::resolve(&settings, false), true, cx);
        });
        let after = cx.update(|cx| scene.read(cx).mono_family.clone());
        assert_ne!(before, after);
        assert_eq!(after, next);
        assert_eq!(
            cx.update(|cx| scene.read(cx).shown().mono_family.clone()),
            next
        );
    }

    #[test]
    fn fixed_interval_pacing_keeps_eight_fps_under_jitter_without_bursting() {
        let interval = Duration::from_millis(125);
        let start = Instant::now();
        let mut next = start + interval;
        let mut last_fired = start;
        for _ in 0..40 {
            // Simulate 6 ms of timer + dispatch latency on every tick.
            last_fired = next + Duration::from_millis(6);
            next = next_tick_deadline(next, last_fired, interval);
        }
        // 40 ticks stay aligned to 5.0 s + 6 ms instead of drifting by 40 * 6 ms.
        assert_eq!(
            last_fired.duration_since(start),
            Duration::from_millis(5006)
        );
        // After a long stall (> 1 interval), advance from fired instead of bursting.
        let stalled = next + Duration::from_millis(400);
        assert_eq!(
            next_tick_deadline(next, stalled, interval),
            stalled + interval
        );
    }
}
