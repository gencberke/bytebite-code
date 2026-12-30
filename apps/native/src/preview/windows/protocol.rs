//! Each controller proves that it can reach a local control route and that
//! Connection-Allowlist blocks the same request from an otherwise identical
//! frame. No workspace bytes enter the protocol until that proof succeeds.

use std::{
    borrow::Cow,
    time::{Duration, Instant},
};
use uuid::Uuid;
use wry::http::{Request, Response, StatusCode, header};

pub(super) const SCHEME: &str = "page-preview";
const ORIGIN: &str = "http://page-preview.guard.localhost";
const FRAME: &str = "sandbox allow-scripts; default-src 'none'; script-src 'unsafe-inline'; \
    style-src 'unsafe-inline'; img-src data: blob:; font-src data:; media-src data: blob:; \
    base-uri 'none'; form-action 'none'; frame-src 'none'; worker-src 'none'";
const TEST: &str = r#"<!doctype html><script>
function denied(read) {
    try { read(); return false } catch (e) { return e.name === 'SecurityError' }
}
const clean = window !== top && !('ipc' in window) && denied(() => top.document)
    && denied(() => window.localStorage) && denied(() => window.sessionStorage);
const blocked = location.pathname.endsWith('/offline');
fetch(location.pathname + '/result', {mode:'no-cors', cache:'no-store'})
    .then(() => !blocked, () => blocked)
    .then(ok => parent.postMessage(clean && ok ? 'pass' : 'fail', '*'));
</script>"#;

#[cfg(target_os = "windows")]
pub(super) const KEYS: &str = r#"if (window !== top) {
    addEventListener('keydown', event => {
        if (event.isTrusted && event.key === 'Escape') setTimeout(() => {
            if (!event.defaultPrevented) parent.postMessage('escape', '*')
        }, 0)
    }, true)
}"#;

#[derive(PartialEq)]
enum Phase {
    Securing,
    Shell,
    Checking,
    Verified,
    Offered,
    Delivered,
    Loaded,
    Failed,
}

pub(super) enum Navigation {
    Allow,
    Cancel,
    Escape,
}

pub(super) struct Gate {
    failure: Option<async_channel::Sender<()>>,
    root: String,
    path: String,
    phase: Phase,
    started: Instant,
    control: bool,
    offline: bool,
    reached: bool,
    page: String,
    pub(super) video: Option<bytebite_code_native::media::VideoPlayback>,
}

impl Gate {
    pub(super) fn new(failure: Option<async_channel::Sender<()>>) -> Self {
        let path = format!("/{}/", Uuid::new_v4());
        Self {
            failure,
            root: format!("{ORIGIN}{path}"),
            path,
            phase: Phase::Securing,
            started: Instant::now(),
            control: false,
            offline: false,
            reached: false,
            page: String::new(),
            video: None,
        }
    }

    pub(super) fn fail(&mut self) {
        self.phase = Phase::Failed;
        self.page = String::new();
        if let Some(sender) = self.failure.take() {
            let _ = sender.try_send(());
        }
    }

    pub(super) fn secured(&mut self) -> Option<String> {
        if self.phase != Phase::Securing {
            return None;
        }
        self.phase = Phase::Shell;
        self.started = Instant::now();
        Some(format!("{}shell", self.root))
    }

    pub(super) fn isolated(&mut self) -> Result<bool, String> {
        if matches!(self.phase, Phase::Securing | Phase::Checking | Phase::Shell)
            && self.started.elapsed() >= Duration::from_secs(5)
        {
            self.fail();
        }
        match self.phase {
            Phase::Failed => Err("WebView2 could not isolate this page.".into()),
            Phase::Securing | Phase::Shell | Phase::Checking => Ok(false),
            _ => Ok(true),
        }
    }

    pub(super) fn loaded(&self) -> Result<bool, String> {
        match self.phase {
            Phase::Failed => Err("The isolated page could not run.".into()),
            Phase::Loaded => Ok(true),
            _ => Ok(false),
        }
    }

    pub(super) fn offer(&mut self, page: String) -> Result<(), String> {
        if self.phase != Phase::Verified {
            return Err("This page is not available.".into());
        }
        self.phase = Phase::Offered;
        self.page = page;
        Ok(())
    }

    pub(super) fn top(&mut self, url: &str) -> Navigation {
        let Some(route) = url.strip_prefix(&self.root) else {
            return Navigation::Cancel;
        };
        match route {
            "shell" if self.phase == Phase::Shell => return Navigation::Allow,
            "verified" if self.phase == Phase::Checking => {
                if self.control
                    && self.offline
                    && self.reached
                    && self.started.elapsed() < Duration::from_secs(5)
                {
                    self.phase = Phase::Verified;
                } else {
                    self.fail();
                }
            }
            "failed" => self.fail(),
            "ready" if self.phase == Phase::Delivered => self.phase = Phase::Loaded,
            "escape" if self.phase == Phase::Loaded => return Navigation::Escape,
            _ if matches!(self.phase, Phase::Delivered | Phase::Loaded) => {
                if let (Some(player), Some(signal)) = (&self.video, route.strip_prefix("video/")) {
                    player.report(signal);
                }
            }
            _ => {}
        }
        Navigation::Cancel
    }

