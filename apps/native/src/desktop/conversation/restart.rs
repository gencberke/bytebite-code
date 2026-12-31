//! The engine owns both wakeups. A presentation timer can only redraw a notice.
use super::*;
use bytebite_code_contracts::ProviderUpdateState;
use bytebite_code_native::submissions::restarts::{Choice, Offer, Target};

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn countdown(at: f64, now: i64) -> (i64, Option<i64>) {
    let left = (at.ceil() as i64).saturating_sub(now).max(0);
    let seconds = left / 1000 + i64::from(left % 1000 != 0);
    (seconds, (seconds > 0).then(|| now + (left - 1) % 1000 + 1))
}

fn continuing(at: f64, now: i64) -> String {
    match countdown(at, now).0 {
        0 => "Continuing…".into(),
        seconds => format!("Continuing in {seconds}s"),
    }
}

struct Refresh {
    _task: Task<()>,
}

fn refresh_at<V: 'static>(name: String, at: i64, window: &mut Window, cx: &mut Context<V>) {
    if !window.is_visible() {
        return;
    }
    let delay = Duration::from_millis(at.saturating_sub(now_ms()).max(1) as u64);
    let desktop = cx.weak_entity();
    window.use_keyed_state(
        format!("{name}-{at}"),
        cx,
        move |window, cx: &mut Context<Refresh>| Refresh {
            _task: cx.spawn_in(window, async move |_, cx| {
                cx.background_executor().timer(delay).await;
                let _ = desktop.update_in(cx, |_, w, cx| {
                    if w.is_visible() {
                        cx.notify();
                    }
                });
            }),
        },
    );
}

/// Send a choice if the offer the user reviewed is still the current one.
fn send<V: 'static>(
    submissions: &Entity<Submissions>,
    target: &Target,
    current: Option<Target>,
    choice: Choice,
    cx: &mut Context<V>,
) {
    let command = current.and_then(|current| target.command(&current, choice, now_ms()));
    let Some(command) = command else {
        return;
    };
    let token = command.id().to_owned();
    if submissions.send(Purpose::Restart, command, cx) {
        submissions.update(cx, |s, _| s.restarts.begin(token, target.clone()));
    }
}

fn choice_button<V: 'static>(
    name: String,
    label: &'static str,
    enabled: bool,
    p: Palette,
    cx: &Context<V>,
    choose: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> AnyElement {
    if !enabled {
        return caption(label, p)
            .opacity(0.65)
            .px(px(9.))
            .into_any_element();
    }
    button(name, label, p, cx, choose)
        .border_1()
        .border_color(p.border)
        .into_any_element()
}

impl Conversation {
    fn recovery_target(&self, cx: &App) -> Option<Target> {
        let control = self.control()?;
        let turn = control.latest_turn.as_ref()?;
        if self.archive.is_some()
            || self.opening.is_some()
            || control.summary.archive.is_some()
            || self.session.as_ref() != Some(&control.session_id)
            || control.session_id != turn.session_id
            || control.summary.id != turn.session_id
        {
            return None;
        }
        let offer = match turn.status {
            TurnStatus::Interrupted if !control.runtime_present => {
                let offer = control
                    .restart_continuation
                    .as_ref()
                    .filter(|r| r.turn_id == turn.id)?;
                Offer::Restart(offer.clone())
            }
            TurnStatus::Failed if turn.limit.is_some() => {
                let limit = control
                    .summary
                    .limit
                    .as_deref()
                    .filter(|l| l.turn_id == turn.id)?;
                Offer::Limit(
                    limit.clone(),
                    turn.settled_at_ms.unwrap_or(turn.started_at_ms),
                )
            }
            _ => return None,
        };
        let target = Target {
            epoch: control.epoch.clone(),
            session: turn.session_id.clone(),
            offer,
        };
        target
            .current(self.services.model.read(cx))
            .then_some(target)
    }

