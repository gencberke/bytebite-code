//! The webview can obtain exactly three in-memory documents in order. A fixed
//! probe must first confirm that its sandbox cannot see the parent or storage.
//! Only the trusted parent knows the next URL. There is no app IPC handler.

use std::borrow::Cow;
use uuid::Uuid;
use wry::http::{Request, Response, StatusCode, header};

pub(super) const SCHEME: &str = "page-preview";
const SHELL_POLICY: &str = "default-src 'none'; frame-src page-preview:; script-src 'unsafe-inline'; \
    style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
const FRAME_POLICY: &str = "sandbox allow-scripts; default-src 'none'; script-src 'unsafe-inline'; \
    style-src 'unsafe-inline'; img-src data: blob:; font-src data:; media-src data: blob:; \
    base-uri 'none'; form-action 'none'; worker-src 'none'; frame-src 'none'";
const PROBE: &str = r#"<!doctype html><script>
function denied(read) {
    try { read(); return false } catch (error) { return error.name === 'SecurityError' }
}
const isolated = window !== top && !('ipc' in window) && !window.webkit?.messageHandlers?.ipc
    && denied(() => top.document) && denied(() => window.localStorage) && denied(() => window.sessionStorage);
parent.postMessage(isolated ? 'isolated' : 'failed', '*');
</script>"#;

// Install before page scripts, but let the page handle Escape itself first.
pub(super) const FRAME_KEYS: &str = r#"if (window !== top) {
    addEventListener('keydown', event => {
        if (event.isTrusted && event.key === 'Escape') setTimeout(() => {
            if (!event.defaultPrevented) parent.postMessage('escape', '*')
        }, 0)
    }, true)
}"#;

#[derive(PartialEq, Debug)]
enum Stage {
    Shell,
    Probe,
    Checking,
    Verified,
    Page,
    Delivered,
    Loaded,
    Failed,
}

pub(super) struct Delivery {
    stage: Stage,
    failure: Option<async_channel::Sender<()>>,
    verified: String,
    shell: String,
    probe: String,
    page: String,
    ready: String,
    escape: String,
    failed: String,
    body: String,
    pub(super) video: Option<bytebite_code_native::media::VideoPlayback>,
}

pub(super) enum Navigation {
    Allow,
    Cancel,
    Escape,
}

impl Delivery {
    pub(super) fn new(failure: Option<async_channel::Sender<()>>) -> Self {
        let address = || format!("{SCHEME}://localhost/{}", Uuid::new_v4());
        Self {
            stage: Stage::Shell,
            failure,
            verified: address(),
            shell: address(),
            probe: address(),
            page: address(),
            ready: address(),
            escape: address(),
            failed: address(),
            body: String::new(),
            video: None,
        }
    }

    pub(super) fn shell_url(&self) -> &str {
        &self.shell
    }

    pub(super) fn isolated(&self) -> Result<bool, String> {
        match self.stage {
            Stage::Failed => Err("The page could not be isolated.".into()),
            Stage::Shell | Stage::Probe | Stage::Checking => Ok(false),
            Stage::Verified | Stage::Page | Stage::Delivered | Stage::Loaded => Ok(true),
        }
    }

    pub(super) fn offer(&mut self, body: String) -> Result<(), String> {
        if self.stage != Stage::Verified {
            return Err("This preview is not ready or already in use.".into());
        }
        self.body = body;
        self.stage = Stage::Page;
        Ok(())
    }

    pub(super) fn fail(&mut self) {
        self.stage = Stage::Failed;
        self.body = String::new();
        if let Some(sender) = self.failure.take() {
            let _ = sender.try_send(());
        }
    }

    // Late WebKit callbacks cannot report a normal unmount as a failure.
    pub(super) fn close(&mut self) {
        self.failure = None;
        self.fail();
    }

    pub(super) fn loaded(&self) -> Result<bool, String> {
        match self.stage {
            Stage::Failed => Err("The isolated page could not run.".into()),
            Stage::Loaded => Ok(true),
            _ => Ok(false),
        }
    }

    fn expected(&self) -> Option<&str> {
        match self.stage {
            Stage::Shell => Some(&self.shell),
            Stage::Probe => Some(&self.probe),
            Stage::Page => Some(&self.page),
            _ => None,
        }
    }

    // These cancelled parent navigations carry no page-supplied arguments.
    pub(super) fn navigate(&mut self, url: &str) -> Navigation {
        #[cfg(feature = "acceptance")]
        eprintln!(
            "preview navigation {:?}, expected {} ready {} escape {}",
            self.stage,
            self.expected() == Some(url),
            url == self.ready,
            url == self.escape
        );
        if self.expected() == Some(url) {
            return Navigation::Allow;
        }
        if url == self.failed {
            self.fail();
        } else if url == self.verified && self.stage == Stage::Checking {
            self.stage = Stage::Verified;
        } else if url == self.ready && self.stage == Stage::Delivered {
            self.stage = Stage::Loaded;
        } else if matches!(self.stage, Stage::Delivered | Stage::Loaded)
            && let Some(player) = &self.video
            && let Some(signal) = url
                .strip_prefix(&self.ready)
                .and_then(|s| s.strip_prefix("/video/"))
        {
            player.report(signal);
        } else if url == self.escape && self.stage == Stage::Loaded {
            return Navigation::Escape;
        }
        Navigation::Cancel
    }