    pub(super) fn frame(&self, url: &str) -> bool {
        match url.strip_prefix(&self.root) {
            Some("control") => self.phase == Phase::Checking && !self.control,
            Some("offline") => self.phase == Phase::Checking && !self.offline,
            Some("page") => self.phase == Phase::Offered,
            _ => false,
        }
    }

    fn shell(&self) -> String {
        r#"<!doctype html><meta charset="utf-8">
<style>body{margin:0}iframe{position:fixed;inset:0;border:0;width:100%;height:100%}</style>
<script>
const root = '$ROOT';
function frame(name) {
    const child = document.createElement('iframe');
    child.sandbox = 'allow-scripts';
    child.allow = "camera 'none'; microphone 'none'; geolocation 'none'; clipboard-read 'none'; clipboard-write 'none'; fullscreen 'none'; display-capture 'none'";
    child.referrerPolicy = 'no-referrer';
    child.title = 'Workspace page';
    child.src = root + name;
    return child;
}
const checks = new Set();
let page, video = false;
function report(name) { location.replace(root + name) }
addEventListener('message', event => {
    if (event.origin !== 'null') return;
    if (page) {
        if (event.source !== page.contentWindow) return;
        if (event.data === 'escape') report('escape');
        else if (video && typeof event.data === 'string' && event.data.length <= 24
            && /^video\/(play|pause|ready|ended|time\/[0-9]{1,10})$/.test(event.data)) report(event.data);
        return;
    }
    for (const check of checks) {
        if (check.contentWindow !== event.source) continue;
        if (event.data !== 'pass' || 'ipc' in window) { report('failed'); return }
        checks.delete(check);
        check.remove();
        if (!checks.size) report('verified');
        return;
    }
});
function showPage(isVideo) {
    if (page || checks.size) return;
    video = isVideo;
    page = frame('page');
    page.onload = () => report('ready');
    document.body.append(page);
}
</script><body><script>
for (const name of ['control','offline']) {
    const child = frame(name);
    child.hidden = true;
    checks.add(child);
    document.body.append(child);
}
</script>"#.replace("$ROOT", &self.root)
    }

    pub(super) fn respond(&mut self, request: Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
        let mut response = Response::builder()
            .header(header::CACHE_CONTROL, "no-store")
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .header(header::REFERRER_POLICY, "no-referrer")
            .header("X-DNS-Prefetch-Control", "off");
        // Wry undoes its Windows HTTP mapping before dispatching the request.
        let uri = request.uri();
        let route = (request.method() == "GET"
            && uri.scheme_str() == Some(SCHEME)
            && uri.authority().map(|a| a.as_str()) == Some("guard.localhost")
            && uri.query().is_none())
        .then(|| uri.path().strip_prefix(&self.path))
        .flatten();
        let (policy, body) = match route {
            Some("shell") if self.phase == Phase::Shell => {
                self.phase = Phase::Checking;
                (
                    format!(
                        "default-src 'none'; frame-src {ORIGIN}; script-src 'unsafe-inline'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
                    ),
                    self.shell(),
                )
            }
            Some("control") if self.phase == Phase::Checking && !self.control => {
                self.control = true;
                (format!("{FRAME}; connect-src {ORIGIN}"), TEST.to_owned())
            }
            Some("offline") if self.phase == Phase::Checking && !self.offline => {
                self.offline = true;
                response = response.header("Connection-Allowlist", "()");
                (format!("{FRAME}; connect-src {ORIGIN}"), TEST.to_owned())
            }
            Some("control/result") if self.phase == Phase::Checking && self.control => {
                self.reached = true;
                return response
                    .status(StatusCode::NO_CONTENT)
                    .body(Cow::Borrowed(&[] as &[u8]))
                    .expect("static control response");
            }
            Some("page") if self.phase == Phase::Offered => {
                self.phase = Phase::Delivered;
                response = response.header("Connection-Allowlist", "()");
                (FRAME.to_owned(), std::mem::take(&mut self.page))
            }
            _ => {
                if route == Some("offline/result") {
                    self.fail();
                }
                return response
                    .status(StatusCode::NOT_FOUND)
                    .body(Cow::Borrowed(&[] as &[u8]))
                    .expect("static protocol response");
            }
        };
        response
            .header(header::CONTENT_SECURITY_POLICY, policy)
            .body(Cow::Owned(body.into_bytes()))
            .expect("static preview headers")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fetch(gate: &mut Gate, route: &str) -> Response<Cow<'static, [u8]>> {
        let address = format!("{SCHEME}://guard.localhost{}{route}", gate.path);
        gate.respond(Request::get(address).body(Vec::new()).unwrap())
    }

    fn report(gate: &mut Gate, route: &str) -> Navigation {
        gate.top(&format!("{}{route}", gate.root))
    }

