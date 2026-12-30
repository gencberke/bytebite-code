//! A Windows preview is a child HWND. GPUI does not yet composite NativeView
//! on Windows, so keep the full page laid out and crop the window region.
//! The conversation calls hide() when a menu or another surface covers it.

mod isolation;
mod profile;
mod protocol;

use gpui::{AnyElement, AsyncWindowContext, Bounds, IntoElement, Pixels, Styled, canvas};
use protocol::{Gate, Navigation};
use raw_window_handle::{HasWindowHandle, RawWindowHandle, WindowHandle};
use std::{
    cell::Cell,
    rc::Rc,
    sync::{Arc, Mutex},
};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2DevToolsProtocolEventReceiver;
use windows::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject, SetWindowRgn};
use wry::{
    NewWindowResponse, PermissionResponse, WebContext, WebView, WebViewBuilder,
    WebViewBuilderExtWindows, WebViewExtWindows,
    dpi::{PhysicalPosition, PhysicalSize},
};

type SharedGate = Arc<Mutex<Gate>>;
const UNAVAILABLE: &str = "WebView2 could not isolate this page.";

pub(crate) struct PageHost {
    child: Rc<Child>,
    _targets: ICoreWebView2DevToolsProtocolEventReceiver,
    _context: WebContext,
    // Drop last, after Wry closes the child and releases the context.
    _profile: profile::Profile,
}

struct Child {
    view: Rc<WebView>,
    gate: SharedGate,
    placement: Cell<Option<Placement>>,
}

impl PageHost {
    /// Called only after the Windows message loop has returned.
    pub(crate) fn finish_cleanup() {
        // Allow for file removal and scheduling beyond the 3s browser
        // wait and 890ms of retry delays. All cards share one deadline.
        if !profile::wait_for_cleanup(std::time::Duration::from_secs(5)) {
            eprintln!("Could not finish a closing card profile before exit.");
        }
    }

    pub(crate) fn open(
        cx: &mut AsyncWindowContext,
        failure: Option<async_channel::Sender<()>>,
        on_escape: impl Fn() + 'static,
    ) -> Result<Self, String> {
        let gate = Arc::new(Mutex::new(Gate::new(failure)));
        let documents = gate.clone();
        let navigation = gate.clone();
        let (mut profile, directory) = profile::Profile::create().map_err(|_| UNAVAILABLE)?;
        let mut context = WebContext::new(Some(directory));
        // WebView2 initialization pumps Windows messages. A GPUI update or
        // draw must not hold App borrowed when those messages are dispatched.
        let raw = cx
            .update(|window, _| window.window_handle().map(|h| h.as_raw()))
            .map_err(|_| UNAVAILABLE)?
            .map_err(|_| UNAVAILABLE)?;
        let RawWindowHandle::Win32(_) = raw else {
            return Err(UNAVAILABLE.into());
        };
        // SAFETY: Wry reads the integer HWND immediately, on its owning UI
        // thread, before pumping messages. No pointer or GPUI reference escapes.
        let parent = unsafe { WindowHandle::borrow_raw(raw) };
        let view = WebViewBuilder::new_with_web_context(&mut context)
            .with_visible(false)
            .with_focused(false)
            .with_incognito(true)
            .with_devtools(false)
            .with_browser_extensions_enabled(false)
            .with_browser_accelerator_keys(false)
            .with_default_context_menus(false)
            .with_general_autofill_enabled(false)
            .with_autoplay(false)
            .with_permission_handler(|_| PermissionResponse::Deny)
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_download_started_handler(|_, _| false)
            .with_initialization_script_for_main_only(protocol::KEYS, false)
            .with_custom_protocol(protocol::SCHEME.into(), move |_, request| {
                documents.lock().expect("page protocol").respond(request)
            })
            .with_navigation_handler(move |url| {
                let action = navigation.lock().expect("page navigation").top(&url);
                match action {
                    Navigation::Allow => true,
                    Navigation::Cancel => false,
                    Navigation::Escape => {
                        on_escape();
                        false
                    }
                }
            })
            .build_as_child(&parent)
            .map_err(|_| UNAVAILABLE)?;
        profile.observe(&view);
        let view = Rc::new(view);
        let targets = isolation::install(&view, gate.clone()).map_err(|_| UNAVAILABLE)?;
        Ok(Self {
            child: Rc::new(Child {
                view,
                gate,
                placement: Cell::new(None),
            }),
            _targets: targets,
            _context: context,
            _profile: profile,
        })
    }

    pub(crate) fn isolated(&self) -> Result<bool, String> {
        self.child.gate.lock().expect("page isolation").isolated()
    }

    pub(crate) fn watch_video(&mut self, playback: bytebite_code_native::media::VideoPlayback) {
        self.child.gate.lock().expect("preview video").video = Some(playback);
    }

    pub(crate) fn focus_video(&self) {
        let _ = self.child.view.focus();
        let _ = self.child.view.evaluate_script(
            "document.querySelector('iframe')?.contentWindow?.postMessage('focus-video','*')",
        );
    }

    pub(crate) fn focus_parent(&self) {
        let _ = self.child.view.focus_parent();
    }

    pub(crate) fn pause_video(&self) {
        let _ = self.child.view.evaluate_script(
            "document.querySelector('iframe')?.contentWindow?.postMessage('pause-video','*')",
        );
    }

