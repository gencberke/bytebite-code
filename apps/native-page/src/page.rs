//! A new, ephemeral context per card. A trusted document controls one opaque
//! frame. No script message handlers and no application bridge are registered.
use crate::{
    display::{playback_time, signal},
    protocol::{ESCAPE, ISOLATED, LOADED, MAX_PAGE, video},
};
use gtk::{
    gio,
    glib::{self, Cast},
};
use soup::{MessageHeaders, MessageHeadersType};
use std::{cell::RefCell, rc::Rc};
use uuid::Uuid;
use webkit2gtk::{
    DownloadExt, FileChooserRequestExt, HardwareAccelerationPolicy, NavigationPolicyDecision,
    NavigationPolicyDecisionExt, PermissionRequestExt, PolicyDecisionExt, PolicyDecisionType,
    SettingsExt, URIRequestExt, URISchemeRequestExt, URISchemeResponse, URISchemeResponseExt,
    UserContentInjectedFrames, UserContentManagerExt, UserScript, UserScriptInjectionTime,
    WebContext, WebContextExt, WebView, WebViewExt,
};

const SHELL: &str = "default-src 'none'; frame-src page-preview:; style-src 'unsafe-inline'; \
    script-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
const DOCUMENT: &str = "sandbox allow-scripts; default-src 'none'; script-src 'unsafe-inline'; \
    style-src 'unsafe-inline'; img-src data: blob:; font-src data:; media-src data: blob:; \
    worker-src 'none'; frame-src 'none'; base-uri 'none'; form-action 'none'";
const PROBE: &str = r#"<!doctype html><script>
function denied(read) {
    try { return read() == null } catch (e) { return e.name === 'SecurityError' }
}
const result = [window !== top, !('ipc' in window), !window.webkit?.messageHandlers?.ipc,
    denied(() => top.document), denied(() => window.localStorage), denied(() => window.sessionStorage)];
parent.postMessage(result.every(Boolean) ? 'isolated' : 'failed-' + result.map(Number).join(''), '*');
</script>"#;
const KEYS: &str = r#"if (window !== top) {
    addEventListener('keydown', event => {
        if (event.isTrusted && event.key === 'Escape') setTimeout(() => {
            if (!event.defaultPrevented) parent.postMessage('escape', '*')
        }, 0)
    }, true)
}"#;

#[derive(PartialEq)]
enum Stage {
    Shell,
    Probe,
    Checking,
    Verified,
    Offered,
    Delivered,
    Loaded,
}

struct Documents {
    stage: Stage,
    shell: String,
    probe: String,
    page: String,
    content: String,
    video: bool,
}

impl Documents {
    fn new() -> Self {
        let address = || format!("page-preview://localhost/{}", Uuid::new_v4());
        Self {
            stage: Stage::Shell,
            shell: address(),
            probe: address(),
            page: address(),
            content: String::new(),
            video: false,
        }
    }

    fn expected(&self) -> Option<&str> {
        match self.stage {
            Stage::Shell => Some(&self.shell),
            Stage::Probe => Some(&self.probe),
            Stage::Offered => Some(&self.page),
            _ => None,
        }
    }

    fn navigate(&mut self, url: &str) -> bool {
        if self.expected() == Some(url) {
            return true;
        }
        match url.strip_prefix(&self.shell) {
            Some("/isolated") if self.stage == Stage::Checking => {
                self.stage = Stage::Verified;
                signal(ISOLATED);
            }
            Some("/ready") if self.stage == Stage::Delivered => {
                self.stage = Stage::Loaded;
                signal(LOADED);
            }
            Some("/escape") if self.stage == Stage::Loaded => signal(ESCAPE),
            Some(path) if self.video && matches!(self.stage, Stage::Delivered | Stage::Loaded) => {
                match path {
                    "/video/ready" => signal(video::READY),
                    "/video/play" => signal(video::PLAY),
                    "/video/pause" => signal(video::PAUSE),
                    "/video/ended" => signal(video::ENDED),
                    _ => {
                        if let Some(ms) = video_time(path) {
                            playback_time(ms);
                        }
                    }
                }
            }
            Some(result) if self.stage == Stage::Checking && result.starts_with("/failed") => {
                eprintln!("Page probe declined: {result}");
                std::process::exit(1)
            }
            _ => {}
        }
        false
    }

