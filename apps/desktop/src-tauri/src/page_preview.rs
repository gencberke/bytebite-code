//! Opens one linked workspace HTML page in an isolated frame (GEN-363).
//!
//! An embedded document inherits its parent's content policy unless it has a response of its
//! own, and the app's policy refuses inline script. The page is therefore served from a separate
//! scheme with a policy that lets it run its own code and reach nothing else.
//!
//! WebView2 runs a trusted isolation check before enabling workspace pages.
//! The Wry main-frame guards and an opaque, non-app origin keep Tauri out of these frames.

#[cfg(windows)]
mod webview2;

use bytebite_code_contracts::PagePreview;
#[cfg(any(windows, target_os = "macos"))]
use bytebite_code_contracts::{ReadWorkspaceFileRequest, WorkspaceFileContent};
use bytebite_code_engine::Engine;
#[cfg(any(windows, target_os = "macos"))]
use std::{
    collections::VecDeque,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::State;

#[cfg(target_os = "macos")]
const ORIGIN: &str = "page-preview://localhost";
#[cfg(windows)]
const ORIGIN: &str = "http://page-preview.guard.localhost";

#[cfg(any(windows, target_os = "macos"))]
const SCHEME: &str = "page-preview";

/// No network, frames, forms or same-origin storage. `sandbox` repeats the frame's own attribute.
#[cfg(any(windows, target_os = "macos"))]
const POLICY: &str = "sandbox allow-scripts; default-src 'none'; script-src 'unsafe-inline'; \
    style-src 'unsafe-inline'; img-src data: blob:; font-src data:; media-src data: blob:; \
    base-uri 'none'; form-action 'none'";

/// Keys pressed in the frame stay in it, so the page reports an Escape it did not use itself.
#[cfg(any(windows, target_os = "macos"))]
const ESCAPE: &str = "<script>addEventListener('keydown',(event)=>{\
    if(event.key==='Escape'&&!event.defaultPrevented)parent.postMessage('page-preview:escape','*')\
    })</script>";

/// Pages wait here only between their read and their frame's request.
#[cfg(any(windows, target_os = "macos"))]
const WAITING: usize = 32;

/// Each page is handed out once.
#[derive(Default)]
pub(crate) struct PagePreviews {
    /// The webview confirmed that it opens no connections outside the content policy.
    #[cfg(any(windows, target_os = "macos"))]
    sealed: AtomicBool,
    #[cfg(any(windows, target_os = "macos"))]
    offered: Mutex<VecDeque<(String, String)>>,
    #[cfg(windows)]
    check: webview2::IsolationCheck,
}

#[cfg(any(windows, target_os = "macos"))]
impl PagePreviews {
    fn offer(&self, page: String) -> String {
        let token = uuid::Uuid::new_v4().to_string();
        let mut offered = self.offered.lock().expect("page preview lock");
        // A frame that left before asking for its page must not keep it.
        if offered.len() == WAITING {
            offered.pop_front();
        }
        offered.push_back((token.clone(), page));
        token
    }

    fn take(&self, token: &str) -> Option<String> {
        let mut offered = self.offered.lock().expect("page preview lock");
        let index = offered.iter().position(|(expected, _)| expected == token)?;
        offered.remove(index).map(|(_, page)| page)
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn register(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    builder
}

#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn register(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    use tauri::{Manager, http};
    #[cfg(windows)]
    let builder = webview2::restrict_navigation(builder);
    builder.register_uri_scheme_protocol(SCHEME, |context, request| {
        let previews = context.app_handle().state::<PagePreviews>();
        #[cfg(windows)]
        if let Some(response) = previews.check.response(&request) {
            return response;
        }
        let page = previews.take(request.uri().path().trim_start_matches('/'));
        let response = http::Response::builder()
            .header(http::header::CONTENT_TYPE, "text/html; charset=utf-8")
            .header(http::header::CONTENT_SECURITY_POLICY, POLICY)
            .header(http::header::CACHE_CONTROL, "no-store")
            .header(http::header::REFERRER_POLICY, "no-referrer");
        #[cfg(windows)]
        let response = webview2::offline(response);
        match page {
            Some(page) => response.body(page.into_bytes()),
            None => response
                .status(http::StatusCode::NOT_FOUND)
                .body(b"<script>parent.postMessage('page-preview:expired', '*')</script>".to_vec()),
        }
        .expect("static response headers")
    })
}

/// WebRTC, DNS prefetching and link preconnecting reach the network without asking the content
/// policy. The app uses none of them, so they are turned off for its webview. Pages stay
/// unavailable unless WebKit confirms all three.
#[cfg(target_os = "macos")]
pub(crate) fn seal(window: &tauri::WebviewWindow) {
    use objc2::{msg_send, rc::Retained, runtime::AnyObject, sel};
    use objc2_foundation::{NSArray, NSString};
    use tauri::Manager;

    let app = window.app_handle().clone();
    let _ = window.with_webview(move |platform| {
        let view: *mut AnyObject = platform.inner().cast();
        // SAFETY: Tauri runs this on the main thread with its live WKWebView. Every private
        // selector is checked before it is sent, with the types WKPreferencesPrivate.h declares.
        let sealed = unsafe {
            let configuration: Retained<AnyObject> = msg_send![view, configuration];
            let preferences: Retained<AnyObject> = msg_send![&*configuration, preferences];
            let instance =
                |selector| -> bool { msg_send![&*preferences, respondsToSelector: selector] };
            let class = preferences.class();
            let lists_features: bool = msg_send![class, respondsToSelector: sel!(_features)];
            if ![
                sel!(_setPeerConnectionEnabled:),
                sel!(_peerConnectionEnabled),
                sel!(_setDNSPrefetchingEnabled:),
                sel!(_dnsPrefetchingEnabled),
                sel!(_setEnabled:forFeature:),
                sel!(_isEnabledForFeature:),
            ]
            .into_iter()
            .all(instance)
                || !lists_features
            {
                return;
            }
            let _: () = msg_send![&*preferences, _setPeerConnectionEnabled: false];
            let _: () = msg_send![&*preferences, _setDNSPrefetchingEnabled: false];
            let peers: bool = msg_send![&*preferences, _peerConnectionEnabled];
            let lookups: bool = msg_send![&*preferences, _dnsPrefetchingEnabled];
            let features: Retained<NSArray<AnyObject>> = msg_send![class, _features];
            let preconnect = features.iter().find(|feature| {
                let key: Retained<NSString> = msg_send![&**feature, key];
                key.to_string() == "LinkPreconnect"
            });
            let Some(preconnect) = preconnect else { return };
            let _: () = msg_send![&*preferences, _setEnabled: false, forFeature: &*preconnect];
            let hints: bool = msg_send![&*preferences, _isEnabledForFeature: &*preconnect];
            !peers && !lookups && !hints
        };
        app.state::<PagePreviews>()
            .sealed
            .store(sealed, Ordering::Relaxed);
    });
}

#[cfg(any(windows, target_os = "macos"))]
fn names_page(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .is_some_and(|kind| kind.eq_ignore_ascii_case("html") || kind.eq_ignore_ascii_case("htm"))
}

/// Only the trusted main document can report the result. The host independently
/// observes the control request and rejects any request that should have been blocked.
#[cfg(windows)]
#[tauri::command]
pub(crate) fn page_preview_ready(
    engine: State<'_, Engine>,
    previews: State<'_, PagePreviews>,
    isolated: bool,
) -> Result<bool, String> {
    let ready = isolated && previews.check.passed();
    previews.sealed.store(ready, Ordering::Release);
    engine.set_page_previews(ready)?;
    Ok(ready)
}

/// Reads through the confined workspace reader, within the limits of a complete text file.
#[tauri::command]
pub(crate) async fn open_page_preview(
    engine: State<'_, Engine>,
    previews: State<'_, PagePreviews>,
    session_id: String,
    path: String,
) -> Result<PagePreview, String> {
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (engine, previews, session_id, path);
        Ok(PagePreview::Unavailable)
    }
    #[cfg(any(windows, target_os = "macos"))]
    {
        if !previews.sealed.load(Ordering::Acquire) || !names_page(&path) {
            return Ok(PagePreview::Unavailable);
        }
        let mut page = String::new();
        let mut cursor = None;
        loop {
            let read = engine
                .read_workspace_file(ReadWorkspaceFileRequest {
                    session_id: session_id.clone(),
                    path: path.clone(),
                    line: None,
                    end_line: None,
                    cursor,
                })
                .await;
            match read.content {
                WorkspaceFileContent::TextComplete {
                    text, next_cursor, ..
                } => {
                    page.push_str(&text);
                    if next_cursor.is_none() {
                        break;
                    }
                    cursor = next_cursor;
                }
                WorkspaceFileContent::TextWindow { .. } => return Ok(PagePreview::TooLarge),
                WorkspaceFileContent::Missing => return Ok(PagePreview::Missing),
                _ => return Ok(PagePreview::Unavailable),
            }
        }
        page.push_str(ESCAPE);
        Ok(PagePreview::Ready {
            url: format!("{ORIGIN}/{}", previews.offer(page)),
        })
    }
}

#[cfg(all(test, any(windows, target_os = "macos")))]
mod tests {
    use super::PagePreviews;

    #[test]
    fn a_reply_can_offer_32_pages_before_the_first_fetch() {
        let previews = PagePreviews::default();
        let tokens: Vec<_> = (0..32).map(|i| previews.offer(i.to_string())).collect();
        for (i, token) in tokens.iter().enumerate() {
            assert_eq!(previews.take(token), Some(i.to_string()));
            assert_eq!(previews.take(token), None);
        }
    }
}
