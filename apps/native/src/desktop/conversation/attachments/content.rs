//! Saved messages use the engine's immutable attachment identity. Neither the
//! filename nor text supplied by the attachment is a local path or an instruction.
use super::{playback::Playback, *};
use base64::Engine as _;
use bytebite_code_native_client::workspace_access::LocalWorkspace;
use image::{AnimationDecoder, Frame, ImageDecoder, ImageFormat, ImageReader};
use std::io::Cursor;
use tokio::sync::{Semaphore, SemaphorePermit};

// A cancelled task can leave one blocking decoder running. Keep its permit on
// that thread, and reserve a separate lane for the explicitly opened picture.
static TILES: Semaphore = Semaphore::const_new(1);
static VIEWER: Semaphore = Semaphore::const_new(1);
// All tiles together hold at most 12 MiB. A large tile that waits for room keeps
// everyone behind it waiting, so small tiles also have a few bytes of their own.
static TILE_BYTES: Semaphore = Semaphore::const_new(12 * 1024 * 1024 - SMALL_TILE_BYTES);
static SMALL_TILES: Semaphore = Semaphore::const_new(SMALL_TILE_BYTES);
const SMALL_TILE_BYTES: usize = 192 * 1024;
// The largest thumbnail that `read` returns for each kind of tile.
const DRAFT_SIDE: u32 = 112;
const DETAIL_SIDE: u32 = 32;
/// A tile in the queue is 32 points wide.
const QUEUE_SIDE: u32 = 64;
const MESSAGE_SIZE: (u32, u32) = (448, 288);
const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_PIXELS: u64 = 4_000_000;
const FRAME_BYTES: usize = 32 * 1024 * 1024;

pub(super) enum Request {
    Viewer(Target),
    Message(Target),
    Detail(Target),
    Queued(Target),
    Editing(Target),
    Draft { session: Option<String>, id: String },
}

impl Request {
    /// The most decoded bytes a tile can hold. The viewer has no such budget.
    fn tile_bytes(&self) -> Option<u32> {
        let (width, height) = match self {
            Self::Viewer(_) => return None,
            Self::Message(_) => MESSAGE_SIZE,
            Self::Detail(_) => (DETAIL_SIDE, DETAIL_SIDE),
            Self::Queued(_) => (QUEUE_SIDE, QUEUE_SIDE),
            Self::Editing(_) | Self::Draft { .. } => (DRAFT_SIDE, DRAFT_SIDE),
        };
        Some(width * height * 4)
    }
}

pub(super) enum Content {
    Loading,
    Picture(Arc<RenderImage>, bool),
    Text(SharedString),
    Empty,
    Failed,
}

pub(super) struct Sample {
    pub content: Content,
    pub playback: Option<Entity<Playback>>,
    load: Option<Task<()>>,
    _cleanup: Subscription,
    _visibility: Subscription,
    bytes: Option<SemaphorePermit<'static>>,
}

impl Sample {
    pub fn empty(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let cleanup = cx.on_release(|sample, cx| sample.clear(cx));
        let visibility = cx.observe_window_visibility(window, |sample, visibility, _, cx| {
            if visibility != WindowVisibility::Visible {
                sample.clear(cx);
                cx.notify();
            }
        });
        Self {
            content: Content::Empty,
            playback: None,
            load: None,
            _cleanup: cleanup,
            _visibility: visibility,
            bytes: None,
        }
    }

    pub fn mounted(&self) -> bool {
        self.load.is_some()
    }

    pub fn mount(
        &mut self,
        engine: LocalWorkspace,
        request: Request,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let budget = request.tile_bytes();
        self.load(budget, move || read(engine, request), window, cx);
    }

    fn load(
        &mut self,
        budget: Option<u32>,
        read: impl FnOnce() -> Option<Content> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.mounted() {
            return;
        }
        let tile = budget.is_some();
        self.content = Content::Loading;
        self.load = Some(cx.spawn_in(window, async move |this, cx| {
            if tile {
                cx.background_executor()
                    .timer(Duration::from_millis(90))
                    .await;
            }
            // Wait for room before decoding. A tile that found none afterwards
            // would drop its pixels and stay blank. Clearing it ends the wait.
            let mut room = None;
            if let Some(most) = budget {
                room = reserve(most).await;
                if room.is_none() {
                    return;
                }
            }
            let lane = if tile { &TILES } else { &VIEWER };
            let Ok(permit) = lane.acquire().await else {
                return;
            };
            let result = tokio::task::spawn_blocking(move || {
                let _permit = permit;
                read()
            })
            .await
            .ok()
            .flatten()
            .unwrap_or(Content::Failed);
            let _ = this.update_in(cx, |sample, w, cx| {
                if w.visibility() != WindowVisibility::Visible {
                    return;
                }
                if let Content::Picture(image, _) = &result {
                    // Keep what the picture takes and return the rest.
                    let used = image.as_bytes(0).map_or(0, <[u8]>::len);
                    sample.bytes = room.as_mut().and_then(|room| room.split(used));
                    if image.frame_count() > 1 {
                        sample.playback = Some(cx.new(|_| Playback::new(image.clone())));
                    }
                }
                sample.content = result;
                cx.notify();
            });
        }));
    }