    fn recovery_enabled(&self, target: &Target, choice: Choice, cx: &App) -> bool {
        let submissions = self.services.submissions.read(cx);
        if !submissions.can_recover(target) {
            return false;
        }
        if choice == Choice::Cancel {
            return true;
        }
        let Some(row) = self.summary(cx) else {
            return false;
        };
        self.sending.is_none()
            && !self.uncertain
            && self.pending_branch.is_none()
            && row.continuation_unavailable_reason.is_none()
            && submissions.configuration.blocked(Some(&row.id)).is_none()
            && (choice != Choice::Schedule || row.side_chat_parent_id.is_none())
            && !self
                .services
                .model
                .read(cx)
                .snapshot
                .provider_updates
                .entries
                .iter()
                .any(|entry| {
                    entry.provider_instance == row.provider_instance
                        && entry.state == ProviderUpdateState::Updating
                })
    }

    fn run_recovery(&mut self, target: &Target, choice: Choice, cx: &mut ViewCx) {
        let state = self.state(cx);
        if !self.recovery_enabled(target, choice, cx)
            || state.covered()
            || state.attachment
            || !self.visible_conversation(cx)
            || self.pages.read(cx).is_expanded()
        {
            return;
        }
        let current = self.recovery_target(cx);
        send(&self.services.submissions, target, current, choice, cx);
        self.changed(cx);
    }

    pub(super) fn recovery_notice(
        &self,
        turn: &TurnOverview,
        w: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<Div> {
        let key = self.key;
        if !(turn.status == TurnStatus::Interrupted
            || turn.status == TurnStatus::Failed && turn.limit.is_some())
        {
            return None;
        }
        let target = self.recovery_target(cx)?;
        let p = Palette::current(cx);
        let now = now_ms();
        let mut body = column().gap(px(5.)).w_full();
        let mut controls = row().flex_wrap().gap(px(6.));
        let button = |choice: Choice, label: &'static str| {
            choice_button(
                format!("recovery-{:?}-{}-{label}", Some(key), target.session),
                label,
                self.recovery_enabled(&target, choice, cx) && target.permits(choice, now_ms()),
                p,
                cx,
                {
                    let target = target.clone();
                    move |this: &mut Self, _, cx| this.run_recovery(&target, choice, cx)
                },
            )
        };
        match &target.offer {
            Offer::Restart(r) if r.turn_id == turn.id && turn.session_id == target.session => {
                body = body
                    .child(
                        div()
                            .text_color(p.warning)
                            .child("This turn was interrupted when ByteBite Code closed."),
                    )
                    .child(caption(r.reason.clone(), p));
                if let Some(at) = r.auto_continue_at {
                    body = body.child(continuing(at, now));
                    controls = controls
                        .child(button(Choice::Resume, "Continue now"))
                        .child(button(Choice::Cancel, "Cancel"));
                } else if r.can_continue {
                    controls = controls.child(button(Choice::Resume, "Continue"));
                }
            }
            Offer::Limit(l, _) if l.turn_id == turn.id && turn.session_id == target.session => {
                let summary = self.summary(cx)?;
                let armed = l.auto_resume_at_ms.is_some();
                let paused = summary.queue.paused && !summary.queue.entries.is_empty();
                let label = match (paused, armed) {
                    (true, true) => "Resume turn now",
                    (true, false) => "Resume turn",
                    (false, true) => "Resume now",
                    (false, false) => "Resume",
                };
                let reset = l
                    .auto_resume_at_ms
                    .or(l.resets_at_ms)
                    .or(turn.limit.as_ref()?.resets_at_ms);
                let line = reset
                    .and_then(|at| chrono::DateTime::from_timestamp_millis(at as i64))
                    .map(|at| {
                        let verb = if armed {
                            "Resumes"
                        } else if at.timestamp_millis() > now {
                            "Resets"
                        } else {
                            "Reset"
                        };
                        format!(
                            "{verb} at {}.",
                            at.with_timezone(&chrono::Local).format("%b %-d, %Y, %H:%M")
                        )
                    })
                    .unwrap_or_else(|| "Reset time unknown.".into());
                body = body.child(caption(format!("Usage limit reached. {line}"), p));
                if let Some(reason) = &l.obstacle {
                    body = body.child(caption(
                        format!("Could not resume automatically: {reason}"),
                        p,
                    ));
                }
                controls = controls.child(button(Choice::Resume, label));
                if armed {
                    controls = controls.child(button(Choice::Cancel, "Cancel"));
                } else if target.permits(Choice::Schedule, now)
                    && summary.side_chat_parent_id.is_none()
                {
                    controls = controls.child(button(Choice::Schedule, "Resume at reset"));
                }
                if !armed && let Some(at) = reset.filter(|at| *at > now as f64) {
                    refresh_at(format!("limit-reset-{key}"), at.ceil() as i64, w, cx);
                }
            }
            _ => return None,
        }
        Some(body.child(controls))
    }
}
impl Desktop {
    fn cancel_restart(&mut self, target: &Target, cx: &mut Cx) {
        if self.submissions.read(cx).can_recover(target) && target.current(self.model.read(cx)) {
            let current = Some(target.clone());
            send(&self.submissions, target, current, Choice::Cancel, cx);
        }
    }

