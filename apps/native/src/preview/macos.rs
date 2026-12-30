use super::protocol::{Delivery, FRAME_KEYS, Navigation, SCHEME};
use block2::Block;
use gpui::{AnyElement, App, IntoElement, NativeView, Window};
use objc2::{
    MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject, ProtocolObject},
    sel,
};
use objc2_app_kit::{NSAutoresizingMaskOptions, NSView};
use objc2_foundation::{MainThreadMarker, NSArray, NSObjectProtocol, NSString, NSURL};
use objc2_web_kit::{
    WKFrameInfo, WKMediaCaptureType, WKOpenPanelParameters, WKPermissionDecision, WKSecurityOrigin,
    WKUIDelegate, WKWebView, WKWebViewConfiguration, WKWebsiteDataStore,
};
use raw_window_handle::{
    AppKitWindowHandle, HandleError, HasWindowHandle, RawWindowHandle, WindowHandle,
};
use std::ptr::NonNull;
use std::sync::{Arc, Mutex};
use wry::{
    WebView, WebViewBuilder, WebViewBuilderExtDarwin, WebViewBuilderExtMacos, WebViewExtMacOS,
};

const UNAVAILABLE: &str = "WebKit could not isolate this page.";

// Wry's default delegate opens a native file chooser. Replace it before the
// first navigation. No new-window, prompt or other presentation delegate.
define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    struct ByteBitePreviewDelegate;
    unsafe impl NSObjectProtocol for ByteBitePreviewDelegate {}
    unsafe impl WKUIDelegate for ByteBitePreviewDelegate {
        #[unsafe(method(webView:runOpenPanelWithParameters:initiatedByFrame:completionHandler:))]
        fn cancel_upload(
            &self,
            _view: &WKWebView,
            _parameters: &WKOpenPanelParameters,
            _frame: &WKFrameInfo,
            complete: &Block<dyn Fn(*mut NSArray<NSURL>)>,
        ) {
            complete.call((std::ptr::null_mut(),));
        }

        #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
        fn deny_capture(
            &self,
            _view: &WKWebView,
            _origin: &WKSecurityOrigin,
            _frame: &WKFrameInfo,
            _kind: WKMediaCaptureType,
            complete: &Block<dyn Fn(WKPermissionDecision)>,
        ) {
            complete.call((WKPermissionDecision::Deny,));
        }

        #[unsafe(method(webView:requestDeviceOrientationAndMotionPermissionForOrigin:initiatedByFrame:decisionHandler:))]
        fn deny_motion(
            &self,
            _view: &WKWebView,
            _origin: &WKSecurityOrigin,
            _frame: &WKFrameInfo,
            complete: &Block<dyn Fn(WKPermissionDecision)>,
        ) {
            complete.call((WKPermissionDecision::Deny,));
        }
    }
);

fn offline_configuration(
    mtm: MainThreadMarker,
) -> Result<Retained<WKWebViewConfiguration>, String> {
    // SAFETY: this is a fresh configuration on the AppKit thread. In
    // WKWebViewConfigurationPrivate.h an empty set denies every network host.
    unsafe {
        let config = WKWebViewConfiguration::new(mtm);
        if !config.respondsToSelector(sel!(_setAllowedNetworkHosts:)) {
            return Err(UNAVAILABLE.into());
        }
        let empty: Retained<AnyObject> = msg_send![objc2::class!(NSSet), set];
        let _: () = msg_send![&*config, _setAllowedNetworkHosts: &*empty];
        config.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
        Ok(config)
    }
}