    pub(crate) fn show(&mut self, page: String) -> Result<(), String> {
        let video = self
            .child
            .gate
            .lock()
            .expect("preview video")
            .video
            .is_some();
        self.child
            .gate
            .lock()
            .expect("page isolation")
            .offer(page)?;
        // This fixed script addresses only the trusted top document. Workspace
        // bytes are never interpolated into script or a URL.
        self.child
            .view
            .evaluate_script(if video {
                "showPage(true)"
            } else {
                "showPage(false)"
            })
            .map_err(|_| UNAVAILABLE.into())
    }

    pub(crate) fn loaded(&self) -> Result<bool, String> {
        self.child.gate.lock().expect("page isolation").loaded()
    }

    pub(crate) fn hide(&self) {
        self.child.hide();
    }

    // Observe the platform child without retaining the host or page.
    #[cfg(feature = "acceptance")]
    pub(crate) fn observe_child(&self) -> Box<dyn Fn() -> Option<bool>> {
        use ::windows::Win32::UI::WindowsAndMessaging::{IsWindow, IsWindowVisible};
        let hwnd = self.child.view.hwnd();
        // SAFETY: these status queries accept a stale HWND. They run on the
        // owning UI thread, without creating another window after teardown.
        Box::new(move || unsafe {
            IsWindow(Some(hwnd))
                .as_bool()
                .then(|| IsWindowVisible(hwnd).as_bool())
        })
    }

    pub(crate) fn element(&self) -> AnyElement {
        let child = Rc::downgrade(&self.child);
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let Some(child) = child.upgrade() else { return };
                let clip = window.content_mask().bounds;
                let Some(placement) = Placement::new(bounds, clip, window.scale_factor()) else {
                    child.hide();
                    return;
                };
                if !child.place(placement) {
                    child.gate.lock().expect("page isolation").fail();
                    child.hide();
                }
            },
        )
        .size_full()
        .into_any_element()
    }
}

impl Drop for PageHost {
    fn drop(&mut self) {
        self.child.gate.lock().expect("page isolation").fail();
        // Canvas and controller callbacks have only weak references. Dropping
        // the Wry child closes its controller and destroys its HWND.
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Placement {
    position: [i32; 2],
    size: [u32; 2],
    clip: [i32; 4],
}

impl Placement {
    fn new(bounds: Bounds<Pixels>, mask: Bounds<Pixels>, scale: f32) -> Option<Self> {
        let visible = bounds.intersect(&mask);
        if visible.is_empty() {
            return None;
        }
        let scaled = |p: Pixels| f32::from(p) * scale;
        let x = scaled(bounds.left()).floor() as i32;
        let y = scaled(bounds.top()).floor() as i32;
        let width = scaled(bounds.size.width).ceil() as u32;
        let height = scaled(bounds.size.height).ceil() as u32;
        let left_clip = scaled(visible.left()).ceil() as i32 - x;
        let top_clip = scaled(visible.top()).ceil() as i32 - y;
        let right_clip = scaled(visible.right()).floor() as i32 - x;
        let bottom_clip = scaled(visible.bottom()).floor() as i32 - y;
        if right_clip <= left_clip || bottom_clip <= top_clip {
            return None;
        }
        Some(Self {
            position: [x, y],
            size: [width, height],
            clip: [left_clip, top_clip, right_clip, bottom_clip],
        })
    }
}

impl Child {
    fn hide(&self) {
        if self.placement.take().is_some() {
            let _ = self.view.set_visible(false);
        }
    }

    fn place(&self, place: Placement) -> bool {
        let previous = self.placement.get();
        if previous == Some(place) {
            return true;
        }
        let [left, top, right, bottom] = place.clip;
        let [x, y] = place.position;
        let [width, height] = place.size;
        // SAFETY: the Wry child owns this HWND on this thread. SetWindowRgn
        // takes ownership on success only. The content itself is never resized
        // to the clip, so scrolling does not change the page's layout.
        unsafe {
            let region = CreateRectRgn(left, top, right, bottom);
            if region.is_invalid() {
                return false;
            }
            if SetWindowRgn(self.view.hwnd(), Some(region), true) == 0 {
                let _ = DeleteObject(region.into());
                return false;
            }
        }
        if self
            .view
            .set_bounds(wry::Rect {
                position: PhysicalPosition::new(x, y).into(),
                size: PhysicalSize::new(width, height).into(),
            })
            .is_err()
        {
            return false;
        }
        self.placement.set(Some(place));
        previous.is_some() || self.view.set_visible(true).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px, size};

    #[::core::prelude::v1::test]
    fn scrolling_clips_the_child_in_physical_pixels_without_reflow() {
        let card = Bounds::new(point(px(30.), px(-35.)), size(px(420.), px(300.)));
        let clip = Bounds::new(point(px(40.), px(5.)), size(px(400.), px(200.)));
        let place = Placement::new(card, clip, 1.5).unwrap();
        assert_eq!(place.position, [45, -53]);
        assert_eq!(place.size, [630, 450]);
        let moved = Bounds::new(point(px(30.), px(-34.)), card.size);
        assert_eq!(Placement::new(moved, clip, 1.5).unwrap().size, place.size);
        assert_eq!(place.clip, [15, 61, 615, 360]);
        let below = Bounds::new(point(px(30.), px(250.)), card.size);
        assert_eq!(Placement::new(below, clip, 1.5), None);
    }
}
