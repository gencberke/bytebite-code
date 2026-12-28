//! Make the first interactive frame and the final admission check explicit.
use super::*;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Phase {
    #[default]
    Open,
    Confirming,
    Finishing,
}

impl Desktop {
    pub(super) fn closing(&self) -> bool {
        self.close_phase != Phase::Open
    }

    fn set_close_phase(&mut self, phase: Phase, cx: &mut Cx) {
        self.close_phase = phase;
        self.sync_usage_watch(cx);
        cx.notify();
    }

    // Recheck just before the irreversible admission lock as well as before
    // asking. A pending account operation can deliver a one-time code while
    // waiting for a panel receipt, even with all editors off screen.
    fn can_finish_close(&mut self, cx: &mut Cx) -> bool {
        !self.switching_peer
            && !self.importing()
            && self
                .layout
                .keys()
                .into_iter()
                .all(|key| self.allow_queue_close(key, cx))
            && self.peer.as_ref().is_none_or(|v| v.read(cx).can_close())
            && self
                .checkout
                .as_ref()
                .is_none_or(|v| v.read(cx).can_close())
            && self.preferences.read(cx).can_close()
    }

    pub(super) fn start_when_visible(&mut self, window: &mut Window, cx: &mut Cx) {
        if !self.start_pending
            || !window.is_visible()
            || self.closing()
            || self.storage_unavailable()
        {
            return;
        }
        self.start_pending = false;
        let this = cx.weak_entity();
        window.on_next_frame(move |window, cx| {
            let _ = this.update(cx, |s, cx| {
                if window.is_visible() && !s.closing() && !s.storage_unavailable() {
                    s.host.window_ready();
                } else {
                    s.start_pending = true;
                    cx.notify();
                }
            });
        });
    }

    pub(super) fn storage_unavailable(&self) -> bool {
        self.model
            .snapshot
            .storage
            .as_ref()
            .is_some_and(|s| s.error.is_some())
    }

    pub(super) fn storage_notice(&self, cx: &Cx) -> Option<Div> {
        let storage = self.model.snapshot.storage.as_ref()?;
        let message = storage.error.as_ref()?;
        let title = if storage.fault == Some(bytebite_code_contracts::StorageFault::WriteFailed) {
            "History is read-only. New work is paused."
        } else {
            "Could not open saved history."
        };
        let p = self.palette;
        Some(row().absolute().top(px(42.)).left(px(16.)).right(px(16.)).occlude()
            .bg(p.panel).p(px(12.)).gap(px(12.)).rounded(px(12.)).border_1().border_color(p.warning)
            .child(column().flex_1().gap(px(3.))
                .child(div().font_weight(FontWeight::MEDIUM).child(title))
                .child(caption(message.clone(),p))
                .child(caption("Check disk space and access to the profile folder, then reopen ByteBite Code.",p)))
            .child(button("quit-unavailable","Quit",p,cx,|s,w,cx|s.request_close(true,w,cx))))
    }

    fn flush_changed_drafts(&mut self) -> bool {
        for key in self.layout.keys() {
            if self.tabs[&key].saving.is_some() && !self.persist(key) {
                return false;
            }
        }
        true
    }

    fn has_remote_work(&self, cx: &Cx) -> bool {
        !self.remote_drafts.is_empty()
            || self
                .peer
                .as_ref()
                .is_some_and(|p| p.read(cx).has_volatile_work(cx))
    }

    pub(crate) fn request_close(&mut self, quit: bool, window: &mut Window, cx: &mut Cx) {
        if self.closing() || !self.can_finish_close(cx) {
            return;
        }
        self.end_import(window, cx);
        if cfg!(target_os = "macos")
            && !quit
            && self
                .model
                .setting("general.keepRunning")
                .and_then(|v| v.as_bool())
                != Some(false)
        {
            if !self.flush_drafts() {
                cx.notify();
                return;
            }
            self.pages.clear();
            self.scene.update(cx, |scene, cx| {
                scene.configure(&self.model.settings, self.palette.dark, false, cx)
            });
            self.usage_watch.visible = false;
            self.sync_usage_watch(cx);
            self.sync_activity_computers(false, cx);
            cx.hide();
            return;
        }
        self.confirm_quit(false, window, cx);
    }

