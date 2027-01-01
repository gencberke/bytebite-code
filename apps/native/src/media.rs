//! Chat media is local to one mounted workspace. It never constructs a URL,
//! opens a filesystem path, or delegates a recording to another application.
mod audio;
mod cards;
mod gallery;
mod reader;
pub(crate) mod revision;
mod seek;
mod video;
pub mod viewer;
pub use video::{VideoPlayback, VideoPosition};

use crate::theme::Palette;
use bytebite_code_contracts::ReadWorkspaceFileRequest;
use bytebite_code_native_client::workspace_access::LocalWorkspace;
use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, RenderImage, Subscription, Task, Window, div,
    prelude::*,
};
use gpui_component::slider::{SliderEvent, SliderState};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

pub enum MediaEvent {
    OpenFile { session_id: String, path: String },
}

impl EventEmitter<MediaEvent> for Media {}

struct Picture {
    data: Arc<RenderImage>,
    width: u32,
    height: u32,
    animated: bool,
    revision: String,
    inserted: u64,
}

impl Picture {
    fn bytes(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height) * 4
    }
}

pub enum Card<'a> {
    Audio(&'a str),
    Image(&'a str),
}

struct Playback {
    node: String,
    path: String,
    player: audio::Player,
    position: audio::Position,
    recording: Option<Arc<audio::Recording>>,
    seek: seek::SeekBar,
    _watch: Task<()>,
}

#[cfg(feature = "driver")]
type ThumbnailCenter = std::rc::Rc<std::cell::Cell<Option<gpui::Point<gpui::Pixels>>>>;

pub struct Media {
    #[cfg(feature = "driver")]
    pub driver_thumbnail: ThumbnailCenter,
    engine: LocalWorkspace,
    session: Option<String>,
    workspace: String,
    generation: u64,
    order: Vec<String>,
    loading: HashMap<String, Task<()>>,
    attempted: HashSet<String>,
    failed: HashMap<String, &'static str>,
    pictures: HashMap<String, Picture>,
    nodes: HashSet<String>,
    rechecks: HashMap<String, Task<()>>,
    /// Shown pictures whose file changed, waiting for one of the two reads.
    outdated: HashSet<String>,
    inserted: u64,
    selection: Option<gallery::Selection>,
    /// What the replies call their pictures, by path.
    labels: HashMap<String, String>,
    gallery_focus: gpui::FocusHandle,
    audio: Option<Playback>,
    checked_audio: Option<audio::Recording>,
    bookmarks: audio::Bookmarks,
    paused: audio::PausedClocks,
    error: Option<(String, &'static str)>,
    volume: Entity<SliderState>,
    audible: u32,
    _subscriptions: Vec<Subscription>,
}

impl Media {
    pub fn new(engine: LocalWorkspace, cx: &mut Context<Self>) -> Self {
        let volume = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(100.)
                .step(1.)
                .default_value(audio::volume() as f32)
        });
        let subscriptions = vec![
            cx.subscribe(&volume, |this, _, event: &SliderEvent, cx| {
                if let SliderEvent::Change(value) = event {
                    let level = value.start().round() as u32;
                    if level > 0 {
                        this.audible = level;
                    }
                    audio::set_volume(level);
                    cx.notify();
                }
            }),
            cx.on_release(|media, cx| media.clear(cx)),
        ];
        Self {
            engine,
            #[cfg(feature = "driver")]
            driver_thumbnail: Default::default(),
            session: None,
            workspace: String::new(),
            generation: 0,
            order: vec![],
            loading: HashMap::new(),
            attempted: HashSet::new(),
            failed: HashMap::new(),
            pictures: HashMap::new(),
            nodes: HashSet::new(),
            rechecks: HashMap::new(),
            outdated: HashSet::new(),
            inserted: 0,
            selection: None,
            labels: HashMap::new(),
            gallery_focus: cx.focus_handle(),
            audio: None,
            checked_audio: None,
            bookmarks: Default::default(),
            paused: Default::default(),
            error: None,
            volume,
            audible: 100,
            _subscriptions: subscriptions,
        }
    }

    /// Supply a local Session only. Hidden and remote panes call hide instead.
    pub fn begin(&mut self, session_id: Option<&str>, workspace: &str, cx: &mut Context<Self>) {
        let Some(id) = session_id.filter(|id| !id.is_empty() && !workspace.is_empty()) else {
            self.hide(cx);
            return;
        };
        if self.session.as_deref() != Some(id) || self.workspace != workspace {
            self.clear(cx);
            self.session = Some(id.into());
            self.workspace = workspace.into();
        }
    }

    pub(crate) fn begin_audio(
        &mut self,
        session: &str,
        workspace: &str,
        path: &str,
        binding: &str,
        revision: &str,
        cx: &mut Context<Self>,
    ) {
        let recording = audio::Recording::new(binding, path, revision);
        if self.session.is_some() && self.checked_audio.as_ref() != Some(&recording) {
            self.clear(cx);
        }
        self.begin(Some(session), workspace, cx);
        self.checked_audio = Some(recording);
    }

    fn clear(&mut self, cx: &mut App) {
        self.generation += 1;
        #[cfg(feature = "driver")]
        self.driver_thumbnail.set(None);
        self.session = None;
        self.workspace.clear();
        self.selection = None;
        self.labels.clear();
        self.audio = None;
        self.checked_audio = None;
        self.paused = Default::default();
        self.error = None;
        self.loading.clear();
        self.failed.clear();
        self.attempted.clear();
        self.nodes.clear();
        self.rechecks.clear();
        self.outdated.clear();
        self.order.clear();
        for (_, picture) in self.pictures.drain() {
            cx.drop_image(picture.data, None);
        }
    }

    pub fn hide(&mut self, cx: &mut Context<Self>) {
        if self.session.is_some() {
            self.clear(cx);
            cx.notify();
        }
    }

    /// The host may provide timeline order after prepending older Turns.
    pub fn order(&mut self, paths: impl IntoIterator<Item = String>) {
        self.order_paths(paths);
    }

    /// Borrowed form for callers that already hold the order slice.
    pub fn order_slice(&mut self, paths: &[String]) {
        self.order_paths(paths.iter().map(String::as_str));
    }

    fn order_paths<S: AsRef<str>>(&mut self, paths: impl IntoIterator<Item = S>) {
        let mut paths = paths.into_iter();
        // Walk the incoming order against the stored one without cloning or
        // hashing. Only a difference builds a replacement.
        let mut index = 0usize;
        while index < 512 {
            let Some(path) = paths.next() else { break };
            let path = path.as_ref();
            if !local_path(path) {
                continue;
            }
            if self.order.get(index).is_some_and(|current| current == path) {
                index += 1;
                continue;
            }
            // A duplicate of an earlier stored path is skipped, as the
            // full rebuild would skip it.
            if self.order[..index].iter().any(|seen| seen == path) {
                continue;
            }
            // Anything else changes the stored order. Start from the matching
            // stored prefix and filter the rest.
            let mut next: Vec<String> = self.order[..index].to_vec();
            let mut seen: HashSet<String> = next.iter().cloned().collect();
            let mut push = |path: &str, next: &mut Vec<String>| {
                if next.len() < 512 && local_path(path) && seen.insert(path.to_owned()) {
                    next.push(path.to_owned());
                }
            };
            push(path, &mut next);
            while next.len() < 512 {
                let Some(path) = paths.next() else { break };
                push(path.as_ref(), &mut next);
            }
            self.order = next;
            return;
        }
        if index != self.order.len() {
            self.order.truncate(index);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_item(
        &mut self,
        session_id: &str,
        path: &str,
        label: &str,
        card: Card<'_>,
        p: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let label = if label.trim().is_empty() {
            path.rsplit(['/', '\\']).next().unwrap_or(path)
        } else {
            label
        };
        if self.session.as_deref() != Some(session_id) || !local_path(path) {
            return div()
                .text_color(p.muted)
                .child(label.to_owned())
                .into_any_element();
        }
        let node = match card {
            Card::Image(node) => node,
            Card::Audio(node) if audio_path(path) => {
                return self.audio_card(node, path, label, p, window, cx);
            }
            Card::Audio(_) => return self.link(path, label, p, cx),
        };
        let ext = path
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default();
        if matches!(
            ext.as_str(),
            "png" | "jpg" | "jpeg" | "apng" | "gif" | "webp" | "svg" | "svgz"
        ) {
            return self.image_card(node, path, label, p, window, cx);
        }
        self.link(path, label, p, cx)
    }
}

pub(crate) fn audio_path(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)| {
        matches!(
            ext.to_ascii_lowercase().as_str(),
            "mp3" | "wav" | "m4a" | "flac" | "ogg" | "opus" | "aac"
        )
    })
}