    pub fn clear(&mut self, cx: &mut App) {
        self.load = None;
        self.playback = None;
        if let Content::Picture(image, _) = std::mem::replace(&mut self.content, Content::Empty) {
            cx.drop_image(image, None);
        }
        self.bytes = None;
    }
}

async fn reserve(most: u32) -> Option<SemaphorePermit<'static>> {
    let shared = TILE_BYTES.acquire_many(most);
    if most > DRAFT_SIDE * DRAFT_SIDE * 4 {
        return shared.await.ok();
    }
    tokio::select! {
        biased;
        room = shared => room.ok(),
        room = SMALL_TILES.acquire_many(most) => room.ok(),
    }
}

fn read(engine: LocalWorkspace, request: Request) -> Option<Content> {
    let tile = !matches!(request, Request::Viewer(_));
    let square = match request {
        Request::Editing(_) | Request::Draft { .. } => Some(DRAFT_SIDE),
        Request::Queued(_) => Some(QUEUE_SIDE),
        _ => None,
    };
    let compact = matches!(request, Request::Detail(_));
    let (file, saved) = match request {
        Request::Draft { session, id } => {
            // Restored drafts may have only a label. Never guess a file type from
            // that label or read a non-image body just to render its chip.
            let file = engine
                .draft_attachment_metadata(session.as_deref(), &id)
                .ok()?;
            if file.id != id || file.kind != Kind::Image || file.size_bytes as usize > MAX_BYTES {
                return None;
            }
            let saved = engine.read_draft_attachment(session.as_deref(), &id).ok()?;
            (file, saved)
        }
        Request::Viewer(target)
        | Request::Message(target)
        | Request::Detail(target)
        | Request::Editing(target)
        | Request::Queued(target) => {
            let file = target.file;
            if (tile && file.kind != Kind::Image)
                || (file.kind == Kind::Image && file.size_bytes as usize > MAX_BYTES)
            {
                return None;
            }
            let session = target.session.as_str();
            let saved = match target.place {
                Place::Message => engine.read_message_attachment(session, &target.item, &file.id),
                Place::Queue => engine.read_queued_attachment(session, &target.item, &file.id),
                Place::Draft => {
                    engine.read_draft_attachment((!session.is_empty()).then_some(session), &file.id)
                }
            }
            .ok()?;
            (file, saved)
        }
    };
    if saved.attachment != file {
        return None;
    }
    if file.kind != Kind::Image {
        return Some(
            match saved
                .text_preview
                .filter(|s| !s.is_empty() && s.len() <= 128 * 1024)
            {
                Some(text) => Content::Text(text.into()),
                None => Content::Empty,
            },
        );
    }
    let len = file.size_bytes as usize;
    if saved.data_base64.len() != len.div_ceil(3) * 4 {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(saved.data_base64)
        .ok()?;
    if bytes.len() != len {
        return None;
    }
    let format = match file.mime_type.as_str() {
        "image/jpeg" => ImageFormat::Jpeg,
        "image/png" => ImageFormat::Png,
        "image/webp" => ImageFormat::WebP,
        "image/gif" => ImageFormat::Gif,
        _ => return None,
    };
    if image::guess_format(&bytes).ok()? != format {
        return None;
    }
    let cursor = Cursor::new(bytes.as_slice());
    let (width, height) = ImageReader::with_format(cursor.clone(), format)
        .into_dimensions()
        .ok()?;
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 || pixels > MAX_PIXELS || width.max(height) > 2000 {
        return None;
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2000);
    limits.max_image_height = Some(2000);
    limits.max_alloc = Some(64 * 1024 * 1024);
    if !tile {
        let animation = match format {
            ImageFormat::Gif => {
                let mut gif = image::codecs::gif::GifDecoder::new(cursor.clone()).ok()?;
                gif.set_limits(limits.clone()).ok()?;
                Some(gif.into_frames())
            }
            ImageFormat::WebP => {
                let mut webp = image::codecs::webp::WebPDecoder::new(cursor.clone()).ok()?;
                webp.set_limits(limits.clone()).ok()?;
                webp.has_animation().then(|| webp.into_frames())
            }
            ImageFormat::Png => {
                let png =
                    image::codecs::png::PngDecoder::with_limits(cursor.clone(), limits.clone())
                        .ok()?;
                if png.is_apng().ok()? {
                    Some(png.apng().ok()?.into_frames())
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some(animation) = animation {
            let mut frames = Vec::new();
            let max = (FRAME_BYTES / (pixels as usize * 4)).min(120);
            let mut still = false;
            for frame in animation {
                if frames.len() >= max {
                    frames.truncate(1);
                    still = true;
                    break;
                }
                let frame = frame.ok()?;
                if frame.buffer().dimensions() != (width, height) {
                    return None;
                }
                let delay = Duration::from(frame.delay()).max(Duration::from_millis(20));
                frames.push(Frame::from_parts(
                    bgra(frame.into_buffer()),
                    0,
                    0,
                    image::Delay::from_saturating_duration(delay),
                ));
            }
            if frames.is_empty() {
                return None;
            }
            return Some(Content::Picture(Arc::new(RenderImage::new(frames)), still));
        }
    }
    let mut reader = ImageReader::with_format(cursor, format);
    reader.limits(limits);
    let mut picture = reader.decode().ok()?;
    if let Some(most) = square {
        let side = width.min(height);
        picture = picture.crop_imm((width - side) / 2, (height - side) / 2, side, side);
        if side > most {
            picture = picture.thumbnail(most, most);
        }
    } else if compact && width.max(height) > DETAIL_SIDE {
        picture = picture.thumbnail(DETAIL_SIDE, DETAIL_SIDE);
    } else if tile && (width > MESSAGE_SIZE.0 || height > MESSAGE_SIZE.1) {
        picture = picture.thumbnail(MESSAGE_SIZE.0, MESSAGE_SIZE.1);
    }
    let frame = Frame::new(bgra(picture.into_rgba8()));
    Some(Content::Picture(
        Arc::new(RenderImage::new(vec![frame])),
        false,
    ))
}

fn bgra(mut pixels: image::RgbaImage) -> image::RgbaImage {
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    pixels
}

#[cfg(all(test, feature = "driver"))]
mod tests {
    use super::*;
    // `gpui::test` expands to this one, not to the glob import of itself.
    use ::core::prelude::v1::test;
    use gpui::{TestAppContext, VisualTestContext};

    fn wait_for(cx: &mut VisualTestContext, done: impl Fn(&mut VisualTestContext) -> bool) -> bool {
        for _ in 0..200 {
            cx.executor().advance_clock(Duration::from_millis(100));
            cx.run_until_parked();
            if done(cx) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    #[gpui::test]
    fn a_waiting_tile_appears_later_and_does_not_block_small_ones(cx: &mut TestAppContext) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        // The worker's answer arrives from another thread.
        cx.executor().allow_parking();
        let cx = cx.add_empty_window();
        let picture = || {
            let pixels = image::RgbaImage::new(DRAFT_SIDE, DRAFT_SIDE / 2);
            let image = RenderImage::new(vec![Frame::new(pixels)]);
            Some(Content::Picture(Arc::new(image), false))
        };
        let tile = |most, cx: &mut VisualTestContext| {
            cx.update(|w, cx| {
                cx.new(|cx| {
                    let mut sample = Sample::empty(w, cx);
                    sample.load(Some(most), picture, w, cx);
                    sample
                })
            })
        };
        // Less is free than a message tile can need, as next to 24 others.
        let all = TILE_BYTES.available_permits();
        let shown = TILE_BYTES.try_acquire_many(all as u32 - 1024).unwrap();
        let message = tile(MESSAGE_SIZE.0 * MESSAGE_SIZE.1 * 4, cx);
        let loaded = |sample: &Entity<Sample>, cx: &mut VisualTestContext| {
            sample.read_with(cx, |s, _| matches!(s.content, Content::Picture(..)))
        };
        for _ in 0..5 {
            cx.executor().advance_clock(Duration::from_millis(100));
            cx.run_until_parked();
        }
        let draft = tile(DRAFT_SIDE * DRAFT_SIDE * 4, cx);
        assert!(wait_for(cx, |cx| loaded(&draft, cx)));
        assert!(message.read_with(cx, |s, _| matches!(s.content, Content::Loading)));
        drop(shown);
        assert!(wait_for(cx, |cx| loaded(&message, cx)));
        // Only what a picture takes stays reserved, until the tile goes.
        let used = (DRAFT_SIDE * (DRAFT_SIDE / 2) * 4) as usize;
        assert_eq!(TILE_BYTES.available_permits(), all - used);
        assert_eq!(SMALL_TILES.available_permits(), SMALL_TILE_BYTES - used);
        for sample in [message, draft] {
            sample.update(cx, |sample, cx| sample.clear(cx));
        }
        assert_eq!(TILE_BYTES.available_permits(), all);
        assert_eq!(SMALL_TILES.available_permits(), SMALL_TILE_BYTES);
    }
}
