//! A mounted reply owns its passive raster and cancels its child when removed.
//! The stored Markdown remains the only source for drafts, copy and history.
mod diagram;
mod formula;
mod raster;
mod worker;

use super::figure::Figure;
use crate::theme::Palette;
use gpui::{
    AnyElement, App, Context, Entity, ObjectFit, RenderImage, Role, StyledImage, Subscription,
    Task, Window, div, img, prelude::*, px,
};
use gpui_component::WindowExt;
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize, Hash)]
enum Kind {
    Diagram,
    Formula,
}

/// What a drawing takes from the theme of the reply, as `#rrggbb`.
#[derive(Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq, Hash)]
struct Ink {
    dark: bool,
    /// Words in a diagram.
    strong: String,
    /// Lines, and a formula.
    text: String,
    faint: String,
    surface: String,
    raised: String,
}

impl Ink {
    fn new(p: Palette) -> Self {
        let hex = |color: gpui::Hsla| {
            let color = gpui::Rgba::from(p.background.opacity(1.).blend(color));
            let [r, g, b] = [color.r, color.g, color.b].map(|c| (c * 255.).round() as u8);
            format!("#{r:02x}{g:02x}{b:02x}")
        };
        Self {
            dark: p.dark,
            strong: hex(p.foreground),
            text: hex(p.foreground),
            faint: hex(p.chat_faint()),
            surface: hex(p.background),
            raised: hex(p.hover),
        }
    }

    #[cfg(test)]
    fn sample(dark: bool) -> Self {
        Self::new(Palette::new(dark, false))
    }
}

pub(super) fn serve() -> bool {
    worker::serve().is_some()
}

const RESIDENT_BYTES: usize = 32 * 1024 * 1024;
static RESIDENT: Budget = Budget::new(RESIDENT_BYTES);

/// Bytes of pixels that mounted drawings may hold together. A drawing that
/// waits reserves nothing, so a smaller one still takes the space it needs.
struct Budget {
    free: AtomicUsize,
    returned: tokio::sync::Notify,
}

struct Share {
    budget: &'static Budget,
    bytes: usize,
}

impl Budget {
    const fn new(bytes: usize) -> Self {
        Self {
            free: AtomicUsize::new(bytes),
            returned: tokio::sync::Notify::const_new(),
        }
    }

    fn take(&'static self, bytes: usize) -> Option<Share> {
        self.free
            .try_update(Ordering::AcqRel, Ordering::Acquire, |free| {
                free.checked_sub(bytes)
            })
            .ok()?;
        Some(Share {
            budget: self,
            bytes,
        })
    }

    async fn wait(&'static self, bytes: usize) -> Share {
        loop {
            // Listen before looking, so space returned in between is seen.
            let returned = self.returned.notified();
            if let Some(share) = self.take(bytes) {
                return share;
            }
            returned.await;
        }
    }
}

impl Drop for Share {
    fn drop(&mut self) {
        self.budget.free.fetch_add(self.bytes, Ordering::AcqRel);
        self.budget.returned.notify_waiters();
    }
}

struct Drawing {
    pixels: Arc<RenderImage>,
    width: f32,
    height: f32,
    _share: Share,
}
impl Drawing {
    /// A full budget is not a failed drawing. Wait for another one to leave
    /// without holding these pixels, then draw again.
    async fn load<F: Future<Output = Option<raster::Picture>>>(
        budget: &'static Budget,
        draw: impl Fn() -> F,
    ) -> Option<Self> {
        let raster = draw().await?;
        let bytes = raster.pixels.len();
        if let Some(share) = budget.take(bytes) {
            return Self::new(raster, share);
        }
        if bytes > RESIDENT_BYTES {
            return None;
        }
        drop(raster);
        let share = budget.wait(bytes).await;
        Self::new(draw().await?, share)
    }

    fn new(raster: raster::Picture, share: Share) -> Option<Self> {
        let rgba = image::RgbaImage::from_raw(raster.width, raster.height, raster.pixels)?;
        let data = RenderImage::new(vec![image::Frame::new(rgba)]);
        Some(Self {
            pixels: Arc::new(data),
            width: raster.width as f32 / 2.,
            height: raster.height as f32 / 2.,
            _share: share,
        })
    }
}

pub(super) enum Preview<T> {
    Pending,
    Ready(T),
    Unavailable,
}

struct State {
    preview: Preview<Drawing>,
    code: bool,
    _render: Task<()>,
    _cleanup: Subscription,
}

impl State {
    fn load(
        kind: Kind,
        source: String,
        ink: Ink,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let render = cx.spawn_in(window, async move |this, cx| {
            // Don't start a renderer while the row is only passing through.
            cx.background_executor()
                .timer(Duration::from_millis(80))
                .await;
            let draw = || worker::draw(kind, source.clone(), ink.clone());
            let picture = Drawing::load(&RESIDENT, draw).await;
            _ = this.update_in(cx, |state, _, cx| {
                state.preview = picture.map_or(Preview::Unavailable, Preview::Ready);
                cx.notify();
            });
        });
        let cleanup = cx.on_release(|state, cx| {
            if let Preview::Ready(picture) = std::mem::replace(&mut state.preview, Preview::Pending)
            {
                cx.drop_image(picture.pixels, None);
            }
        });
        Self {
            preview: Preview::Pending,
            code: false,
            _render: render,
            _cleanup: cleanup,
        }
    }
}

