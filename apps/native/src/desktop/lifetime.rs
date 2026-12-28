//! Make the first interactive frame and the final admission check explicit.
use super::*;
mod quit;
use quit::QuitRisks;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Phase {
    #[default]
    Open,
    Confirming,
    Finishing,
}

impl Desktop {
    /// The workbench combines visible tabs, list labels and the cached
    /// projection into one wakeup. Unrelated renders leave its task alone.
    pub(super) fn sync_sidebar_clock(&mut self, deadline: i64, cx: &mut Cx) {
        if !self.usage_watch.visible || deadline == i64::MAX {
            self.sidebar_clock = None;
            return;
        }
        if self
            .sidebar_clock
            .as_ref()
            .is_some_and(|(at, _)| *at == deadline)
        {
            return;
        }
        let task = cx.spawn(async move |view, cx| {
            let delay = deadline
                .saturating_sub(chrono::Utc::now().timestamp_millis())
                .max(1);
            cx.background_executor()
                .timer(Duration::from_millis(delay as u64))
                .await;
            let _ = view.update(cx, |this, cx| {
                this.sidebar_clock = None;
                cx.notify();
            });
        });
        self.sidebar_clock = Some((deadline, task));
    }

    pub(super) fn sync_window_reads(&mut self, visible: bool, cx: &mut Cx) {
        if self.usage_watch.visible == visible {
            return;
        }
        self.usage_watch.visible = visible;
        self.sync_usage_watch(cx);
        self.preferences.update(cx, |prefs, cx| {
            prefs.set_account_window_visible(visible, cx)
        });
        if let Some(peer) = &self.peer {
            peer.update(cx, |view, cx| view.set_window_visible(visible, cx));
        }
        if visible {
            cx.notify();
        } else {
            self.sidebar_clock = None;
            self.sync_activity_computers(false, cx);
            self.pages.clear();
        }
    }

    pub(super) fn closing(&self) -> bool {
        self.close_phase != Phase::Open
    }

    fn set_close_phase(&mut self, phase: Phase, window: &Window, cx: &mut Cx) {
        self.close_phase = phase;
        if self.closing() {
            self.recovery.cancel_wait();
        } else {
            // A cancelled prompt or a rejected final close check can leave
            // the window offline. Re-arm a delay, not an immediate attempt.
            self.schedule_reconnect(window, cx);
            // Confirmation also passes through Open on the way to Quit.
            // Only reconcile a drained queue if the editor stays open.
            cx.defer_in(window, |this, _, cx| this.flush_selection(cx));
        }
        self.sync_usage_watch(cx);
        cx.notify();
    }

    // Recheck just before the irreversible admission lock as well as before
    // asking. A pending account operation can deliver a one-time code while
    // waiting for a panel receipt, even with all editors off screen.
    pub(super) fn can_finish_close(&mut self, hide: bool, cx: &mut Cx) -> bool {
        if !hide && self.preferences.read(cx).signing_out() {
            self.notice = Some("Wait for sign-out to finish before quitting.".into());
            cx.notify();
            return false;
        }
        // Hiding keeps intake running, but Quit must wait for attachments to
        // finish so a late completion cannot land behind the quit decision.
        if !hide && self.tabs.values().any(|tab| tab.intake.busy()) {
            self.notice = Some("Wait for attachments to finish before quitting.".into());
            cx.notify();
            return false;
        }
        !self.switching_peer
            && !self.importing()
            && self
                .layout
                .keys()
                .into_iter()
                .all(|key| self.allow_queue_close(key, cx))
            // Hiding keeps the transfer alive. Quit asks before abandoning it.
            && self.peer.as_ref().is_none_or(|v| v.read(cx).can_hide())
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

    fn has_remote_work(&self, cx: &Cx) -> bool {
        !self.remote_drafts.is_empty()
            || self
                .peer
                .as_ref()
                .is_some_and(|p| p.read(cx).has_volatile_work(cx))
    }

    pub(crate) fn request_close(&mut self, quit: bool, window: &mut Window, cx: &mut Cx) {
        let hide = cfg!(target_os = "macos")
            && !quit
            && self
                .model
                .setting("general.keepRunning")
                .and_then(|v| v.as_bool())
                != Some(false);
        if self.closing() || !self.can_finish_close(hide, cx) {
            return;
        }
        self.responses.cancel_question_advances();
        for tab in self.tabs.values_mut() {
            tab.cancel_message_copies();
        }
        self.end_import(window, cx);
        if hide {
            if !self.flush_drafts() {
                cx.notify();
                return;
            }
            self.scene.update(cx, |scene, cx| {
                scene.configure(&self.model.settings, self.palette.dark, false, cx)
            });
            self.sync_window_reads(false, cx);
            cx.hide();
            return;
        }
        self.confirm_quit(false, window, cx);
    }

    fn confirm_quit(&mut self, raced: bool, window: &mut Window, cx: &mut Cx) {
        let risks = self.quit_risks(raced, cx);
        let Some((title, detail, confirm)) = risks.prompt() else {
            return self.quit(risks, window, cx);
        };
        self.set_close_phase(Phase::Confirming, window, cx);
        let answer = window.prompt(
            PromptLevel::Warning,
            title,
            Some(&detail),
            &[PromptButton::cancel("Cancel"), PromptButton::new(confirm)],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let confirmed = answer.await == Ok(1);
            let _ = this.update_in(cx, |this, window, cx| {
                this.set_close_phase(Phase::Open, window, cx);
                if confirmed && this.can_finish_close(false, cx) {
                    this.quit(risks, window, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn quit(&mut self, approved: QuitRisks, window: &mut Window, cx: &mut Cx) {
        if self.closing() {
            return;
        }
        let previous = window.focused(cx);
        self.set_close_phase(Phase::Finishing, window, cx);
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
                let can_close = this.can_finish_close(false, cx);
                let changed = can_close && !approved.permits(&this.quit_risks(false, cx));
                // Reserving admission is irreversible. All draft and panel
                // checks must finish first, including after a discard prompt.
                let raced =
                    can_close && !changed && !approved.stop_work && !host.reserve_idle_quit();
                if !can_close || changed || raced {
                    this.set_close_phase(Phase::Open, w, cx);
                    if let Some(focus) = previous {
                        focus.focus(w, cx);
                    }
                    if changed || raced {
                        this.confirm_quit(raced, w, cx);
                    }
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