fn seal(view: &WKWebView) -> bool {
    // SAFETY: the empty, live child is main-thread confined. Check the actual
    // configuration copied by WebKit, including private WKPreferences selectors
    // used by the desktop preview. CSP alone cannot exclude speculative loads.
    unsafe {
        let config = view.configuration();
        if config.websiteDataStore().isPersistent()
            || !config.respondsToSelector(sel!(_allowedNetworkHosts))
        {
            return false;
        }
        let hosts: Option<Retained<AnyObject>> = msg_send![&*config, _allowedNetworkHosts];
        let Some(hosts) = hosts else { return false };
        let count: usize = msg_send![&*hosts, count];
        if count != 0 {
            return false;
        }
        let prefs = config.preferences();
        let class = prefs.class();
        let list: bool = msg_send![class, respondsToSelector: sel!(_features)];
        if !list
            || ![
                sel!(_setPeerConnectionEnabled:),
                sel!(_peerConnectionEnabled),
                sel!(_setDNSPrefetchingEnabled:),
                sel!(_dnsPrefetchingEnabled),
                sel!(_setEnabled:forFeature:),
                sel!(_isEnabledForFeature:),
                sel!(setElementFullscreenEnabled:),
                sel!(isElementFullscreenEnabled),
            ]
            .into_iter()
            .all(|selector| prefs.respondsToSelector(selector))
        {
            return false;
        }
        prefs.setElementFullscreenEnabled(false);
        let _: () = msg_send![&*prefs, _setPeerConnectionEnabled: false];
        let _: () = msg_send![&*prefs, _setDNSPrefetchingEnabled: false];
        let features: Retained<NSArray<AnyObject>> = msg_send![class, _features];
        let preconnect = features.iter().find(|feature| {
            let available: bool = msg_send![&**feature, respondsToSelector: sel!(key)];
            if !available {
                return false;
            }
            let key: Retained<NSString> = msg_send![&**feature, key];
            key.to_string() == "LinkPreconnect"
        });
        let Some(preconnect) = preconnect else {
            return false;
        };
        let _: () = msg_send![&*prefs, _setEnabled: false, forFeature: &*preconnect];
        let hints: bool = msg_send![&*prefs, _isEnabledForFeature: &*preconnect];
        let peers: bool = msg_send![&*prefs, _peerConnectionEnabled];
        let lookups: bool = msg_send![&*prefs, _dnsPrefetchingEnabled];
        !hints && !peers && !lookups && !prefs.isElementFullscreenEnabled()
    }
}

// GPUI owns the container's placement, clipping, input and z-order. Its
// element may survive one more frame after Wry has removed the child.
struct Container(Retained<NSView>);

impl HasWindowHandle for Container {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let handle = AppKitWindowHandle::new(NonNull::from(&*self.0).cast());
        // SAFETY: this borrow keeps the NSView alive on the main thread.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::AppKit(handle)) })
    }
}

pub(crate) struct PageHost {
    view: WebView,
    // WebKit holds the UI delegate weakly.
    _delegate: Retained<ByteBitePreviewDelegate>,
    element: NativeView,
    delivery: Arc<Mutex<Delivery>>,
}

impl PageHost {
    pub(crate) fn new(
        window: &mut Window,
        cx: &mut App,
        failure: Option<async_channel::Sender<()>>,
        on_escape: impl Fn() + 'static,
    ) -> Result<Self, String> {
        let delivery = Arc::new(Mutex::new(Delivery::new(failure)));
        Self::build(window, cx, delivery.clone(), on_escape).inspect_err(|_| {
            delivery.lock().expect("preview construction").fail();
        })
    }