    fn checking() -> Gate {
        let mut gate = Gate::new(None);
        assert!(gate.offer("premature".into()).is_err());
        let shell = gate.secured().unwrap();
        assert!(matches!(gate.top(&shell), Navigation::Allow));
        assert_eq!(fetch(&mut gate, "shell").status(), StatusCode::OK);
        for route in ["control", "offline"] {
            assert!(gate.frame(&format!("{}{route}", gate.root)));
            let document = fetch(&mut gate, route);
            assert_eq!(document.status(), StatusCode::OK);
            assert_eq!(
                document.headers().contains_key("Connection-Allowlist"),
                route == "offline"
            );
            assert!(!gate.frame(&format!("{}{route}", gate.root)));
        }
        assert!(!gate.isolated().unwrap());
        assert_eq!(fetch(&mut gate, "page").status(), StatusCode::NOT_FOUND);
        gate
    }

    #[::core::prelude::v1::test]
    fn only_an_armed_and_delivered_player_updates_its_bookmark() {
        use bytebite_code_native::media::{VideoPlayback, VideoPosition};
        let mut gate = checking();
        let position = VideoPosition::default();
        let (player, _) = VideoPlayback::new(position.clone());
        gate.video = Some(player.clone());
        report(&mut gate, "video/time/900");
        assert_eq!(position.millis(), 0);
        fetch(&mut gate, "control/result");
        report(&mut gate, "verified");
        gate.offer("player".into()).unwrap();
        fetch(&mut gate, "page");
        report(&mut gate, "video/time/300");
        assert_eq!(position.millis(), 300);
        gate.video = None;
        report(&mut gate, "video/ready");
        assert!(!player.ready());
        gate.fail();
        gate.video = Some(player);
        report(&mut gate, "video/time/800");
        assert_eq!(position.millis(), 300);
    }

    #[::core::prelude::v1::test]
    fn verified_control_releases_one_uncached_sandboxed_page_to_a_child_only() {
        let mut gate = checking();
        let (notify, events) = async_channel::bounded(2);
        gate.failure = Some(notify);
        assert_eq!(
            fetch(&mut gate, "control/result").status(),
            StatusCode::NO_CONTENT
        );
        assert!(matches!(report(&mut gate, "verified"), Navigation::Cancel));
        assert!(gate.isolated().unwrap());
        gate.offer("private".into()).unwrap();
        assert!(matches!(report(&mut gate, "page"), Navigation::Cancel));
        assert!(gate.frame(&format!("{}page", gate.root)));
        let page = fetch(&mut gate, "page");
        assert_eq!(page.body().as_ref(), b"private");
        assert_eq!(page.headers()["Connection-Allowlist"], "()");
        assert_eq!(page.headers()["X-DNS-Prefetch-Control"], "off");
        assert_eq!(page.headers()[header::CACHE_CONTROL], "no-store");
        let directives = page.headers()[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap()
            .split(';')
            .map(str::trim)
            .collect::<Vec<_>>();
        assert!(directives.contains(&"sandbox allow-scripts"));
        assert!(directives.contains(&"default-src 'none'"));
        assert!(
            !directives
                .iter()
                .any(|rule| rule.starts_with("connect-src "))
        );
        assert!(!gate.loaded().unwrap());
        report(&mut gate, "ready");
        assert!(gate.loaded().unwrap());
        assert!(matches!(report(&mut gate, "escape"), Navigation::Escape));
        assert_eq!(fetch(&mut gate, "page").status(), StatusCode::NOT_FOUND);
        assert!(gate.offer("second".into()).is_err());
        for url in [
            "file:///etc/passwd",
            "https://example.org/",
            "about:blank",
            &format!("{}page", gate.root),
        ] {
            assert!(!gate.frame(url));
            assert!(matches!(gate.top(url), Navigation::Cancel));
        }
        assert!(events.try_recv().is_err());
        gate.fail();
        gate.fail();
        assert!(gate.loaded().is_err());
        events.try_recv().unwrap();
        assert!(events.try_recv().is_err());
    }

    #[::core::prelude::v1::test]
    fn missing_control_leaked_request_and_expired_checks_all_latch_closed() {
        for error in ["missing", "leak", "timeout", "untrusted", "closed"] {
            let mut gate = checking();
            if error != "missing" {
                fetch(&mut gate, "control/result");
            }
            match error {
                "leak" => {
                    fetch(&mut gate, "offline/result");
                }
                "timeout" => gate.started -= Duration::from_secs(6),
                "untrusted" => {
                    report(&mut gate, "failed");
                }
                "closed" => gate.fail(),
                _ => {}
            }
            report(&mut gate, "verified");
            fetch(&mut gate, "control/result");
            report(&mut gate, "verified");
            assert!(gate.isolated().is_err(), "{error}");
            assert!(gate.offer("private".into()).is_err());
            assert_eq!(fetch(&mut gate, "page").status(), StatusCode::NOT_FOUND);
        }
    }
}
