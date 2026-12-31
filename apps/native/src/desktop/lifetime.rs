//! Make the first interactive frame and the final admission check explicit.
use super::*;
mod quit;
use bytebite_code_native_client::app_updates::Restart;
use quit::QuitRisks;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Phase {
    #[default]
    Open,
    Confirming,
    Finishing,
    Restarting,
}

impl Phase {
    pub(super) fn finishing(self) -> bool {
        matches!(self, Self::Finishing | Self::Restarting)
    }
}

enum Exit {
    Quit,
    Restart(bytebite_code_native_client::host::IdleRestart),
}

impl Desktop {
    // A confirmation can still be cancelled. Once cleanup starts neither
    // a launch, a Dock click nor a late notification may revive the window.
    pub(crate) fn reopen(&self, window: &mut Window, cx: &mut Cx) {
        if self.close_phase.finishing() {
            return;
        }
        self.notifications.clear();
        cx.activate(true);
        window.activate_window();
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
        for peer in self.mounted_readers() {
            peer.update(cx, |view, cx| view.set_window_visible(visible, cx));
        }
        if visible {
            if let Some(details) = &self.details {
                let active = self.state(cx).active;
                details.update(cx, |view, cx| view.resume_tasks(active, cx));
            }
            cx.notify();
        } else {
            self.sidebar.update(cx, |s, _| s.sidebar_clock = None);
            self.sidebar
                .update(cx, |rail, cx| rail.sync_activity_computers(false, cx));
            self.pages.update(cx, |pages, _| pages.cover());
        }
    }

    /// Focus loss is not the same as hiding the window: both watches and the
    /// account polls must stop reading while another app owns the foreground.
    pub(super) fn sync_window_active(&mut self, active: bool, cx: &mut Cx) {
        let changed = self.usage_watch.active != active;
        self.usage_watch.active = active;
        if changed {
            self.sync_usage_watch(cx);
        }
        self.preferences
            .update(cx, |prefs, cx| prefs.set_account_window_active(active, cx));
    }

    pub(crate) fn closing(&self) -> bool {
        self.close_phase != Phase::Open
    }

