//! Saved messages use the engine's immutable attachment identity. Neither the
//! filename nor text supplied by the attachment is a local path or an instruction.
use super::*;
use base64::Engine as _;
use bytebite_code_native_client::workspace_access::LocalWorkspace;
use image::{AnimationDecoder, Frame, ImageDecoder, ImageFormat, ImageReader};
use std::io::Cursor;
use tokio::sync::Semaphore;

// A cancelled task can leave one blocking decoder running. Keep its permit on
// that thread, and reserve a separate lane for the explicitly opened picture.
static TILES: Semaphore = Semaphore::const_new(1);
static VIEWER: Semaphore = Semaphore::const_new(1);
static TILE_BYTES: Semaphore = Semaphore::const_new(12 * 1024 * 1024);
const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_PIXELS: u64 = 4_000_000;
const FRAME_BYTES: usize = 32 * 1024 * 1024;

pub(super) enum Request {
    Viewer(Target),
    Message(Target),
    Detail(Target),
    Draft { session: Option<String>, id: String },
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
    load: Option<Task<()>>,
    _cleanup: Subscription,
    _visibility: Subscription,
    bytes: Option<tokio::sync::SemaphorePermit<'static>>,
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
        if self.mounted() {
            return;
        }
        let tile = !matches!(request, Request::Viewer(_));
        self.content = Content::Loading;
        self.load = Some(cx.spawn_in(window, async move |this, cx| {
            if tile {
                cx.background_executor()
                    .timer(Duration::from_millis(90))
                    .await;
            }
            let lane = if tile { &TILES } else { &VIEWER };
            let Ok(permit) = lane.acquire().await else {
                return;
            };
            let result = tokio::task::spawn_blocking(move || {
                let _permit = permit;
                read(engine, request)
            })
            .await
            .ok()
            .flatten()
            .unwrap_or(Content::Failed);
            let _ = this.update_in(cx, |sample, w, cx| {
                if w.visibility() != WindowVisibility::Visible {
                    return;
                }
                if tile && let Content::Picture(image, _) = &result {
                    let Some(bytes) = image.as_bytes(0) else {
                        return;
                    };
                    let Ok(permit) = TILE_BYTES.try_acquire_many(bytes.len() as u32) else {
                        return;
                    };
                    sample.bytes = Some(permit);
                }
                sample.content = result;
                cx.notify();
            });
        }));
    }

    pub fn clear(&mut self, cx: &mut App) {
        self.load = None;
        if let Content::Picture(image, _) = std::mem::replace(&mut self.content, Content::Empty) {
            cx.drop_image(image, None);
        }
        self.bytes = None;
    }
}

fn read(engine: LocalWorkspace, request: Request) -> Option<Content> {
    let tile = !matches!(request, Request::Viewer(_));
    let draft = matches!(request, Request::Draft { .. });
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
        Request::Viewer(target) | Request::Message(target) | Request::Detail(target) => {
            let file = target.file;
            if (tile && file.kind != Kind::Image)
                || (file.kind == Kind::Image && file.size_bytes as usize > MAX_BYTES)
            {
                return None;
            }
            let saved = engine
                .read_message_attachment(&target.session, &target.item, &file.id)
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
    if draft {
        let side = width.min(height);
        picture = picture.crop_imm((width - side) / 2, (height - side) / 2, side, side);
        if side > 112 {
            picture = picture.thumbnail(112, 112);
        }
    } else if compact && width.max(height) > 32 {
        picture = picture.thumbnail(32, 32);
    } else if tile && (width > 448 || height > 288) {
        picture = picture.thumbnail(448, 288);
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
