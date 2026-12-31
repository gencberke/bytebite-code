//! The engine owns both wakeups. A presentation timer can only redraw a notice.
use super::*;
use bytebite_code_contracts::{ProviderUpdateState, RestartContinuation, SessionLimit};

#[derive(Clone, PartialEq)]
enum Offer {
    Restart(RestartContinuation),
    Limit(SessionLimit, f64),
}

#[derive(Clone, PartialEq)]
pub(in crate::desktop) struct Target {
    epoch: String,
    session: String,
    offer: Offer,
}

#[derive(Clone, Copy, PartialEq)]
pub(in crate::desktop) enum Choice {
    Resume,
    Schedule,
    Cancel,
}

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

impl Target {
    fn current(&self, model: &Model) -> bool {
        let snapshot = &model.snapshot;
        if self.epoch != snapshot.epoch
            || snapshot.runtime_recovery_error.is_some()
            || snapshot.storage.as_ref().is_some_and(|s| s.error.is_some())
        {
            return false;
        }
        let Some(row) = model.session(&self.session).filter(|r| r.archive.is_none()) else {
            return false;
        };
        match &self.offer {
            Offer::Restart(offer) => {
                row.latest_turn_status == TurnStatus::Interrupted
                    && offer.session_id == self.session
                    && snapshot.restart_continuations.contains(offer)
            }
            Offer::Limit(limit, _) => {
                row.latest_turn_status == TurnStatus::Failed && row.limit.as_deref() == Some(limit)
            }
        }
    }

    fn permits(&self, choice: Choice, now: i64) -> bool {
        match (&self.offer, choice) {
            (Offer::Restart(r), Choice::Resume) => {
                r.can_continue && r.auto_continue_at.is_none_or(|at| at > now as f64)
            }
            (Offer::Restart(r), Choice::Cancel) => r.auto_continue_at.is_some(),
            (Offer::Restart(_), Choice::Schedule) => false,
            (Offer::Limit(_, _), Choice::Resume) => true,
            (Offer::Limit(l, _), Choice::Cancel) => l.auto_resume_at_ms.is_some(),
            (Offer::Limit(l, settled), Choice::Schedule) => {
                l.auto_resume_at_ms.is_none()
                    && l.resets_at_ms
                        .is_some_and(|at| at > *settled && at > now as f64)
            }
        }
    }

    fn command(&self, current: &Target, choice: Choice, now: i64) -> Option<Command> {
        if self != current || !self.permits(choice, now) {
            return None;
        }
        let session_id = self.session.clone();
        let command_id = id();
        Some(match (&self.offer, choice) {
            (Offer::Restart(r), Choice::Resume) => Command::ContinueInterruptedTurn {
                command_id,
                session_id,
                turn_id: r.turn_id.clone(),
            },
            (Offer::Restart(r), Choice::Cancel) => Command::CancelRestartContinuation {
                command_id,
                session_id,
                turn_id: r.turn_id.clone(),
            },
            (Offer::Restart(_), Choice::Schedule) => return None,
            (Offer::Limit(l, _), Choice::Resume) => Command::ResumeLimitedTurn {
                command_id,
                session_id,
                turn_id: l.turn_id.clone(),
            },
            (Offer::Limit(l, _), _) => Command::SetLimitAutoResume {
                command_id,
                session_id,
                turn_id: l.turn_id.clone(),
                enabled: choice == Choice::Schedule,
            },
        })
    }
}

#[derive(Default)]
pub(in crate::desktop) struct Restarts {
    pending: HashMap<String, Target>,
}

impl Restarts {
    fn busy(&self, target: &Target) -> bool {
        self.pending.values().any(|p| p == target)
    }