    fn confirm_quit(&mut self, raced: bool, window: &mut Window, cx: &mut Cx) {
        let working = raced
            || self.host.engine.has_live_work()
            || self.host.remote.has_live_work()
            || self
                .tabs
                .values()
                .any(|tab| tab.sending.is_some() || tab.intake.busy());
        let unsaved = self.has_remote_work(cx);
        let (title, detail, confirm) = match (working, unsaved) {
            (false, false) => return self.quit(false, false, window, cx),
            (true, false) => (
                "Stop work and quit ByteBite Code?",
                "Running tasks will stop. Your saved sessions and drafts will remain.",
                "Stop and quit",
            ),
            (false, true) => (
                "Discard unsaved remote work and quit?",
                surfaces::REMOTE_LOSS,
                "Discard and quit",
            ),
            (true, true) => (
                "Stop running tasks, discard unsaved remote work and quit?",
                surfaces::REMOTE_LOSS,
                "Stop, discard and quit",
            ),
        };
        self.set_close_phase(Phase::Confirming, cx);
        let answer = window.prompt(
            PromptLevel::Warning,
            title,
            Some(detail),
            &[PromptButton::cancel("Cancel"), PromptButton::new(confirm)],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let stop = answer.await == Ok(1);
            let _ = this.update_in(cx, |this, window, cx| {
                this.set_close_phase(Phase::Open, cx);
                if stop && this.can_finish_close(cx) {
                    if !unsaved && this.has_remote_work(cx) {
                        this.confirm_quit(raced, window, cx);
                    } else {
                        this.quit(working, unsaved, window, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn quit(&mut self, stop_work: bool, discard_remote: bool, window: &mut Window, cx: &mut Cx) {
        if self.closing() {
            return;
        }
        if !self.flush_drafts() {
            cx.notify();
            return;
        }
        let previous = window.focused(cx);
        self.set_close_phase(Phase::Finishing, cx);
        self.focus.focus(window, cx);
        self.pages.clear();
        let host = self.host.clone();
        self.save_panels(cx);
        let waiting = self.panel_store.saving().then(|| {
            let (tx, rx) = async_channel::bounded(1);
            self.panel_drained = Some(tx);
            rx
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Some(rx) = waiting {
                let _ = tokio::time::timeout(Duration::from_secs(2), rx.recv()).await;
            }
            // Panel persistence may have taken a while. A remote admission
            // or newly parked edit during that wait needs its own decision.
            let ok = this.update_in(cx, |this, w, cx| {
                let local_pending = this
                    .tabs
                    .values()
                    .any(|t| t.sending.is_some() || t.intake.busy());
                if !this.can_finish_close(cx) || !this.flush_changed_drafts() {
                    this.set_close_phase(Phase::Open, cx);
                    if let Some(focus) = previous {
                        focus.focus(w, cx);
                    }

                    return false;
                }
                let new_remote = !discard_remote && this.has_remote_work(cx);
                if new_remote || (!stop_work && (local_pending || !host.reserve_idle_quit())) {
                    this.set_close_phase(Phase::Open, cx);
                    if let Some(focus) = previous {
                        focus.focus(w, cx);
                    }
                    this.confirm_quit(!new_remote, w, cx);
                    cx.notify();
                    return false;
                }
                true
            });
            if !matches!(ok, Ok(true)) {
                return;
            }
            let _ = tokio::spawn(async move { host.shutdown().await }).await;
            let _ = cx.update(|_, cx| cx.quit());
        })
        .detach();
        cx.notify();
    }
}