    fn take(&mut self, url: &str) -> Option<(&'static str, String)> {
        if self.expected() != Some(url) {
            return None;
        }
        match self.stage {
            Stage::Shell => {
                self.stage = Stage::Probe;
                let html = r#"<!doctype html><meta charset="utf-8">
<style>body{margin:0}iframe{position:fixed;inset:0;border:none;width:100%;height:100%}</style>
<iframe title="Workspace page" sandbox="allow-scripts" referrerpolicy="no-referrer"
 allow="camera 'none'; microphone 'none'; geolocation 'none'; clipboard-read 'none'; clipboard-write 'none'; fullscreen 'none'; display-capture 'none'"></iframe>
<script>
const frame = document.querySelector('iframe');
let checking = true, video = false, loaded = false, pausePending = false;
function report(name) { location.replace('$SHELL/' + name) }
addEventListener('message', event => {
    if (event.source !== frame.contentWindow || event.origin !== 'null') return;
    if (checking) {
        checking = false;
        report(event.data === 'isolated' ? 'isolated' : /^failed-[01]{6}$/.test(event.data) ? event.data : 'failed');
    } else if (event.data === 'escape') report('escape');
    else if (video && typeof event.data === 'string' && event.data.length <= 31
        && /^video\/(play|pause|ready|ended|time\/[0-9]{1,20})$/.test(event.data)) report(event.data);
});
function pauseVideo() {
    if (!video) return;
    if (!loaded) pausePending = true;
    else frame.contentWindow.postMessage('pause-video', '*');
}
function showPage(isVideo) {
    video = isVideo;
    frame.onload = () => {
        loaded = true;
        report('ready');
        if (pausePending) pauseVideo();
    };
    frame.src = '$PAGE';
}
frame.src = '$PROBE';
</script>"#.replace("$SHELL", &self.shell).replace("$PAGE", &self.page).replace("$PROBE", &self.probe);
                Some((SHELL, html))
            }
            Stage::Probe => {
                self.stage = Stage::Checking;
                Some((DOCUMENT, PROBE.into()))
            }
            Stage::Offered => {
                self.stage = Stage::Delivered;
                Some((DOCUMENT, std::mem::take(&mut self.content)))
            }
            _ => None,
        }
    }
}

