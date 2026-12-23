//! A WebView2 version number cannot tell us whether this profile enforces
//! Connection-Allowlist on a response supplied by the application.
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::http::{Request, Response, response::Builder};

pub(super) fn offline(response: Builder) -> Builder {
    response
        .header("Connection-Allowlist", "()")
        .header("X-DNS-Prefetch-Control", "off")
}

/// WebView2 reports top-document navigations here. A preview must never
/// become a top document, where Wry would install privileged scripts.
pub(super) fn restrict_navigation(
    builder: tauri::Builder<tauri::Wry>,
) -> tauri::Builder<tauri::Wry> {
    builder.plugin(
        tauri::plugin::Builder::<tauri::Wry>::new("preview-navigation")
            .on_navigation(|view, url| {
                use tauri::Manager;
                url.origin().ascii_serialization() == "http://tauri.localhost"
                    || (tauri::is_dev()
                        && view
                            .config()
                            .build
                            .dev_url
                            .as_ref()
                            .is_some_and(|dev| dev.origin() == url.origin()))
            })
            .build(),
    )
}

#[derive(Default)]
pub(super) struct IsolationCheck {
    control: AtomicBool,
    escaped: AtomicBool,
}

impl IsolationCheck {
    pub(super) fn passed(&self) -> bool {
        self.control.load(Ordering::Acquire) && !self.escaped.load(Ordering::Acquire)
    }

    pub(super) fn response(&self, request: &Request<Vec<u8>>) -> Option<Response<Vec<u8>>> {
        // Wry maps http://page-preview.guard.localhost to page-preview://guard.localhost.
        // Only page-preview.localhost would inherit Tauri's local protocol privileges.
        let response = Response::builder().header("Cache-Control", "no-store");
        if request.uri().authority().map(|a| a.as_str()) != Some("guard.localhost")
            || request.method() != "GET"
        {
            return Some(response.status(403).body(Vec::new()).unwrap());
        }
        let path = request.uri().path();
        match path {
            "/check/control" | "/check/offline" => {
                // Only this fixed document can try the in-memory route. The CSP
                // permits both attempts, leaving the allowlist as the difference.
                let response = response
                    .header("Content-Type", "text/html; charset=utf-8")
                    .header("Content-Security-Policy", format!(
                        "sandbox allow-scripts; default-src 'none'; script-src 'unsafe-inline'; connect-src {}; base-uri 'none'; form-action 'none'",
                        super::ORIGIN
                    ));
                let response = if path == "/check/offline" {
                    offline(response)
                } else {
                    response
                };
                Some(
                    response
                        .body(include_bytes!("check.html").to_vec())
                        .unwrap(),
                )
            }
            "/check/control/result" | "/check/offline/result" => {
                if path == "/check/control/result" {
                    self.control.store(true, Ordering::Release);
                } else {
                    self.escaped.store(true, Ordering::Release);
                }
                Some(response.status(204).body(Vec::new()).unwrap())
            }
            _ => None,
        }
    }
}