    fn shell(&self) -> String {
        format!(
            r#"<!doctype html><meta charset="utf-8">
<style>body{{margin:0}}iframe{{position:fixed;inset:0;border:0;width:100%;height:100%}}</style>
<iframe title="Workspace page" sandbox="allow-scripts" referrerpolicy="no-referrer"
 allow="camera 'none'; microphone 'none'; geolocation 'none'; clipboard-read 'none'; clipboard-write 'none'; fullscreen 'none'; display-capture 'none'"></iframe>
<script>
const frame = document.querySelector('iframe');
let checking = true;
let verified = false;
let video = false;
function showPage(isVideo) {{
    if (!verified || 'ipc' in window || window.webkit?.messageHandlers?.ipc) return false;
    verified = false;
    video = isVideo;
    frame.onload = () => location.replace('{ready}');
    frame.src = '{page}';
    return true;
}}
addEventListener('message', event => {{
    if (event.source !== frame.contentWindow || event.origin !== 'null') return;
    if (checking) {{
        checking = false;
        if (event.data !== 'isolated' || 'ipc' in window || window.webkit?.messageHandlers?.ipc) {{
            location.replace('{failed}');
            return;
        }}
        verified = true;
        location.replace('{verified}');
    }} else if (event.data === 'escape') location.replace('{escape}');
    else if (video && typeof event.data === 'string' && event.data.length <= 24
        && /^video\/(play|pause|ready|ended|time\/[0-9]{{1,10}})$/.test(event.data))
        location.replace('{ready}/' + event.data);
}});
frame.src = '{probe}';
</script>"#,
            verified = self.verified,
            failed = self.failed,
            ready = self.ready,
            page = self.page,
            escape = self.escape,
            probe = self.probe,
        )
    }

