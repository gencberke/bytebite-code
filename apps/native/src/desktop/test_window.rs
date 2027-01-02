//! The whole window without a screen, for tests of more than one view. The
//! engine is an isolated store without a provider, and events are made here.
use super::*;
use gpui::{HeadlessAppContext, WindowHandle};
use gpui_component::Root;
use serde_json::json;

const CHILD: &str = "BYTEBITE_CODE_WINDOW_TEST";

pub(super) struct Shown {
    pub cx: HeadlessAppContext,
    pub window: WindowHandle<Root>,
    pub desktop: Entity<Desktop>,
    /// A place for the files of a test.
    pub folder: tempfile::TempDir,
}

impl Shown {
    fn open(viewport: gpui::Size<Pixels>) -> Self {
        let (host, messages) = Host::open_or_activate("test").unwrap().unwrap();
        std::panic::set_hook(Box::new(|panic| eprintln!("{panic}")));
        let stream = host.connect().unwrap();
        let remote = Remote::new(&host);
        let layout = WindowLayout::load(&host.device_preferences());
        let text = gpui_platform_apple::AppleTextSystem::new();
        let mut cx = HeadlessAppContext::with_platform(
            Arc::new(text),
            Arc::new(crate::icons::DesktopIcons),
            gpui_platform::current_headless_renderer,
        );
        cx.allow_parking();
        cx.update(gpui_component::init);
        let mut desktop = None;
        let window = cx
            .open_window(viewport, |window, cx| {
                let view = cx.new(|cx| {
                    Desktop::new(Arc::new(host), messages, remote, stream, layout, window, cx)
                });
                desktop = Some(view.clone());
                cx.new(|cx| Root::new(view, window, cx))
            })
            .unwrap();
        let mut shown = Self {
            cx,
            window,
            desktop: desktop.unwrap(),
            folder: tempfile::tempdir().unwrap(),
        };
        shown.act(|this, window, cx| {
            window.activate_window();
            this.window_state
                .update(cx, |state, _| state.setup_pending = false);
            this.sync_surface(window, cx);
        });
        shown.settle();
        shown
    }

    pub fn settle(&mut self) {
        for _ in 0..8 {
            self.cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(5));
            self.cx.advance_clock(Duration::from_millis(60));
        }
        self.cx.run_until_parked();
    }

    pub fn act(&mut self, act: impl FnOnce(&mut Desktop, &mut Window, &mut Cx)) {
        self.update(act);
        self.settle();
    }

    /// Run an action through its immediate redraw without advancing the test clock.
    pub fn update(&mut self, act: impl FnOnce(&mut Desktop, &mut Window, &mut Cx)) {
        let desktop = self.desktop.clone();
        self.window
            .update(&mut self.cx, |_, window, cx| {
                desktop.update(cx, |this, cx| act(this, window, cx))
            })
            .unwrap();
    }

    pub fn read<R>(&mut self, read: impl FnOnce(&Desktop, &App) -> R) -> R {
        let desktop = self.desktop.clone();
        self.cx.update(|cx| read(desktop.read(cx), cx))
    }

    pub fn key(&mut self, key: &'static str) {
        let key = Keystroke::parse(key).unwrap();
        AnyWindowHandle::from(self.window)
            .update(&mut self.cx, |_, window, cx| {
                window.dispatch_keystroke(key.clone(), cx);
                // The release of Enter presses the focused control.
                window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: key }), cx);
            })
            .unwrap();
        self.settle();
    }

    pub fn event(&mut self, update: serde_json::Value) {
        self.apply(update);
        self.settle();
    }

    /// Leaves the clock where it is.
    pub fn apply(&mut self, update: serde_json::Value) {
        let update: EngineUpdate = serde_json::from_value(update).unwrap();
        self.update(|this, window, cx| {
            // The history of a shown Session can be ahead of the model.
            let tab = this.tabs[&this.state(cx).active].read(cx);
            let read = tab.history.as_ref().map_or(0, |h| h.control.sequence);
            let sequence = this.model.read(cx).snapshot.sequence.max(read) + 1;
            this.apply(vec![EngineEvent { sequence, update }], window, cx);
        });
        self.cx.run_until_parked();
    }

    /// Shows the Session "one" with a Turn at work, which the engine does not know.
    pub fn work(&mut self, started_at_ms: i64) {
        let text = |text: &str| {
            json!({
                "preview":text,"complete":true,"byteLength":text.len().to_string(),
                "textRef":{"id":"field","revision":"1"}
            })
        };
        let session = json!({
            "id":"one","title":"One","workspace":"/test","provider":"codex",
            "providerInstance":"codex","createdAtMs":1,"lastActivityAtMs":1,
            "latestTurnStatus":"working","pendingRequests":0,
            "latestModelSelection":{"provider":"codex","model":"test"}
        });
        let turn = json!({
            "id":"turn","sessionId":"one","position":1,"origin":"user","status":"working",
            "startedAtMs":started_at_ms,"modelProvider":text("test"),"modelId":text("test"),
            "runtimeMode":text("test"),"itemCount":1,"requestCount":0,"noticeCount":0,
            "planCount":0,"hasUnfinishedContent":true,"hasUnfinishedMessageContent":true
        });
        self.event(json!({"kind":"sessionChanged","session":session}));
        self.act(|this, window, cx| {
            let snapshot = &this.model.read(cx).snapshot;
            let control = serde_json::from_value(json!({
                "epoch":snapshot.epoch,"sequence":snapshot.sequence,"sessionId":"one",
                "summary":session,"latestTurn":turn,"runtimePresent":true,"pendingRequests":[]
            }));
            let reply = serde_json::from_value(json!({
                "id":"reply","sessionId":"one","turnId":"turn","position":1,
                "kind":"assistantMessage","completed":false,"createdAtMs":1,
                "text":text("A reply.")
            }));
            let turn = serde_json::from_value(turn).unwrap();
            let history = History::fixture(control.unwrap(), turn, reply.unwrap());
            let active = this.state(cx).active;
            this.tabs[&active].update(cx, |tab, cx| {
                tab.session = Some("one".into());
                tab.list.reset(1);
                tab.list.set_follow_mode(FollowMode::Tail);
                tab.history = Some(history);
                cx.notify();
            });
            this.sync_surface(window, cx);
        });
    }
}

fn in_child(name: &str) {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let exe = bin.join("native");
    let this = std::env::current_exe().unwrap();
    std::fs::hard_link(&this, &exe)
        .or_else(|_| std::fs::copy(&this, &exe).map(drop))
        .unwrap();
    let peer = bin.join("bytebite-code-scripted-codex");
    std::fs::File::create_new(&peer).unwrap();
    let output = std::process::Command::new(exe)
        .args(["--exact", "--nocapture", "--test-threads=1", name])
        .env(CHILD, "1")
        .env("BYTEBITE_CODE_DATA_DIR", root.path().join("store"))
        .env("BYTEBITE_CODE_CODEX_EXECUTABLE", peer)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{text}");
    assert!(text.contains("1 passed"), "{text}");
}

/// Runs a test in a process of its own. The host takes its store from the
/// environment, and trusts only a peer beside its own executable.
pub(super) fn on_a_window(name: &str, run: impl FnOnce(&mut Shown)) {
    on_sized_window(name, size(px(1200.), px(800.)), run)
}

pub(super) fn on_sized_window(
    name: &str,
    viewport: gpui::Size<Pixels>,
    run: impl FnOnce(&mut Shown),
) {
    if std::env::var_os(CHILD).is_none() {
        return in_child(name);
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let _guard = runtime.enter();
    run(&mut Shown::open(viewport));
}