fn request(session: &str, path: &str) -> ReadWorkspaceFileRequest {
    ReadWorkspaceFileRequest {
        session_id: session.to_owned(),
        path: path.to_owned(),
        table_source: None,
        known_image_sha256: None,
        line: None,
        end_line: None,
        cursor: None,
    }
}

fn local_path(path: &str) -> bool {
    if path.len() > 8192 || path.chars().any(char::is_control) {
        return false;
    }
    let path = path.trim_start();
    if path.is_empty()
        || path.starts_with('#')
        || path.contains("://")
        || path.starts_with("//")
        || path.starts_with("\\\\")
        || path.starts_with("/\\")
        || path.starts_with("\\/")
    {
        return false;
    }
    if let Some((prefix, rest)) = path.split_once(':') {
        if prefix.len() == 1
            && prefix.as_bytes()[0].is_ascii_alphabetic()
            && rest.starts_with(['/', '\\'])
        {
            return cfg!(windows) && !rest.contains(':');
        }
        if !prefix.contains(['/', '\\']) || cfg!(windows) {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn every_changed_picture_is_read_again(cx: &mut gpui::TestAppContext) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        // The engine answers from its own threads.
        cx.executor().allow_parking();
        cx.update(gpui_component::init);
        let folder = tempfile::tempdir().unwrap();
        let engine = LocalWorkspace::fixture(folder.path());
        let cx = cx.add_empty_window();
        let media = cx.update(|_, cx| cx.new(|cx| Media::new(engine, cx)));
        let paths = ["a.png", "b.png", "c.png", "d.png"];
        media.update_in(cx, |media, window, cx| {
            media.begin(Some("session"), "/workspace", cx);
            for path in paths {
                let frame = image::Frame::new(image::RgbaImage::new(1, 1));
                media.pictures.insert(
                    path.into(),
                    Picture {
                        data: Arc::new(RenderImage::new(vec![frame])),
                        width: 1,
                        height: 1,
                        animated: false,
                        revision: "first".into(),
                        inserted: 0,
                    },
                );
                media.reload_picture(path.into(), window, cx);
            }
            assert_eq!(media.loading.len(), 2);
        });
        // This engine has no such Session, so each read ends as a failure.
        for _ in 0..400 {
            cx.run_until_parked();
            if media.read_with(cx, |media, _| media.loading.is_empty()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        media.read_with(cx, |media, _| {
            assert!(paths.iter().all(|path| media.failed.contains_key(*path)));
        });
    }

    #[gpui::test]
    fn unchanged_gallery_order_keeps_its_stored_paths(cx: &mut gpui::TestAppContext) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        cx.update(gpui_component::init);
        let folder = tempfile::tempdir().unwrap();
        let engine = LocalWorkspace::fixture(folder.path());
        let cx = cx.add_empty_window();
        let media = cx.update(|_, cx| cx.new(|cx| Media::new(engine, cx)));
        media.update_in(cx, |media, _window, _cx| {
            let fresh = || {
                ["a.png", "https://x/y.png", "a.png", "b.mp3"]
                    .map(String::from)
                    .to_vec()
            };
            media.order(fresh());
            assert_eq!(media.order, ["a.png", "b.mp3"]);
            let stored: Vec<*const u8> = media.order.iter().map(|path| path.as_ptr()).collect();
            media.order(fresh());
            let now: Vec<*const u8> = media.order.iter().map(|path| path.as_ptr()).collect();
            assert_eq!(stored, now, "unchanged order replaced its stored paths");

            media.order_slice(&["b.mp3".to_owned(), "c.png".to_owned()]);
            assert_eq!(media.order, ["b.mp3", "c.png"]);
            media.order(Vec::<String>::new());
            assert!(media.order.is_empty());
            media.order((0..600).map(|index| format!("{index}.png")));
            assert_eq!(media.order.len(), 512);
        });
    }

    #[test]
    fn workspace_audio_formats_reach_the_decoder() {
        for ext in ["mp3", "wav", "m4a", "FLAC", "ogg", "opus", "aac"] {
            assert!(audio_path(&format!("album/song.{ext}")));
        }
        assert!(!audio_path("album/song.ogg.exe"));
    }

    #[test]
    fn media_targets_never_accept_network_or_data_addresses() {
        for path in [
            "https://example.com/a.mp3",
            "  //server/share/p.png",
            r"\\server\a.jpg",
            "data:image/png;base64,x",
            "file:/tmp/x.jpg",
            "javascript:x.jpg",
            "/\\host/a.m4a",
            "x\0.png",
        ] {
            assert!(!local_path(path));
        }
        assert!(local_path("resources/speech 1.M4A"));
        assert!(local_path("assets/100% done.png"));
    }
}