pub(super) fn render(
    id: &str,
    language: super::fences::Kind,
    name: &str,
    source: &str,
    p: Palette,
    window: &mut Window,
    cx: &mut App,
) -> Preview<AnyElement> {
    let kind = match language {
        super::fences::Kind::Diagram => Kind::Diagram,
        super::fences::Kind::Formula => Kind::Formula,
        _ => return Preview::Unavailable,
    };
    let ink = Ink::new(p);
    let mut hash = DefaultHasher::new();
    (kind, source, &ink).hash(&mut hash);
    let key = format!("drawing/{id}/{}", hash.finish());
    let view = window.use_keyed_state(key, cx, |w, cx| {
        State::load(kind, source.into(), ink, w, cx)
    });
    let state = view.read(cx);
    let image = match &state.preview {
        Preview::Pending => return Preview::Pending,
        Preview::Unavailable => return Preview::Unavailable,
        Preview::Ready(image) => image,
    };
    let data = image.pixels.clone();
    let (width, height) = (image.width, image.height);
    let figure = Figure {
        id,
        label: name.to_owned().into(),
        show: match kind {
            Kind::Diagram => "Show diagram",
            Kind::Formula => "Show formula",
        },
        showing_source: state.code,
        source: source.to_owned().into(),
    };
    let toggle = view.clone();
    let toggle = move |cx: &mut App| {
        toggle.update(cx, |state, cx| {
            state.code = !state.code;
            cx.notify();
        })
    };
    let card = figure.card(p, toggle, window, cx);
    if figure.showing_source {
        return Preview::Ready(card.child(figure.source(p, cx)).into_any_element());
    }
    let body = div().id("image").w_full().px(px(12.)).py(px(8.)).flex();
    let picture = img(data.clone())
        .w(px(width))
        .h(px(height))
        .object_fit(ObjectFit::Contain);
    let card = card.child(match kind {
        // A wide formula scrolls, as its source does.
        Kind::Formula => body
            .overflow_x_scroll()
            .child(picture.flex_shrink_0().mx_auto()),
        Kind::Diagram => {
            let keep = view.clone();
            #[cfg(feature = "driver")]
            let body = body.children(super::reply_target("expand-diagram", cx));
            body.justify_center()
                .cursor_default()
                .role(Role::Button)
                .aria_label("Expand diagram")
                .tab_index(0)
                .focus_visible(move |style| style.shadow(p.focus_ring()))
                // A selection in the enclosing reply would take focus back
                // from the dialog before it can handle Escape.
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    expand(keep.clone(), data.clone(), (width, height), window, cx)
                })
                .child(picture.max_w_full().h(px(height.min(384.))))
        }
    });
    Preview::Ready(card.into_any_element())
}

/// The whole drawing, at least as wide as the dialog.
fn expand(
    keep: Entity<State>,
    data: Arc<RenderImage>,
    (width, height): (f32, f32),
    window: &mut Window,
    cx: &mut App,
) {
    window.open_dialog(cx, move |dialog, window, _| {
        let _mounted = &keep;
        let size = (window.viewport_size().width - px(32.)).clamp(px(120.), px(896.));
        let scale = ((f32::from(size) - 68.) / width).max(1.);
        let max_height = (window.viewport_size().height - px(148.)).max(px(96.));
        dialog.width(size).max_w(size).child(
            div()
                .id("expanded-image")
                .role(Role::Image)
                .aria_label("Mermaid diagram")
                .overflow_scroll()
                .max_h(max_height)
                .child(
                    img(data.clone())
                        .w(px(width * scale))
                        .h(px(height * scale))
                        .object_fit(ObjectFit::Contain),
                ),
        )
    });
}

#[cfg(test)]
mod tests {
    use super::{Budget, Drawing, raster::Picture};
    use std::{
        future::Future,
        pin::pin,
        sync::atomic::Ordering,
        task::{Context, Poll, Waker},
    };

    async fn picture(width: u32) -> Option<Picture> {
        Some(Picture {
            width,
            height: 1,
            pixels: vec![0; width as usize * 4],
        })
    }

    #[test]
    fn a_full_budget_delays_a_large_drawing_and_not_a_small_one() {
        static BUDGET: Budget = Budget::new(16);
        let free = || BUDGET.free.load(Ordering::Relaxed);
        let mut cx = Context::from_waker(Waker::noop());
        let other = BUDGET.take(12).unwrap();
        let mut large = pin!(Drawing::load(&BUDGET, || picture(2)));
        assert!(large.as_mut().poll(&mut cx).is_pending());

        let Poll::Ready(Some(small)) = pin!(Drawing::load(&BUDGET, || picture(1))).poll(&mut cx)
        else {
            panic!("the waiting drawing took the space of a small one");
        };
        assert_eq!(free(), 0);
        drop(small);
        assert!(large.as_mut().poll(&mut cx).is_pending());

        drop(other);
        let Poll::Ready(Some(large)) = large.as_mut().poll(&mut cx) else {
            panic!("the drawing stayed unavailable");
        };
        assert_eq!(free(), 8);
        drop(large);
        assert_eq!(free(), 16);
    }
}
