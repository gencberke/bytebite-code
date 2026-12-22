//! Opens one linked workspace HTML page in an isolated frame (GEN-363).
//!
//! An embedded document inherits its parent's content policy unless it has a response of its
//! own, and the app's policy refuses inline script. The page is therefore served from a separate
//! scheme with a policy that lets it run its own code and reach nothing else.
//!
//! Only macOS offers this. On Windows WebView2 adds Tauri's start scripts, with the key that
//! authorizes app commands, to every frame, and Tauri treats a registered scheme as local. On
//! Linux the isolation has not been exercised.

use bytebite_code_contracts::{PagePreview, ReadWorkspaceFileRequest, WorkspaceFileContent};
use bytebite_code_engine::Engine;
use std::{
    collections::VecDeque,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::State;

#[cfg(target_os = "macos")]
const SCHEME: &str = "page-preview";

/// No network, frames, forms or same-origin storage. `sandbox` repeats the frame's own attribute.
#[cfg(target_os = "macos")]
const POLICY: &str = "sandbox allow-scripts; default-src 'none'; script-src 'unsafe-inline'; \
    style-src 'unsafe-inline'; img-src data: blob:; font-src data:; media-src data: blob:; \
    base-uri 'none'; form-action 'none'";

/// Keys pressed in the frame stay in it, so the page reports an Escape it did not use itself.
const ESCAPE: &str = "<script>addEventListener('keydown',(event)=>{\
    if(event.key==='Escape'&&!event.defaultPrevented)parent.postMessage('page-preview:escape','*')\
    })</script>";

/// Pages wait here only between their read and their frame's request.
const WAITING: usize = 8;

/// Each page is handed out once.
#[derive(Default)]
pub(crate) struct PagePreviews {
    /// The webview confirmed that it opens no connections outside the content policy.
    sealed: AtomicBool,
    offered: Mutex<VecDeque<(String, String)>>,
}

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

    #[cfg(target_os = "macos")]
    fn take(&self, token: &str) -> Option<String> {
        let mut offered = self.offered.lock().expect("page preview lock");
        let index = offered.iter().position(|(expected, _)| expected == token)?;
        offered.remove(index).map(|(_, page)| page)
    }
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn register(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    builder
}

#[cfg(target_os = "macos")]
pub(crate) fn register(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    use tauri::{Manager, http};
    builder.register_uri_scheme_protocol(SCHEME, |context, request| {
        let page = context
            .app_handle()
            .state::<PagePreviews>()
            .take(request.uri().path().trim_start_matches('/'));
        let response = http::Response::builder()
            .header(http::header::CONTENT_TYPE, "text/html; charset=utf-8")
            .header(http::header::CONTENT_SECURITY_POLICY, POLICY)
            .header(http::header::CACHE_CONTROL, "no-store")
            .header(http::header::REFERRER_POLICY, "no-referrer");
        match page {
            Some(page) => response.body(page.into_bytes()),
            None => response
                .status(http::StatusCode::NOT_FOUND)
                .body(Vec::new()),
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

fn names_page(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .is_some_and(|kind| kind.eq_ignore_ascii_case("html") || kind.eq_ignore_ascii_case("htm"))
}

/// Reads through the confined workspace reader, within the limits of a complete text file.
#[tauri::command]
pub(crate) async fn open_page_preview(
    engine: State<'_, Engine>,
    previews: State<'_, PagePreviews>,
    session_id: String,
    path: String,
) -> Result<PagePreview, String> {
    if !previews.sealed.load(Ordering::Relaxed) || !names_page(&path) {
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
        url: format!("page-preview://localhost/{}", previews.offer(page)),
    })
}