    // An acceptance can precede the engine update. Keep both surfaces locked
    // until the reviewed state changes. A refusal allows a fresh click.
    pub(in crate::desktop) fn receipt(
        &mut self,
        token: &str,
        result: &Result<CommandReceipt, String>,
    ) {
        if !matches!(result, Ok(r) if r.accepted && r.command_id == token) {
            self.pending.remove(token);
        }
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

impl Desktop {
    pub(super) fn recovery_target(&self, key: TabId, cx: &App) -> Option<Target> {
        let tab = self.tab(key, cx)?;
        let control = tab.control()?;
        let turn = control.latest_turn.as_ref()?;
        if tab.archive.is_some()
            || tab.opening.is_some()
            || control.summary.archive.is_some()
            || tab.session.as_ref() != Some(&control.session_id)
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
        target.current(self.model.read(cx)).then_some(target)
    }

    pub(super) fn recovery_enabled(
        &self,
        key: Option<TabId>,
        target: &Target,
        choice: Choice,
        cx: &App,
    ) -> bool {
        if !self.submissions.read(cx).online || self.closing() || self.restarts.busy(target) {
            return false;
        }
        if choice == Choice::Cancel {
            return true;
        }
        let Some(key) = key else {
            return false;
        };
        let Some(row) = self.summary(key, cx) else {
            return false;
        };
        let tab = self.tabs[&key].read(cx);
        tab.sending.is_none()
            && !tab.uncertain
            && tab.pending_branch.is_none()
            && row.continuation_unavailable_reason.is_none()
            && self
                .submissions
                .read(cx)
                .configuration
                .blocked(Some(&row.id))
                .is_none()
            && (choice != Choice::Schedule || row.side_chat_parent_id.is_none())
            && !self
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

    fn recovery_button(
        &self,
        key: Option<TabId>,
        target: &Target,
        choice: Choice,
        label: &'static str,
        cx: &Cx,
    ) -> AnyElement {
        let p = Palette::current(cx);
        if !self.recovery_enabled(key, target, choice, cx) || !target.permits(choice, now_ms()) {
            return caption(label, p)
                .opacity(0.65)
                .px(px(9.))
                .into_any_element();
        }
        let target = target.clone();
        let name = format!("recovery-{key:?}-{}-{label}", target.session);
        button(name, label, p, cx, move |this, _, cx| {
            this.run_recovery(key, &target, choice, cx)
        })
        .border_1()
        .border_color(p.border)
        .into_any_element()
    }
    pub(super) fn run_recovery(
        &mut self,
        key: Option<TabId>,
        target: &Target,
        choice: Choice,
        cx: &mut Cx,
    ) {
        if !self.recovery_enabled(key, &target, choice, cx) {
            return;
        }
        let current = match key {
            Some(key)
                if !self.state(cx).covered()
                    && self.visible_conversation(key, cx)
                    && !self.attachment_open(cx)
                    && !self.pages.read(cx).is_expanded() =>
            {
                self.recovery_target(key, cx)
            }
            None if choice == Choice::Cancel && target.current(self.model.read(cx)) => {
                Some(target.clone())
            }
            _ => None,
        };
        let Some(command) = current.and_then(|current| target.command(&current, choice, now_ms()))
        else {
            return;
        };
        let token = command.id().to_owned();
        if self.submissions.send(Purpose::Restart, command, cx) {
            self.restarts.pending.insert(token, target.clone());
        }
    }
}
impl Conversation {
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
        let (target, enabled) = self.controls.recovery.as_ref()?;
        let p = Palette::current(cx);
        let now = now_ms();
        let mut body = column().gap(px(5.)).w_full();
        let mut controls = row().flex_wrap().gap(px(6.));
        let button = |choice: Choice, label: &'static str| {
            if !enabled.contains(&choice) || !target.permits(choice, now_ms()) {
                return caption(label, p)
                    .opacity(0.65)
                    .px(px(9.))
                    .into_any_element();
            }
            let target = target.clone();
            let name = format!("recovery-{:?}-{}-{label}", Some(key), target.session);
            button(name, label, p, cx, move |_, _, cx| {
                cx.emit(Event::Recover(target.clone(), choice))
            })
            .border_1()
            .border_color(p.border)
            .into_any_element()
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
    pub(in crate::desktop) fn restart_alert(&mut self, w: &mut Window, cx: &mut Cx) -> Option<Div> {
        self.restarts
            .pending
            .retain(|_, target| target.current(self.model.read(cx)));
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
                    .child(self.recovery_button(None, &target, Choice::Cancel, "Cancel", cx)),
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
    use super::{
        Choice, Command, CommandReceipt, Offer, RestartContinuation, Restarts, SessionLimit,
        Target, countdown,
    };

    fn interrupted(at: Option<f64>) -> Target {
        Target {
            epoch: "epoch".into(),
            session: "session".into(),
            offer: Offer::Restart(RestartContinuation {
                session_id: "session".into(),
                turn_id: "turn".into(),
                reason: "Interrupted".into(),
                can_continue: true,
                auto_continue_at: at,
            }),
        }
    }

    #[test]
    fn countdown_only_requests_redraws_at_second_boundaries_and_stops_at_zero() {
        assert_eq!(countdown(10_450., 450), (10, Some(1450)));
        assert_eq!(countdown(10_450., 1449), (10, Some(1450)));
        assert_eq!(countdown(10_450., 1450), (9, Some(2450)));
        assert_eq!(countdown(10_450., 10450), (0, None));
        assert_eq!(countdown(10_450., 11450), (0, None));
    }

    #[test]
    fn only_an_explicit_choice_for_the_same_live_offer_can_resume_or_cancel() {
        let shown = interrupted(Some(10_000.));
        assert!(matches!(shown.command(&shown,Choice::Cancel,100),
            Some(Command::CancelRestartContinuation {session_id, turn_id, ..}) if session_id == "session" && turn_id == "turn"));
        assert!(matches!(
            shown.command(&shown, Choice::Resume, 100),
            Some(Command::ContinueInterruptedTurn { .. })
        ));
        assert!(shown.command(&shown, Choice::Resume, 10_000).is_none());
        let manual = interrupted(None);
        assert!(manual.command(&manual, Choice::Cancel, 100).is_none());
        assert!(matches!(
            manual.command(&manual, Choice::Resume, 10_000),
            Some(Command::ContinueInterruptedTurn { .. })
        ));
        let mut replaced = shown.clone();
        let Offer::Restart(r) = &mut replaced.offer else {
            unreachable!()
        };
        r.turn_id = "new".into();
        for current in [
            manual,
            replaced,
            interrupted(Some(20_000.)),
            Target {
                epoch: "other".into(),
                ..shown.clone()
            },
            Target {
                session: "other".into(),
                ..shown.clone()
            },
        ] {
            assert!(shown.command(&current, Choice::Resume, 100).is_none());
            assert!(shown.command(&current, Choice::Cancel, 100).is_none());
        }
        let mut preparing = shown.clone();
        let Offer::Restart(r) = &mut preparing.offer else {
            unreachable!()
        };
        r.can_continue = false;
        assert!(preparing.command(&preparing, Choice::Resume, 100).is_none());
        assert!(preparing.command(&preparing, Choice::Cancel, 100).is_some());
    }

    #[test]
    fn both_surfaces_wait_for_the_update_on_success_and_unlock_on_refusal() {
        let mut actions = Restarts::default();
        let shown = interrupted(Some(10_000.));
        let receipt = |accepted| {
            Ok(CommandReceipt {
                command_id: "cancel".into(),
                provider_profile_id: None,
                project_id: None,
                session_id: Some("session".into()),
                turn_id: Some("turn".into()),
                accepted,
                error: None,
                archive_blocker: None,
            })
        };
        actions.pending.insert("cancel".into(), shown.clone());
        actions.receipt("other", &Err("Offline".into()));
        assert!(actions.busy(&shown));
        actions.receipt("cancel", &receipt(false));
        assert!(!actions.busy(&shown));
        actions.pending.insert("cancel".into(), shown.clone());
        actions.receipt("cancel", &receipt(true));
        assert!(actions.busy(&shown));
        assert!(!actions.busy(&interrupted(None)));
    }

    #[test]
    fn resume_at_reset_never_sends_a_message_and_an_old_click_cannot_toggle_a_new_schedule() {
        let limited = |reset, armed| Target {
            epoch: "epoch".into(),
            session: "session".into(),
            offer: Offer::Limit(
                SessionLimit {
                    turn_id: "turn".into(),
                    resets_at_ms: reset,
                    auto_resume_at_ms: armed,
                    obstacle: None,
                },
                500.,
            ),
        };
        let waiting = limited(Some(2000.), None);
        let armed = limited(Some(2000.), Some(2000.));
        assert!(matches!(
            waiting.command(&waiting, Choice::Schedule, 1000),
            Some(Command::SetLimitAutoResume { enabled: true, .. })
        ));
        assert!(matches!(
            armed.command(&armed, Choice::Cancel, 1000),
            Some(Command::SetLimitAutoResume { enabled: false, .. })
        ));
        assert!(matches!(
            armed.command(&armed, Choice::Resume, 1000),
            Some(Command::ResumeLimitedTurn { .. })
        ));
        assert!(waiting.command(&armed, Choice::Resume, 1000).is_none());
        assert!(waiting.command(&waiting, Choice::Schedule, 2000).is_none());
        assert!(armed.command(&waiting, Choice::Cancel, 1000).is_none());
        for target in [armed, limited(None, None), limited(Some(499.), None)] {
            assert!(target.command(&target, Choice::Schedule, 100).is_none());
        }
    }
}
