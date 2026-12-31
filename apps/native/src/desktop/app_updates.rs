//! Application releases and provider installations share only a popover.
//! There is no release timer, transport or installer in a private build.
use super::*;
use bytebite_code_native_client::app_updates::{CHANNEL, Channel, Job, Phase, Step};

impl Desktop {
    pub(super) fn observe_app_channel(&mut self, window: &Window, cx: &mut Cx) {
        let saved = Channel::saved(self.model.read(cx).setting(CHANNEL));
        if let Some(job) = self.app_updates.observe(saved) {
            self.run_update(job, window, cx);
        }
    }

    fn run_update(&self, job: Job, window: &Window, cx: &mut Cx) {
        cx.spawn_in(window, async move |desktop, cx| {
            let completed = cx
                .background_executor()
                .spawn(async move { job.run() })
                .await;
            let _ = desktop.update_in(cx, |this, window, cx| {
                match this.app_updates.finish(completed) {
                    Step::Done => {}
                    Step::Recheck(job) => this.run_update(job, window, cx),
                    Step::Restart(intent) => this.request_restart(intent, window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn restart_blocked(&self, cx: &Cx) -> bool {
        !self.submissions.read(cx).online
            || self.status_requests.read(cx).updating()
            || self.preferences.read(cx).saving_channel()
            || self
                .model
                .read(cx)
                .snapshot
                .provider_updates
                .entries
                .iter()
                .any(|entry| entry.state == bytebite_code_contracts::ProviderUpdateState::Updating)
    }

    pub(super) fn app_update_row(&self, p: Palette, cx: &Cx) -> Div {
        let phase = self.app_updates.phase();
        let status = match phase {
            Phase::Idle => None,
            Phase::Checking => Some("Checking for app updates…".into()),
            Phase::Available(offer) => Some(format!("Version {} available", offer.version)),
            Phase::Current => Some("No newer app version on this channel.".into()),
            Phase::Failed(reason) => Some((*reason).to_owned()),
            Phase::Downloading => Some("Downloading and verifying before restart…".into()),
        };
        let offer = match phase {
            Phase::Available(offer) => Some(offer.clone()),
            _ => None,
        };
        let notes = offer.clone();
        let mut header = row()
            .h(px(26.))
            .gap_2()
            .text_size(px((p.ui_size - 2.).max(10.)))
            .child(div().font_weight(FontWeight::MEDIUM).child("ByteBite Code"))
            .child(caption(env!("CARGO_PKG_VERSION"), p));
        if self.app_updates.busy() {
            header = header.child(
                div()
                    .ml_auto()
                    .child(mark("rotate-cw", 16., p.muted).opacity(0.5)),
            );
        } else {
            header = header.child(
                icon(
                    "check-app-updates",
                    "Check for app updates",
                    "rotate-cw",
                    p,
                    cx,
                    |this, window, cx| {
                        if this.state(cx).popover != Some(Popover::Updates) || this.closing() {
                            return;
                        }
                        if let Some(job) = this.app_updates.check() {
                            this.run_update(job, window, cx);
                        }
                        cx.notify();
                    },
                )
                .ml_auto(),
            );
        }
        let mut actions = row().justify_between().gap_2().child(
            button(
                "whats-new",
                "What's New?",
                p,
                cx,
                move |this, window, cx| {
                    if this.dismiss(cx) {
                        Preferences::open_update_notes(
                            Palette::current(cx),
                            notes.clone(),
                            window,
                            cx,
                        );
                    }
                },
            )
            .px_3()
            .text_color(p.accent)
            .font_weight(FontWeight::MEDIUM),
        );
        if let Some(shown) = offer {
            if self.restart_blocked(cx) {
                actions = actions.child(caption("Update & restart", p).opacity(0.5));
            } else {
                actions = actions.child(
                    button(
                        "install-app-update",
                        "Update & restart",
                        p,
                        cx,
                        move |this, window, cx| {
                            if this.state(cx).popover != Some(Popover::Updates) || this.closing() {
                                return;
                            }
                            let busy = this.restart_blocked(cx);
                            if let Some(job) = this.app_updates.download(&shown, busy) {
                                this.run_update(job, window, cx);
                                cx.notify();
                            }
                        },
                    )
                    .px_2()
                    .bg(p.accent)
                    .text_color(p.accent_text),
                );
            }
        }
        column()
            .flex_shrink_0()
            .px_3()
            .py_1p5()
            .gap_1()
            .border_b_1()
            .border_color(p.border)
            .child(header)
            .when_some(status, |row, text| row.child(caption(text, p)))
            .child(actions)
    }
}
