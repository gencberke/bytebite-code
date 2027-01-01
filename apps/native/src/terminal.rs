//! A grant-scoped remote terminal. Merely showing the panel lists shells.
//! Opening, reattaching, pasting and ending a process require user actions.
mod connection;
mod keyboard;
mod mouse;
mod render;
mod selection;

use crate::{
    remote::{Peer, Remote},
    theme::Palette,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use bytebite_code_contracts::{
    RemoteIoActivity, RemoteIoCall as Call, RemoteIoReply as Reply, RemoteScope,
};
use connection::{Claim, Lease, Route};
use gpui::{prelude::*, *};
use gpui_component::input::{InputState, TextareaState};
use std::{collections::VecDeque, sync::Arc, time::Duration};

const INPUT: usize = 16 * 1024;
const OUTPUT: usize = 64 * 1024;
const PENDING: usize = 256 * 1024;
const HISTORY: usize = 3000;
/// How long a hidden window lets short output gather. The host keeps the last
/// 1 MiB for a reader, far more than such output fills in this time.
const UNSEEN: Duration = Duration::from_millis(100);
const INVALID: &str = "Unexpected terminal response. Reattach to check the shell.";

pub enum TerminalEvent {
    Close,
}
impl EventEmitter<TerminalEvent> for Terminal {}

pub struct Terminal {
    remote: Remote,
    peer: Peer,
    label: String,
    palette: Palette,
    session: Option<String>,
    generation: u64,
    shells: Vec<RemoteIoActivity>,
    busy: bool,
    error: Option<String>,
    name: Option<Entity<InputState>>,
    pane: Option<Pane>,
    focus: FocusHandle,
    hidden: bool,
    shown: Arc<tokio::sync::Notify>,
    visibility: Option<Subscription>,
    _keys: Subscription,
}

struct Pane {
    lease: Option<Lease>,
    label: String,
    parser: vt100::Parser,
    osc: OscFilter,
    acknowledged: Option<(u16, u16)>,
    gap: bool,
    ready: bool,
    exited: bool,
    confirm_close: bool,
    paste: Option<Entity<TextareaState>>,
    pending: VecDeque<u8>,
    sending: bool,
    resizing: bool,
    desired: (u16, u16),
    wheel: f32,
    mouse: mouse::Tracking,
    control: bool,
    selection: Option<selection::Selection>,
    resize_timer: Option<Task<()>>,
    paste_listener: Option<Subscription>,
}

// The std build of vte buffers OSC data until the terminator. Discard the
// ignored payload as it arrives so even an unterminated string stays bounded.
// Keep the introducer and terminator to preserve normal parser state.
#[derive(Default)]
struct OscFilter {
    escape: bool,
    discarding: bool,
}

impl OscFilter {
    fn retain(&mut self, byte: u8) -> bool {
        if self.discarding {
            if !matches!(byte, 0x07 | 0x18 | 0x1a | 0x1b) {
                return false;
            }
            self.discarding = false;
        }
        match byte {
            0x1b => self.escape = true,
            b']' if self.escape => {
                self.escape = false;
                self.discarding = true;
            }
            0x18 | 0x1a | 0x20..=0x7e => self.escape = false,
            _ => {}
        }
        true
    }
}

impl Pane {
    fn new(lease: Lease, label: String, fresh: bool) -> Self {
        Self {
            lease: Some(lease),
            label,
            parser: vt100::Parser::new(24, 80, HISTORY),
            osc: OscFilter::default(),
            acknowledged: fresh.then_some((80, 24)),
            ready: fresh,
            gap: false,
            exited: false,
            confirm_close: false,
            paste: None,
            pending: VecDeque::new(),
            sending: false,
            resizing: false,
            desired: (80, 24),
            wheel: 0.,
            mouse: mouse::Tracking::default(),
            control: false,
            selection: None,
            resize_timer: None,
            paste_listener: None,
        }
    }

    fn interactive(&self) -> bool {
        self.ready
            && !self.exited
            && self.lease.is_some()
            && !self.confirm_close
            && self.paste.is_none()
    }

    fn cancel_paste(&mut self) {
        self.paste_listener = None;
        self.paste = None;
    }

    fn discard_input(&mut self) {
        self.control = false;
        self.mouse = mouse::Tracking::default();
        self.resize_timer = None;
        self.pending.make_contiguous().fill(0);
        self.pending.clear();
        self.cancel_paste();
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        self.discard_input();
    }
}

async fn outcome<T>(task: tokio::task::JoinHandle<Result<T, String>>) -> Result<T, String> {
    task.await
        .map_err(|_| "The terminal request was interrupted.".to_string())?
}

impl Terminal {
    pub(crate) fn needs_connection(&self) -> bool {
        self.busy
            || self
                .pane
                .as_ref()
                .is_some_and(|pane| !pane.exited && pane.lease.is_some())
    }

    pub fn new(
        remote: Remote,
        peer: Peer,
        label: String,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            remote,
            peer,
            label,
            palette: p,
            session: None,
            generation: 0,
            shells: Vec::new(),
            busy: false,
            error: None,
            name: None,
            pane: None,
            focus: cx.focus_handle(),
            hidden: false,
            shown: Default::default(),
            visibility: None,
            _keys: Self::keys(cx),
        }
    }

    pub fn sync(
        &mut self,
        session_id: Option<&str>,
        online: bool,
        p: Palette,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.palette != p {
            self.palette = p;
            cx.notify();
        }
        let next = session_id
            .filter(|id| online && !id.is_empty() && self.peer.permits(RemoteScope::Terminal));
        if self.session.as_deref() != next {
            self.hide(cx);
            self.session = next.map(str::to_owned);
            self.refresh(cx);
        }
    }

    pub fn hide(&mut self, cx: &mut Context<Self>) {
        if self.session.take().is_none() {
            return;
        }
        self.generation += 1;
        self.name = None;
        self.pane = None;
        self.shells.clear();
        self.busy = false;
        self.error = None;
        cx.notify();
    }

    fn route(&self) -> Option<Route> {
        Some(Route {
            peer: self.peer.clone(),
            remote: self.remote.clone(),
            session: self.session.clone()?,
        })
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(route) = self.route() else { return };
        if self.busy || self.pane.is_some() {
            return;
        }
        self.busy = true;
        self.error = None;
        let generation = self.generation;
        let task = tokio::spawn(async move { route.list().await });
        cx.spawn(async move |this, cx| {
            let result = outcome(task).await;
            let _ = this.update(cx, |this, cx| {
                if generation != this.generation {
                    return;
                }
                this.busy = false;
                this.shells.clear();
                match result {
                    Ok(mut items) => {
                        items.sort_by(|a, b| a.label.cmp(&b.label).then(a.id.cmp(&b.id)));
                        this.shells = items;
                    }
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn connect(&mut self, id: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(route) = self.route() else { return };
        if self.busy || self.pane.is_some() {
            return;
        }
        let label = if let Some(id) = id {
            let Some(shell) = self.shells.iter().find(|s| s.id == id) else {
                return;
            };
            shell.label.clone()
        } else {
            let Some(name) = self.name.as_ref() else {
                return;
            };
            let text = name.read(cx).value();
            let name = text.trim();
            if name.chars().count() > 24 || name.chars().any(char::is_control) {
                self.error = Some("Use a shell name of up to 24 characters.".into());
                cx.notify();
                return;
            }
            if name.is_empty() {
                format!("Shell {}", self.shells.len() + 1)
            } else {
                name.to_owned()
            }
        };
        let claim = match Claim::take(&self.peer, &route.session) {
            Ok(claim) => claim,
            Err(error) => {
                self.error = Some(error);
                cx.notify();
                return;
            }
        };
        self.busy = true;
        self.generation += 1;
        self.error = None;
        let generation = self.generation;
        self.hidden = !window.is_visible();
        self.visibility = Some(
            cx.observe_window_visibility(window, |this, visibility, _, _| {
                this.hidden = !visibility.is_visible();
                this.shown.notify_one();
            }),
        );
        // Focus belongs to this explicit attach action. If it moves elsewhere
        // while waiting, do not steal it back when the reply arrives.
        self.focus = cx.focus_handle();
        self.focus.focus(window, cx);
        let fresh = id.is_none();
        let existing = id.map(str::to_owned);
        let name = label.clone();
        let task = tokio::spawn(async move { route.connect(claim, existing, name).await });
        cx.spawn(async move |this, cx| {
            let result = outcome(task).await;
            let _ = this.update(cx, |this, cx| {
                if generation != this.generation {
                    return;
                }
                this.busy = false;
                match result {
                    Ok(lease) => {
                        this.name = None;
                        this.pane = Some(Pane::new(lease, label, fresh));
                        this.stream(cx);
                    }
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn leave(&mut self, close: bool, cx: &mut Context<Self>) {
        if self.busy || self.pane.as_ref().is_none_or(|p| close && !p.confirm_close) {
            return;
        }
        self.generation += 1;
        self.error = None;
        self.shells.clear();
        let Some(lease) = self.pane.take().and_then(|mut p| p.lease.take()) else {
            self.refresh(cx);
            return;
        };
        self.busy = true;
        let generation = self.generation;
        // Stop queued writers before yielding to the worker that sends Detach.
        lease.stop_input();
        let task = tokio::spawn(async move { lease.leave(close).await });
        cx.spawn(async move |this, cx| {
            let result = outcome(task).await;
            let _ = this.update(cx, |this, cx| {
                if generation != this.generation {
                    return;
                }
                this.busy = false;
                match result {
                    Ok(()) => this.refresh(cx),
                    Err(error) => {
                        this.error = Some(format!(
                            "Shell change unconfirmed. {error} Refresh to check the shell."
                        ))
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn fail(&mut self, error: String, cx: &mut Context<Self>) {
        self.generation += 1;
        if let Some(p) = &mut self.pane {
            p.ready = false;
            p.confirm_close = false;
            p.discard_input();
            p.lease = None;
        }
        self.error = Some(format!(
            "{error} Pending input discarded. Reattach to check the shell."
        ));
        cx.notify();
    }

    fn stream(&mut self, cx: &mut Context<Self>) {
        let Some(lease) = self.pane.as_ref().and_then(|p| p.lease.as_ref()) else {
            return;
        };
        let target = lease.target.clone();
        let generation = self.generation;
        let mut live = self.pane.as_ref().is_some_and(|p| p.ready);
        let shown = self.shown.clone();
        cx.spawn(async move |this, cx| {
            let mut offset = 0;
            let mut limit = None;
            loop {
                let reader = target.clone();
                let result =
                    outcome(tokio::spawn(async move { reader.read(offset, live).await })).await;
                let next = this
                    .update(cx, |this, cx| {
                        if this.generation != generation {
                            return None;
                        }
                        let mut output = match result {
                            Ok(output) => output,
                            Err(error) => {
                                this.fail(error, cx);
                                return None;
                            }
                        };
                        let p = this.pane.as_mut()?;
                        let ceiling =
                            *limit.get_or_insert_with(|| output.offset.saturating_add(1024 * 1024));
                        if output.gap {
                            p.gap = true;
                            p.mouse = mouse::Tracking::default();
                            p.osc = OscFilter::default();
                            let (rows, cols) = p.parser.screen().size();
                            p.parser = vt100::Parser::new(rows, cols, HISTORY);
                        }
                        // The parser's default callbacks ignore clipboard, title,
                        // hyperlink, notification and other out-of-band requests.
                        let received = output.bytes.len();
                        output.bytes.retain(|byte| p.osc.retain(*byte));
                        if output.gap || !output.bytes.is_empty() {
                            p.selection = None;
                        }
                        let old = p.parser.screen().mouse_protocol_mode();
                        p.parser.process(&output.bytes);
                        if p.parser.screen().mouse_protocol_mode() != old {
                            p.mouse = mouse::Tracking::default();
                        }
                        offset = output.next;
                        if output.exited {
                            p.exited = true;
                            if let Some(lease) = &p.lease {
                                lease.stop_input();
                            }
                            p.ready = false;
                            p.discard_input();
                            cx.notify();
                            return None;
                        }
                        if !live && (received < OUTPUT || offset >= ceiling) {
                            live = true;
                            p.ready = true;
                            this.resize(cx);
                            cx.notify();
                        } else if !output.bytes.is_empty() || output.gap {
                            cx.notify();
                        }
                        Some(this.hidden && live && received < OUTPUT)
                    })
                    .ok()
                    .flatten();
                let Some(unseen) = next else {
                    break;
                };
                // Backpressure: at most one 64 KiB reply per frame and one
                // long poll outstanding. No retry or poll after a lost lease.
                let wait = if unseen {
                    UNSEEN
                } else {
                    Duration::from_millis(16)
                };
                let timer = cx.background_executor().timer(wait);
                tokio::select! {
                    _ = timer => {},
                    _ = shown.notified(), if unseen => {},
                }
            }
        })
        .detach();
    }

    fn enqueue(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        let Some(pane) = self.pane.as_mut().filter(|p| p.interactive()) else {
            return;
        };
        if bytes.is_empty() {
            return;
        }
        if pane.pending.len().saturating_add(bytes.len()) > PENDING {
            self.fail("Terminal input limit reached.".into(), cx);
            return;
        }
        // The echo repaints the grid. Input itself only shows when it leaves
        // a selection or the scrollback.
        if pane.selection.take().is_some() || pane.parser.screen().scrollback() > 0 {
            cx.notify();
        }
        pane.wheel = 0.;
        pane.parser.screen_mut().set_scrollback(0);
        pane.pending.extend(bytes);
        self.flush(cx);
    }

    fn flush(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self
            .pane
            .as_mut()
            .filter(|p| p.ready && !p.sending && !p.pending.is_empty())
        else {
            return;
        };
        let Some(lease) = &p.lease else { return };
        p.sending = true;
        let target = lease.target.clone();
        let data = p.pending.drain(..p.pending.len().min(INPUT)).collect();
        let generation = self.generation;
        let task = tokio::spawn(async move { target.input(data).await });
        cx.spawn(async move |this, cx| {
            let result = outcome(task).await;
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                if let Some(p) = this.pane.as_mut() {
                    p.sending = false;
                    if p.exited {
                        return;
                    }
                }
                match result {
                    Ok(()) => this.flush(cx),
                    Err(error) => this.fail(error, cx),
                }
            });
        })
        .detach();
    }

    fn measure(&mut self, generation: u64, size: (u16, u16), cx: &mut Context<Self>) {
        let Some(pane) = self
            .pane
            .as_mut()
            .filter(|p| !p.exited && p.lease.is_some())
        else {
            return;
        };
        if self.generation != generation || pane.desired == size {
            return;
        }
        pane.desired = size;
        // History needs the available width locally before the first live resize.
        if !pane.ready {
            pane.parser.screen_mut().set_size(size.1, size.0);
            pane.selection = None;
            cx.notify();
            return;
        }
        pane.resize_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(100))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.generation == generation {
                    this.resize(cx);
                }
            });
        }));
    }

    fn resize(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.pane.as_mut().filter(|p| p.ready && !p.resizing) else {
            return;
        };
        let Some(lease) = p.lease.as_ref() else {
            return;
        };
        let size = p.desired;
        if p.acknowledged == Some(size) {
            return;
        }
        let generation = self.generation;
        p.resizing = true;
        let target = lease.target.clone();
        let task = tokio::spawn(async move { target.resize(size).await });
        cx.spawn(async move |this, cx| {
            let result = outcome(task).await;
            let _ = this.update(cx, |this, cx| {
                if generation != this.generation {
                    return;
                }
                let Some(p) = this.pane.as_mut().filter(|p| !p.exited) else {
                    return;
                };
                p.resizing = false;
                if let Err(error) = result {
                    this.fail(error, cx);
                    return;
                }
                p.acknowledged = Some(size);
                p.selection = None;
                p.parser.screen_mut().set_size(size.1, size.0);
                this.resize(cx);
                cx.notify();
            });
        })
        .detach();
    }
}
