//! Real-window acceptance, before opening the engine or user's profile.
//! Only this fixed page runs. Its sole signal is the normal, argument-free
//! Escape callback, emitted when each expected resize preserves JS state.

use super::PageHost;
use anyhow::{Result, anyhow, ensure};
use gpui::{
    App, AppContext, Bounds, Context, IntoElement, ParentElement, Render, Styled, Window,
    WindowBounds, WindowOptions, div, px, rgb, size,
};
use serde::Serialize;
use std::{
    cell::Cell,
    io::ErrorKind,
    net::{TcpListener, UdpSocket},
    rc::Rc,
    time::{Duration, Instant},
};

const HTML: &str = r#"<!doctype html><meta charset="utf-8">
<style>body{font:18px system-ui;background:#e4f3ef;color:#173b36;padding:18px}</style>
<body>Checking isolated page…<script>
function denied(read) {
    try { return read() == null } catch (e) { return e.name === 'SecurityError' }
}
async function check() {
    const address = 'http://127.0.0.1:$TCP';
    if (window === top || 'ipc' in window || window.webkit?.messageHandlers?.ipc ||
        !denied(() => top.document) || !denied(() => window.localStorage) ||
        !denied(() => window.sessionStorage) || window.open('about:blank')) return;
    try { await fetch(address + '/fetch', {mode:'no-cors'}); return } catch {}
    new Image().src = address + '/image';
    for (const rel of ['preconnect', 'prefetch']) {
        document.head.append(Object.assign(document.createElement('link'), {rel, href: address}));
    }
    try {
        window.peer = new RTCPeerConnection({
            iceTransportPolicy:'relay',
            iceServers:[{urls:'turn:127.0.0.1:$UDP?transport=udp', username:'local', credential:'probe'}]
        });
        peer.createDataChannel('check');
        peer.createOffer().then(offer => peer.setLocalDescription(offer)).catch(() => {});
    } catch {}
    if ($PROTOCOL) {
        setTimeout(() => parent.postMessage('escape', '*'), 450);
        return;
    }
    let count = 0;
    setTimeout(() => {
        const timer = setInterval(() => {
            const wide = count === 1 || count === 3;
            if (wide ? innerWidth < 450 : innerWidth < 240 || innerWidth > 380) return;
            document.body.textContent = 'Local page · step ' + (++count);
            parent.postMessage('escape', '*');
            if (count === 4) clearInterval(timer);
        }, 80);
    }, 350);
}
check();
</script>"#;

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum Step {
    Window,
    Isolation,
    Protocol,
    Inline,
    Expanded,
    Restored,
    Hidden,
    Resumed,
    Released,
}

fn report(step: Step, result: &str, detail: &str) {
    eprintln!(
        "{}",
        serde_json::json!({
            "kind": "native_page_probe", "step": step, "result": result, "detail": detail
        })
    );
}

struct Probe {
    protocol_only: bool,
    step: Step,
    since: Instant,
    host: Option<PageHost>,
    observe: Option<Box<dyn Fn() -> Option<bool>>>,
    pulses: Rc<Cell<u8>>,
    tcp: TcpListener,
    udp: UdpSocket,
}

impl Probe {
    fn new() -> Result<Self> {
        let tcp = TcpListener::bind(("127.0.0.1", 0))?;
        let udp = UdpSocket::bind(("127.0.0.1", 0))?;
        tcp.set_nonblocking(true)?;
        udp.set_nonblocking(true)?;
        Ok(Self {
            protocol_only: std::env::args().any(|a| a == "--protocol-only"),
            step: Step::Window,
            since: Instant::now(),
            host: None,
            observe: None,
            pulses: Rc::new(Cell::new(0)),
            tcp,
            udp,
        })
    }

    fn advance(&mut self, next: Step, cx: &mut Context<Self>) {
        report(self.step, "pass", "");
        self.step = next;
        self.since = Instant::now();
        cx.notify();
    }

    fn tick(&mut self, cx: &mut Context<Self>) -> Result<bool> {
        ensure!(
            matches!(self.tcp.accept(), Err(e) if e.kind() == ErrorKind::WouldBlock),
            "TCP connection reached the listener"
        );
        ensure!(
            matches!(self.udp.recv(&mut [0; 1]), Err(e) if e.kind() == ErrorKind::WouldBlock),
            "UDP datagram reached the listener"
        );
        let elapsed = self.since.elapsed();
        let visible = self.observe.as_ref().and_then(|observe| observe());
        let pulses = self.pulses.get();
        ensure!(
            elapsed < Duration::from_secs(6),
            "timeout, child visible={visible:?}, acknowledgements={pulses}"
        );
        if let Some(host) = self.host.as_ref() {
            host.loaded().map_err(anyhow::Error::msg)?;
        }
        match self.step {
            Step::Window => {
                self.advance(Step::Isolation, cx);
            }
            Step::Isolation => {
                let host = self.host.as_mut().expect("attached child");
                if host.isolated().map_err(anyhow::Error::msg)? {
                    let html = HTML
                        .replace(
                            "$PROTOCOL",
                            if self.protocol_only { "true" } else { "false" },
                        )
                        .replace("$TCP", &self.tcp.local_addr()?.port().to_string())
                        .replace("$UDP", &self.udp.local_addr()?.port().to_string());
                    host.show(html).map_err(anyhow::Error::msg)?;
                    self.advance(
                        if self.protocol_only {
                            Step::Protocol
                        } else {
                            Step::Inline
                        },
                        cx,
                    );
                }
            }
            Step::Protocol if pulses == 1 => {
                ensure!(
                    self.host
                        .as_ref()
                        .expect("running child")
                        .loaded()
                        .map_err(anyhow::Error::msg)?,
                    "script ran before load confirmation"
                );
                drop(self.host.take());
                self.advance(Step::Released, cx);
            }
            Step::Inline if pulses == 1 && visible == Some(true) => {
                ensure!(
                    self.host
                        .as_ref()
                        .expect("inline child")
                        .loaded()
                        .map_err(anyhow::Error::msg)?,
                    "script ran before frame load confirmation"
                );
                self.advance(Step::Expanded, cx);
            }
            Step::Expanded if pulses == 2 && visible == Some(true) => {
                self.advance(Step::Restored, cx)
            }
            Step::Restored if pulses == 3 && visible == Some(true) => {
                self.host.as_ref().expect("restored child").hide();
                self.advance(Step::Hidden, cx);
            }
            Step::Hidden if visible == Some(false) && elapsed >= Duration::from_millis(150) => {
                ensure!(pulses == 3, "hidden child sent an unexpected event");
                self.advance(Step::Resumed, cx);
            }
            Step::Resumed if pulses == 4 && visible == Some(true) => {
                drop(self.host.take());
                self.advance(Step::Released, cx);
            }
            Step::Released if visible.is_none() && elapsed >= Duration::from_millis(250) => {
                ensure!(
                    pulses == if self.protocol_only { 1 } else { 4 },
                    "late event after destruction"
                );
                report(
                    Step::Released,
                    "pass",
                    if self.protocol_only {
                        "protocol only, no TCP connections or UDP datagrams"
                    } else {
                        "no TCP connections or UDP datagrams"
                    },
                );
                return Ok(true);
            }
            _ => {}
        }
        Ok(false)
    }
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let wide = matches!(self.step, Step::Expanded | Step::Resumed);
        let mut surface = div().size_full().bg(rgb(0xf5f5f5)).p(px(20.));
        if let Some(host) = &self.host
            && !matches!(self.step, Step::Hidden)
        {
            surface = surface.child(
                div()
                    .w(px(if wide { 560. } else { 320. }))
                    .h(px(200.))
                    .child(host.element()),
            );
        }
        surface
    }
}