    pub(in crate::desktop) fn restart_alert(&mut self, w: &mut Window, cx: &mut Cx) -> Option<Div> {
        self.submissions.update(cx, |submissions, cx| {
            submissions.restarts.retain_current(self.model.read(cx))
        });
        if self.closing()
            || !self.submissions.read(cx).online
            || self
                .model
                .read(cx)
                .snapshot
                .restart_continuations
                .is_empty()
        {
            return None;
        }
        let p = Palette::current(cx);
        let now = now_ms();
        let mut next = None;
        let mut rows = column()
            .id("restart-alerts")
            .max_h(px((w.viewport_size().height.as_f32() * 0.28).max(44.)))
            .overflow_y_scroll()
            .gap(px(4.));
        let mut count = 0;
        for offer in &self.model.read(cx).snapshot.restart_continuations {
            let Some(at) = offer.auto_continue_at else {
                continue;
            };
            let target = Target {
                epoch: self.model.read(cx).snapshot.epoch.clone(),
                session: offer.session_id.clone(),
                offer: Offer::Restart(offer.clone()),
            };
            if !target.current(self.model.read(cx)) {
                continue;
            }
            let summary = self.model.read(cx).session(&target.session)?;
            count += 1;
            next = next.into_iter().chain(countdown(at, now).1).min();
            let title = if summary.title.is_empty() {
                "Untitled session".to_owned()
            } else {
                summary.title.clone()
            };
            let open = if self.can_select_tab(cx) {
                let shown = target.clone();
                action(
                    format!("open-restart-{}", target.session),
                    format!("Open {title}"),
                    p,
                    cx,
                    move |this, w, cx| {
                        if this.can_select_tab(cx) && shown.current(this.model.read(cx)) {
                            this.pages.update(cx, |pages, _| pages.collapse());
                            this.open(Some(shown.session.clone()), true, w, cx);
                        }
                    },
                )
                .flex_1()
                .min_w_0()
                .px(px(4.))
                .child(div().truncate().child(title))
                .into_any_element()
            } else {
                fill().truncate().child(title).into_any_element()
            };
            rows = rows.child(
                row()
                    .flex_shrink_0()
                    .gap(px(6.))
                    .child(open)
                    .child(caption(continuing(at, now), p))
                    .child(choice_button(
                        format!("recovery-None-{}-Cancel", target.session),
                        "Cancel",
                        self.submissions.read(cx).can_recover(&target)
                            && target.permits(Choice::Cancel, now_ms()),
                        p,
                        cx,
                        move |this: &mut Self, _, cx| this.cancel_restart(&target, cx),
                    )),
            );
        }
        if count == 0 {
            return None;
        }
        if let Some(at) = next {
            refresh_at("restart-countdown".into(), at, w, cx);
        }
        Some(
            panel(p)
                .absolute()
                .top(px(44.))
                .right(px(12.))
                .occlude()
                .p(px(10.))
                .w(px((w.viewport_size().width.as_f32() - 24.).clamp(0., 460.)))
                .child(div().text_color(p.warning).child(format!(
                    "Continuing interrupted work on this computer ({count})"
                )))
                .child(rows),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::countdown;

    #[test]
    fn countdown_only_requests_redraws_at_second_boundaries_and_stops_at_zero() {
        assert_eq!(countdown(10_450., 450), (10, Some(1450)));
        assert_eq!(countdown(10_450., 1449), (10, Some(1450)));
        assert_eq!(countdown(10_450., 1450), (9, Some(2450)));
        assert_eq!(countdown(10_450., 10450), (0, None));
        assert_eq!(countdown(10_450., 11450), (0, None));
    }
}