    fn set_close_phase(&mut self, phase: Phase, window: &Window, cx: &mut Cx) {
        self.close_phase = phase;
        self.submissions
            .update(cx, |s, _| s.set_closing(phase != Phase::Open));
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
            self.notices
                .show("Wait for sign-out to finish before quitting.".into(), cx);
            cx.notify();
            return false;
        }
        // Marked text reaches Draft only when the input commits it. Moving
        // focus for shutdown can blur the editor after the final risk check.
        if !hide
            && (self
                .tabs
                .values()
                .map(|view| view.read(cx))
                .any(|tab| tab.input.read(cx).is_composing())
                || self.composing_initial_side(cx))
        {
            self.notices.show(
                "Finish or cancel text composition before quitting.".into(),
                cx,
            );
            cx.notify();
            return false;
        }
        // Hiding keeps intake running, but Quit must wait for attachments to
        // finish so a late completion cannot land behind the quit decision.
        if !hide
            && self
                .tabs
                .values()
                .map(|view| view.read(cx))
                .any(|tab| tab.intake.busy())
        {
            self.notices.show(intake::QUIT_NOTICE.into(), cx);
            cx.notify();
            return false;
        }
        !self.state(cx).switching_peer
            && !self.importing()
            && self.state(cx).layout
                .keys()
                .into_iter()
                .all(|key| self.readers.contains(key) || self.can_leave_edits(key, cx))
            // Hiding keeps the transfer alive. Quit asks before abandoning it.
            && self.mounted_readers().all(|v| v.read(cx).can_hide())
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
            || self.model.read(cx).storage_unavailable()
        {
            return;
        }
        self.start_pending = false;
        let this = cx.weak_entity();
        window.on_next_frame(move |window, cx| {
            let _ = this.update(cx, |s, cx| {
                if window.is_visible() && !s.closing() && !s.model.read(cx).storage_unavailable() {
                    s.host.window_ready();
                } else {
                    s.start_pending = true;
                    cx.notify();
                }
            });
        });
    }

    pub(super) fn storage_notice(&self, cx: &Cx) -> Option<Div> {
        let storage = self.model.read(cx).snapshot.storage.as_ref()?;
        let message = storage.error.as_ref()?;
        let title = if storage.fault == Some(bytebite_code_contracts::StorageFault::WriteFailed) {
            "History is read-only. New work is paused."
        } else {
            "Could not open saved history."
        };
        let p = Palette::current(cx);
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
                .mounted_readers()
                .any(|p| p.read(cx).has_volatile_work(cx))
    }

    pub(crate) fn request_close(&mut self, quit: bool, window: &mut Window, cx: &mut Cx) {
        let hide = cfg!(target_os = "macos")
            && !quit
            && self
                .model
                .read(cx)
                .setting("general.keepRunning")
                .and_then(|v| v.as_bool())
                != Some(false);
        if self.closing() || !self.can_finish_close(hide, cx) {
            return;
        }
        self.responses
            .update(cx, |responses, _| responses.cancel_question_advances());
        for view in self.tabs.values() {
            let mut tab = view.as_mut(cx);
            tab.cancel_message_copies();
        }
        self.end_import(window, cx);
        if hide {
            if !self.flush_drafts(cx) {
                cx.notify();
                return;
            }
            self.scene
                .update(cx, |scene, cx| scene.suspend_until_activation(cx));
            self.sync_window_reads(false, cx);
            cx.hide();
            return;
        }
        self.confirm_quit(false, window, cx);
    }

    fn confirm_quit(&mut self, raced: bool, window: &mut Window, cx: &mut Cx) {
        let risks = self.quit_risks(raced, cx);
        let Some((title, detail, confirm)) = risks.prompt() else {
            return self.quit(risks, None, window, cx);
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
                    this.quit(risks, None, window, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn refuse_restart(&mut self, cx: &mut App) {
        self.app_updates.restart_refused();
        if let bytebite_code_native_client::app_updates::Phase::Failed(message) =
            self.app_updates.phase()
        {
            self.notices.first((*message).to_owned(), cx);
        }
    }

    pub(super) fn request_restart(&mut self, intent: Restart, window: &mut Window, cx: &mut Cx) {
        // Installing an update never grants consent to stop work or discard an edit.
        if self.closing()
            || self.restart_blocked(cx)
            || !self.can_finish_close(false, cx)
            || self.quit_risks(false, cx).prompt().is_some()
        {
            self.refuse_restart(cx);
            return;
        }
        self.quit(QuitRisks::default(), Some(intent), window, cx);
    }

    fn quit(
        &mut self,
        approved: QuitRisks,
        restart: Option<Restart>,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if self.closing() {
            return;
        }
        let previous = window.focused(cx);
        self.set_close_phase(Phase::Finishing, window, cx);
        self.focus.focus(window, cx);
        self.pages.update(cx, |pages, _| pages.clear());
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
                let updating = restart.is_some();
                if can_close && !changed {
                    if let Some(intent) = restart {
                        this.capture_frame(w, cx);
                        if !this.panel_store.unsaved()
                            && !this.restart_blocked(cx)
                            && this.flush_layout(cx)
                            && let Some(reserved) = host.reserve_restart(intent)
                        {
                            this.awake.end();
                            this.close_phase = Phase::Restarting;
                            return Some(Exit::Restart(reserved));
                        }
                    } else if approved.stop_work || host.reserve_idle_quit() {
                        return Some(Exit::Quit);
                    }
                }
                this.set_close_phase(Phase::Open, w, cx);
                if let Some(focus) = previous {
                    focus.focus(w, cx);
                }
                if updating {
                    this.refuse_restart(cx);
                } else if can_close {
                    this.confirm_quit(!changed, w, cx);
                }
                cx.notify();
                None
            });
            let Ok(Some(exit)) = ok else {
                return;
            };
            if let Exit::Restart(restart) = exit {
                if let Err(reason) = tokio::spawn(restart.finish())
                    .await
                    .unwrap_or_else(|_| Err("The update worker stopped.".into()))
                {
                    eprintln!("App update handoff failed. {reason}");
                    // The engine is closed. Leave only an explanation and a way out.
                    if let Ok(answer) = this.update_in(cx, |_, window, cx| {
                        window.prompt(
                            PromptLevel::Critical,
                            "Could not finish the update",
                            Some("Reopen the app and check for updates again."),
                            &[PromptButton::new("Close")],
                            cx,
                        )
                    }) {
                        let _ = answer.await;
                    }
                }
            } else {
                let _ = tokio::spawn(async move { host.shutdown().await }).await;
            }
            let _ = cx.update(|_, cx| crate::finish_quit(cx));
        })
        .detach();
        cx.notify();
    }
}
