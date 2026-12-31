//! A mounted reply owns its passive raster and cancels its child when removed.
//! The stored Markdown remains the only source for drafts, copy and history.
mod diagram;
mod formula;
mod raster;
mod worker;

use crate::theme::Palette;
use gpui::{
    AnyElement, App, Context, ObjectFit, RenderImage, SharedString, StyledImage, Subscription,
    Task, Window, div, img, prelude::*, px, relative,
};
use gpui_component::{
    Sizable, WindowExt,
    button::{Button, ButtonVariants},
};
use gpui_kit_assets::IconName;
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

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Diagram => "Diagram",
            Self::Formula => "Formula",
        }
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
    copied: bool,
    _render: Task<()>,
    _cleanup: Subscription,
}

impl State {
    fn load(
        kind: Kind,
        source: String,
        dark: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let render = cx.spawn_in(window, async move |this, cx| {
            // Don't start a renderer while the row is only passing through.
            cx.background_executor()
                .timer(Duration::from_millis(80))
                .await;
            let draw = || worker::draw(kind, source.clone(), dark);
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
            copied: false,
            _render: render,
            _cleanup: cleanup,
        }
    }
}

pub(super) fn render(
    id: &str,
    language: super::fences::Kind,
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
    let mut hash = DefaultHasher::new();
    (kind, source, p.dark).hash(&mut hash);
    let key = format!("drawing/{id}/{}", hash.finish());
    let view = window.use_keyed_state(key, cx, |w, cx| {
        State::load(kind, source.into(), p.dark, w, cx)
    });
    let state = view.read(cx);
    let image = match &state.preview {
        Preview::Pending => return Preview::Pending,
        Preview::Unavailable => return Preview::Unavailable,
        Preview::Ready(image) => image,
    };
    let toggle = view.clone();
    let copy = view.clone();
    let source = SharedString::from(source.to_owned());
    let original = source.clone();
    let copy_label = if state.copied { "Copied" } else { "Copy code" };
    let toggle_label = if state.code {
        "Show preview"
    } else {
        "Show code"
    };
    let title = kind.label();
    let header = div()
        .flex()
        .items_center()
        .gap(px(4.))
        .text_color(p.muted)
        .text_size(px(p.ui_size - 2.))
        .child(div().flex_1().child(title))
        .child(
            Button::new("show-source")
                .xsmall()
                .ghost()
                .accessibility_label(toggle_label)
                .tooltip(toggle_label)
                .icon(if state.code {
                    IconName::Eye
                } else {
                    IconName::SquareCode
                })
                .on_click(move |_, _, cx| {
                    toggle.update(cx, |state, cx| {
                        state.code = !state.code;
                        cx.notify();
                    })
                }),
        )
        .child(
            Button::new("copy-source")
                .xsmall()
                .ghost()
                .accessibility_label(copy_label)
                .tooltip(copy_label)
                .icon(if state.copied {
                    IconName::Check
                } else {
                    IconName::Copy
                })
                .on_click(move |_, _, cx| {
                    crate::clipboard::write(original.to_string(), cx);
                    copy.update(cx, |state, cx| {
                        state.copied = true;
                        cx.notify();
                    });
                    let weak = copy.downgrade();
                    cx.spawn(async move |cx| {
                        cx.background_executor()
                            .timer(Duration::from_millis(1200))
                            .await;
                        _ = weak.update(cx, |state, cx| {
                            state.copied = false;
                            cx.notify();
                        });
                    })
                    .detach();
                }),
        );
    let mut card = div()
        .id(("illustration", view.entity_id()))
        .w_full()
        .min_w_0()
        .rounded(px(10.))
        .bg(p.code)
        .px(px(12.))
        .py(px(8.))
        .child(header);
    if state.code {
        card = card.child(
            div()
                .id("source")
                .overflow_x_scroll()
                .whitespace_nowrap()
                .font_family(gpui_base::Theme::global(cx).tokens.typography.mono.clone())
                .text_size(px(p.code_size))
                .line_height(relative(16. / 12.))
                .child(source),
        );
    } else {
        let data = image.pixels.clone();
        let (width, height) = (image.width, image.height);
        let keep = view.clone();
        let expand = move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
            let keep = keep.clone();
            let data = data.clone();
            window.open_dialog(cx, move |dialog, window, _| {
                let _mounted = &keep;
                let available = (window.viewport_size().width - px(32.)).max(px(120.));
                let size = available.min(px((width + 68.).max(480.)));
                let max_height = (window.viewport_size().height - px(148.)).max(px(96.));
                dialog.title(title).width(size).max_w(size).child(
                    div()
                        .id("expanded-image")
                        .overflow_scroll()
                        .max_h(max_height)
                        .child(
                            img(data.clone())
                                .w(px(width))
                                .h(px(height))
                                .object_fit(ObjectFit::Contain),
                        ),
                )
            });
        };
        card = card
            .child(
                div()
                    .id("image")
                    .w_full()
                    .cursor_pointer()
                    .aria_label(format!("Expand {title}"))
                    .flex()
                    .justify_center()
                    .on_click(expand.clone())
                    .child(
                        img(image.pixels.clone())
                            .w(px(width))
                            .max_w_full()
                            .h(px(height.min(384.)))
                            .object_fit(ObjectFit::Contain),
                    ),
            )
            .child(
                div().flex().justify_end().child(
                    Button::new("expand")
                        .xsmall()
                        .ghost()
                        .tooltip("Expand")
                        .accessibility_label("Expand")
                        .icon(IconName::Maximize2)
                        .on_click(expand),
                ),
            );
    }
    Preview::Ready(card.into_any_element())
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