    pub(super) fn respond(&mut self, request: Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
        let response = Response::builder()
            .header(header::CACHE_CONTROL, "no-store")
            .header(header::REFERRER_POLICY, "no-referrer")
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8");
        if request.method() != "GET" || self.expected() != Some(&request.uri().to_string()) {
            return response
                .status(StatusCode::NOT_FOUND)
                .body(Cow::Borrowed(&[] as &[u8]))
                .expect("static preview headers");
        }
        #[cfg(feature = "acceptance")]
        eprintln!("preview document {:?}", self.stage);
        let (policy, body) = match self.stage {
            Stage::Shell => {
                self.stage = Stage::Probe;
                (SHELL_POLICY, self.shell())
            }
            Stage::Probe => {
                self.stage = Stage::Checking;
                (FRAME_POLICY, PROBE.to_owned())
            }
            Stage::Page => {
                self.stage = Stage::Delivered;
                (FRAME_POLICY, std::mem::take(&mut self.body))
            }
            _ => unreachable!("only the three document stages accept requests"),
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

    fn get(url: &str) -> Request<Vec<u8>> {
        Request::get(url).body(Vec::new()).unwrap()
    }

    #[::core::prelude::v1::test]
    fn only_the_expected_document_is_available_once_and_only_to_this_card() {
        let mut card = Delivery::new(None);
        let other = Delivery::new(None);
        let shell = card.shell_url().to_owned();
        let probe = card.probe.clone();
        let page = card.page.clone();
        for url in [&other.shell, &probe, &page] {
            assert_eq!(card.respond(get(url)).status(), StatusCode::NOT_FOUND);
        }
        let invalid = Request::post(&shell).body(Vec::new()).unwrap();
        assert_eq!(card.respond(invalid).status(), StatusCode::NOT_FOUND);
        for url in [&shell, &probe, &page] {
            if url == &page {
                let proof = card.verified.clone();
                assert!(matches!(card.navigate(&proof), Navigation::Cancel));
                card.offer("workspace".into()).unwrap();
            }
            assert!(matches!(card.navigate(url), Navigation::Allow));
            let response = card.respond(get(url));
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
            assert_eq!(response.headers()[header::REFERRER_POLICY], "no-referrer");
            assert_eq!(response.body().as_ref() == b"workspace", url == &page);
            assert_eq!(card.respond(get(url)).status(), StatusCode::NOT_FOUND);
        }
        assert!(!card.loaded().unwrap());
        let ready = card.ready.clone();
        assert!(matches!(card.navigate(&ready), Navigation::Cancel));
        assert!(card.loaded().unwrap());
        let escape = card.escape.clone();
        assert!(matches!(card.navigate(&escape), Navigation::Escape));
        assert!(card.offer("replacement".into()).is_err());
    }

    #[::core::prelude::v1::test]
    fn both_frames_receive_an_opaque_sandbox_and_the_host_rejects_other_destinations() {
        let mut card = Delivery::new(None);
        let shell = card.shell_url().to_owned();
        card.respond(get(&shell));
        for url in [card.probe.clone(), card.page.clone()] {
            if url == card.page {
                let proof = card.verified.clone();
                card.navigate(&proof);
                card.offer("<script>location='file:///etc/passwd'</script>".into())
                    .unwrap();
            }
            let response = card.respond(get(&url));
            let policy = response.headers()[header::CONTENT_SECURITY_POLICY]
                .to_str()
                .unwrap();
            let directives: Vec<_> = policy.split(';').map(str::trim).collect();
            for rule in [
                "sandbox allow-scripts",
                "default-src 'none'",
                "frame-src 'none'",
                "form-action 'none'",
                "base-uri 'none'",
            ] {
                assert!(directives.contains(&rule));
            }
            assert!(
                !directives
                    .iter()
                    .any(|rule| rule.starts_with("connect-src "))
            );
        }
        for url in [
            "file:///etc/passwd",
            "https://example.com/",
            "data:text/html,hello",
            "javascript:alert(1)",
            "page-preview://localhost/anything",
            &shell,
        ] {
            assert!(matches!(card.navigate(url), Navigation::Cancel));
        }
    }

    #[::core::prelude::v1::test]
    fn a_failed_check_notifies_the_host_and_rejects_a_late_proof() {
        let (tx, rx) = async_channel::bounded(1);
        let mut card = Delivery::new(Some(tx));
        let shell = card.shell_url().to_owned();
        card.respond(get(&shell));
        card.respond(get(&card.probe));
        let failure = card.failed.clone();
        let delayed = card.ready.clone();
        let proof = card.verified.clone();
        assert!(matches!(card.navigate(&failure), Navigation::Cancel));
        assert!(matches!(card.navigate(&proof), Navigation::Cancel));
        assert!(card.isolated().is_err());
        assert_eq!(rx.try_recv(), Ok(()));
        assert!(matches!(card.navigate(&delayed), Navigation::Cancel));
        assert!(card.loaded().is_err());
        assert_eq!(
            card.respond(get(&card.page)).status(),
            StatusCode::NOT_FOUND
        );
        assert!(card.offer("again".into()).is_err());
    }

    #[test]
    fn serving_the_probe_is_not_proof_and_early_or_cross_card_proofs_do_not_count() {
        let mut card = Delivery::new(None);
        let other = Delivery::new(None);
        let proof = card.verified.clone();
        let shell = card.shell_url().to_owned();
        for url in [shell, card.probe.clone()] {
            card.navigate(&proof);
            assert!(!card.isolated().unwrap());
            assert!(card.offer("private".into()).is_err());
            assert_eq!(card.respond(get(&url)).status(), StatusCode::OK);
        }
        card.navigate(&other.verified);
        assert!(!card.isolated().unwrap());
        assert!(card.offer("private".into()).is_err());
        assert_eq!(
            card.respond(get(&card.page)).status(),
            StatusCode::NOT_FOUND
        );
        card.navigate(&proof);
        assert!(card.isolated().unwrap());
        assert_eq!(
            card.respond(get(&card.page)).status(),
            StatusCode::NOT_FOUND
        );
        card.offer("allowed".into()).unwrap();
        card.navigate(&proof);
        assert!(card.offer("replacement".into()).is_err());
        assert_eq!(card.respond(get(&card.page)).body().as_ref(), b"allowed");
    }

    #[test]
    fn process_loss_is_terminal_even_after_load_and_signalled_only_once() {
        for loaded in [false, true] {
            let (tx, rx) = async_channel::unbounded();
            let mut card = Delivery::new(Some(tx));
            card.respond(get(&card.shell));
            card.respond(get(&card.probe));
            let proof = card.verified.clone();
            card.navigate(&proof);
            card.offer("private".into()).unwrap();
            let ready = card.ready.clone();
            if loaded {
                card.respond(get(&card.page));
                card.navigate(&ready);
                assert!(card.loaded().unwrap());
            }
            assert!(rx.try_recv().is_err());
            card.fail();
            card.fail();
            card.navigate(&proof);
            card.navigate(&ready);
            assert!(card.isolated().is_err());
            assert!(card.loaded().is_err());
            assert!(card.offer("late".into()).is_err());
            assert_eq!(
                card.respond(get(&card.page)).status(),
                StatusCode::NOT_FOUND
            );
            assert_eq!(rx.try_recv(), Ok(()));
            assert!(rx.try_recv().is_err());
        }
    }

    #[test]
    fn unmount_revokes_the_gate_without_reporting_a_failure() {
        let (tx, rx) = async_channel::unbounded();
        let mut card = Delivery::new(Some(tx));
        card.close();
        card.fail();
        assert!(card.isolated().is_err());
        assert_eq!(
            card.respond(get(&card.shell)).status(),
            StatusCode::NOT_FOUND
        );
        assert!(rx.try_recv().is_err());
    }
}