pub(crate) fn run() -> Result<()> {
    // The UI thread may be inside a native constructor. Bound even that case.
    let (stop, watchdog) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("page probe timeout".into())
        .spawn(move || {
            if matches!(
                watchdog.recv_timeout(Duration::from_secs(25)),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            ) {
                report(Step::Window, "timeout", "native event loop did not finish");
                std::process::exit(124);
            }
        })?;
    let probe = Probe::new()?;
    let passed = Rc::new(Cell::new(false));
    let complete = passed.clone();
    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(640.), px(320.)), cx);
        let opening = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |_, cx| cx.new(|_| probe),
        );
        cx.activate(true);
        cx.spawn(async move |cx| {
            let mut step = Step::Window;
            let result: Result<()> = async {
                let handle = opening.await?;
                let (mut window, counter) =
                    handle.update(cx, |probe, w, cx| (w.to_async(cx), probe.pulses.clone()))?;
                let host = PageHost::open(&mut window, None, move || {
                    counter.set(counter.get().saturating_add(1))
                })
                .map_err(anyhow::Error::msg)?;
                handle.update(cx, |probe, _, cx| {
                    probe.observe = Some(host.observe_child());
                    probe.host = Some(host);
                    cx.notify();
                })?;
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(50))
                        .await;
                    let done = handle.update(cx, |probe, _, cx| {
                        step = probe.step;
                        probe.tick(cx)
                    })??;
                    if done {
                        return Ok(());
                    }
                }
            }
            .await;
            if let Err(error) = result {
                report(step, "fail", &error.to_string());
                // AppKit's normal application termination exits with zero.
                std::process::exit(1);
            }
            complete.set(true);
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
    let _ = stop.send(());
    if !passed.get() {
        return Err(anyhow!("page probe window exited before completion"));
    }
    Ok(())
}