    fn build(
        window: &mut Window,
        cx: &mut App,
        delivery: Arc<Mutex<Delivery>>,
        on_escape: impl Fn() + 'static,
    ) -> Result<Self, String> {
        let mtm = MainThreadMarker::new().ok_or(UNAVAILABLE)?;
        let container = Container(NSView::new(mtm));
        // SAFETY: this fresh main-thread NSView has no superview. GPUI retains
        // it before passing it to Wry as the parent of the actual child.
        let element = unsafe { NativeView::new(NonNull::from(&*container.0).cast(), window, cx) }
            .map_err(|_| UNAVAILABLE)?;
        if container.0.window().is_none() {
            return Err(UNAVAILABLE.into());
        }
        let shell = delivery
            .lock()
            .expect("preview shell")
            .shell_url()
            .to_owned();
        let documents = delivery.clone();
        let navigation = delivery.clone();
        let process = delivery.clone();
        let view = WebViewBuilder::new()
            .with_webview_configuration(offline_configuration(mtm)?)
            .with_visible(false)
            .with_focused(false)
            .with_devtools(false)
            .with_allow_link_preview(false)
            .with_back_forward_navigation_gestures(false)
            .with_autoplay(false)
            .with_drag_drop_handler(|_| true)
            .with_initialization_script_for_main_only(FRAME_KEYS, false)
            .with_custom_protocol(SCHEME.into(), move |_, request| {
                documents.lock().expect("preview delivery").respond(request)
            })
            .with_navigation_handler(move |url| {
                let action = navigation
                    .lock()
                    .expect("preview navigation")
                    .navigate(&url);
                match action {
                    Navigation::Allow => true,
                    Navigation::Cancel => false,
                    Navigation::Escape => {
                        on_escape();
                        false
                    }
                }
            })
            .with_on_web_content_process_terminate_handler(move || {
                process.lock().expect("preview process").fail();
            })
            .build_as_child(&container)
            .map_err(|_| UNAVAILABLE)?;
        let child = view.webview();
        if !seal(&child) {
            return Err(UNAVAILABLE.into());
        }
        // SAFETY: the NSObject delegate has no ivars and implements WKUIDelegate.
        // It stays alive until the child is removed and dropped.
        let delegate: Retained<ByteBitePreviewDelegate> =
            unsafe { msg_send![ByteBitePreviewDelegate::alloc(mtm), init] };
        unsafe { child.setUIDelegate(Some(ProtocolObject::from_ref(&*delegate))) };
        child.unregisterDraggedTypes();

        // Wry starts a child at 200×200 regardless of its parent. Match the
        // container before switching to flexible width and height.
        child.setFrame(container.0.bounds());
        child.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewHeightSizable
                | NSAutoresizingMaskOptions::ViewWidthSizable,
        );
        // Only trusted in-memory documents can be requested at this point.
        // Do not hold a gate lock across a reentrant WebKit call.
        view.load_url(&shell).map_err(|_| UNAVAILABLE)?;
        Ok(Self {
            view,
            _delegate: delegate,
            element,
            delivery,
        })
    }

    pub(crate) fn isolated(&self) -> Result<bool, String> {
        self.delivery.lock().expect("preview isolation").isolated()
    }

    pub(crate) fn watch_video(&mut self, playback: bytebite_code_native::media::VideoPlayback) {
        self.delivery.lock().expect("preview video").video = Some(playback);
    }

    pub(crate) fn focus_video(&self) {
        let _ = self.view.focus();
        let _ = self.view.evaluate_script(
            "document.querySelector('iframe')?.contentWindow?.postMessage('focus-video','*')",
        );
    }

    pub(crate) fn focus_parent(&self) {
        let _ = self.view.focus_parent();
    }

    pub(crate) fn pause_video(&self) {
        let _ = self.view.evaluate_script(
            "document.querySelector('iframe')?.contentWindow?.postMessage('pause-video','*')",
        );
    }

    pub(crate) fn show(&mut self, page: String) -> Result<(), String> {
        let video = self.delivery.lock().expect("preview video").video.is_some();
        self.delivery
            .lock()
            .expect("preview delivery")
            .offer(page)?;
        // The verified shell is already committed. Only it sees this fixed
        // call; workspace bytes travel solely in the one-shot frame response.
        let delivery = self.delivery.clone();
        self.view
            .evaluate_script_with_callback(
                if video {
                    "showPage(true)"
                } else {
                    "showPage(false)"
                },
                move |result| {
                    if result != "true" {
                        delivery.lock().expect("preview activation").fail();
                    }
                },
            )
            .and_then(|()| self.view.set_visible(true))
            .map_err(|_| {
                self.delivery.lock().expect("preview presentation").fail();
                UNAVAILABLE.to_owned()
            })
    }

    pub(crate) fn loaded(&self) -> Result<bool, String> {
        self.delivery.lock().expect("preview delivery").loaded()
    }

    // Observe the platform child without retaining the host or page.
    #[cfg(feature = "acceptance")]
    pub(crate) fn observe_child(&self) -> Box<dyn Fn() -> Option<bool>> {
        let weak = objc2::rc::Weak::from_retained(&self.view.webview());
        let initial = std::cell::Cell::new(None);
        Box::new(move || {
            let child = weak.load()?;
            child.window()?;
            let value = (
                child.isHidden(),
                child.isHiddenOrHasHiddenAncestor(),
                child.frame().size.width as i32,
                child.frame().size.height as i32,
            );
            if initial.replace(Some(value)) != Some(value) {
                eprintln!("Child state: {value:?}");
            }
            Some(!child.isHiddenOrHasHiddenAncestor())
        })
    }

    pub(crate) fn element(&self) -> AnyElement {
        self.element.clone().into_any_element()
    }
}

impl Drop for PageHost {
    fn drop(&mut self) {
        self.delivery.lock().expect("preview delivery").close();
        // SAFETY: PageHost is main-thread only and still owns the live WKWebView.
        unsafe { self.view.webview().stopLoading() };
    }
}