fn video_time(path: &str) -> Option<u64> {
    let digits = path.strip_prefix("/video/time/")?;
    if digits.len() > 20 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

#[cfg(test)]
#[test]
fn video_time_accepts_only_unsigned_decimal_milliseconds() {
    assert_eq!(
        video_time("/video/time/18446744073709551615"),
        Some(u64::MAX)
    );
    for invalid in [
        "",
        "+1",
        "-2",
        "1.5",
        "18446744073709551616",
        "3/4",
        "5?url",
    ] {
        assert_eq!(video_time(&format!("/video/time/{invalid}")), None);
    }
}

pub struct Page {
    pub view: WebView,
    documents: Rc<RefCell<Documents>>,
}

impl Page {
    pub fn new() -> Option<Self> {
        let context = WebContext::new_ephemeral();
        context.set_sandbox_enabled(true);
        context.connect_download_started(|_, download| download.cancel());
        if !context.is_ephemeral() || !context.is_sandbox_enabled() {
            return None;
        }

        let view = WebView::with_context(&context);
        let settings = WebViewExt::settings(&view)?;
        settings.set_enable_developer_extras(false);
        settings.set_enable_fullscreen(false);
        settings.set_enable_webgl(false);
        settings.set_enable_webrtc(false);
        settings.set_enable_media_stream(false);
        settings.set_enable_dns_prefetching(false);
        settings.set_enable_html5_local_storage(false);
        settings.set_enable_page_cache(false);
        settings.set_enable_write_console_messages_to_stdout(false);
        settings.set_allow_file_access_from_file_urls(false);
        settings.set_allow_universal_access_from_file_urls(false);
        settings.set_allow_top_navigation_to_data_urls(false);
        settings.set_javascript_can_access_clipboard(false);
        settings.set_javascript_can_open_windows_automatically(false);
        settings.set_hardware_acceleration_policy(HardwareAccelerationPolicy::Never);
        if !view.is_ephemeral()
            || settings.enables_webrtc()
            || settings.enables_dns_prefetching()
            || settings.enables_html5_local_storage()
            || settings.is_javascript_can_access_clipboard()
            || settings.allows_file_access_from_file_urls()
            || settings.allows_universal_access_from_file_urls()
        {
            return None;
        }
        view.connect_permission_request(|_, request| {
            request.deny();
            true
        });
        view.connect_run_file_chooser(|_, request| {
            request.cancel();
            true
        });
        view.connect_context_menu(|_, _, _, _| true);
        view.connect_script_dialog(|_, _| true);
        view.connect_web_process_terminated(|_, reason| {
            eprintln!("Page process terminated: {reason:?}");
            std::process::exit(1)
        });
        view.user_content_manager()?.add_script(&UserScript::new(
            KEYS,
            UserContentInjectedFrames::AllFrames,
            UserScriptInjectionTime::Start,
            &[],
            &[],
        ));
        let documents = Rc::new(RefCell::new(Documents::new()));
        let protocol = documents.clone();
        context.register_uri_scheme("page-preview", move |request| {
            let document = if request.http_method().as_deref() == Some("GET") {
                request
                    .uri()
                    .and_then(|uri| protocol.borrow_mut().take(&uri))
            } else {
                None
            };
            let status = if document.is_some() { 200 } else { 404 };
            let (policy, body) = document.unwrap_or((DOCUMENT, String::new()));
            let size = body.len();
            let bytes = glib::Bytes::from_owned(body.into_bytes());
            let response =
                URISchemeResponse::new(&gio::MemoryInputStream::from_bytes(&bytes), size as i64);
            response.set_status(status, None);
            response.set_content_type("text/html; charset=utf-8");
            let headers = MessageHeaders::new(MessageHeadersType::Response);
            headers.append("Content-Security-Policy", policy);
            headers.append("Cache-Control", "no-store");
            headers.append("Referrer-Policy", "no-referrer");
            headers.append("X-Content-Type-Options", "nosniff");
            response.set_http_headers(headers);
            request.finish_with_response(&response);
        });
        let navigation = documents.clone();
        view.connect_decide_policy(move |_, decision, kind| {
            if kind == PolicyDecisionType::Response {
                return false;
            }
            let allow = kind == PolicyDecisionType::NavigationAction
                && decision
                    .dynamic_cast_ref::<NavigationPolicyDecision>()
                    .and_then(|policy| policy.navigation_action())
                    .and_then(|action| action.request())
                    .and_then(|request| request.uri())
                    .is_some_and(|uri| navigation.borrow_mut().navigate(&uri));
            if allow {
                decision.use_();
            } else {
                decision.ignore();
            }
            true
        });
        let url = documents.borrow().shell.clone();
        view.load_uri(&url);
        Some(Self { view, documents })
    }

    pub fn show(&self, html: String) {
        let mut documents = self.documents.borrow_mut();
        if documents.stage != Stage::Verified
            || documents.video
            || html.len() > MAX_PAGE
            || html.lines().count() > 20_000
        {
            std::process::exit(1);
        }
        documents.stage = Stage::Offered;
        documents.content = html;
        drop(documents);
        self.shell_command("showPage(false)");
    }

    pub fn video_chunk(&self, content: String, last: bool) {
        let mut documents = self.documents.borrow_mut();
        if documents.stage != Stage::Verified
            || content.is_empty()
            || content.len() > video::CHUNK
            || content.len() > video::MAX_DOCUMENT - documents.content.len()
        {
            std::process::exit(1);
        }
        documents.video = true;
        documents.content.push_str(&content);
        if last {
            documents.stage = Stage::Offered;
            drop(documents);
            self.shell_command("showPage(true)");
        }
    }

    pub fn pause_video(&self) {
        let documents = self.documents.borrow();
        if documents.video
            && matches!(
                documents.stage,
                Stage::Offered | Stage::Delivered | Stage::Loaded
            )
        {
            drop(documents);
            self.shell_command("pauseVideo()");
        }
    }

    fn shell_command(&self, command: &'static str) {
        self.view
            .evaluate_javascript(command, None, None, None::<&gio::Cancellable>, |result| {
                if result.is_err() {
                    std::process::exit(1);
                }
            });
    }
}
