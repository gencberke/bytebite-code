//! Presentation of the committed Turn header. Only a mounted live row owns
//! a one-second clock. Settled rows have no timer or engine reads.
use super::*;
use bytebite_code_contracts::{TokenCounts, TurnUsageCoverage};

pub(super) fn faint(p: Palette) -> Hsla {
    p.chat_faint()
}

pub(super) fn timestamp(ms: f64) -> String {
    chrono::DateTime::from_timestamp_millis(ms as i64)
        .map(|date| {
            date.with_timezone(&chrono::Local)
                .format("%-I:%M %p")
                .to_string()
        })
        .unwrap_or_default()
}

pub(super) fn day_label(history: &History, index: usize) -> Option<String> {
    let local = |ms: f64| {
        chrono::DateTime::from_timestamp_millis(ms as i64)
            .map(|date| date.with_timezone(&chrono::Local).date_naive())
    };
    let day = local(history.turns.get(index)?.started_at_ms)?;
    let today = chrono::Local::now().date_naive();
    if index == 0 {
        if history.before.is_some() || (day >= today && history.control.summary.fork.is_none()) {
            return None;
        }
    } else if local(history.turns[index - 1].started_at_ms) == Some(day) {
        return None;
    }
    Some(if day == today {
        "Today".into()
    } else if today.pred_opt() == Some(day) {
        "Yesterday".into()
    } else {
        day.format("%b %-d, %Y").to_string()
    })
}

pub(in crate::desktop) fn duration(seconds: u64) -> String {
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m {}s", seconds / 60, seconds % 60),
        _ => format!("{}h {}m", seconds / 3600, (seconds / 60) % 60),
    }
}

fn count(tokens: u64) -> String {
    if tokens < 1000 {
        return tokens.to_string();
    }
    let (unit, scale) = if tokens < 999_500 {
        ("k", 1000)
    } else {
        ("M", 1_000_000)
    };
    let tenths = (tokens * 10 + scale / 2) / scale;
    if tenths < 100 && tenths % 10 != 0 {
        format!("{}.{}{unit}", tenths / 10, tenths % 10)
    } else {
        format!("{}{unit}", (tokens + scale / 2) / scale)
    }
}

fn usage(tokens: TokenCounts, complete: bool) -> (String, Option<String>) {
    let label = match (tokens.input_tokens, tokens.output_tokens) {
        (Some(input), Some(output)) => format!(
            "{} tokens{}",
            count(u64::from(input) + u64::from(output)),
            if complete { "" } else { " reported (partial)" }
        ),
        (Some(input), None) => format!("{} input tokens (partial)", count(input.into())),
        (None, Some(output)) => format!("{} output tokens (partial)", count(output.into())),
        _ => return ("Usage not reported".into(), None),
    };
    let mut parts = Vec::new();
    if let Some(input) = tokens.input_tokens {
        if let Some(cached) = tokens.cached_input_tokens.filter(|c| *c > 0) {
            parts.push(format!("Read from cache  {cached}"));
            parts.push(format!("New input  {}", input.saturating_sub(cached)));
        } else {
            parts.push(format!("Input  {input}"));
        }
    }
    if let Some(output) = tokens.output_tokens {
        parts.push(format!("Output  {output}"));
    }
    (label, Some(parts.join("\n")))
}

struct Clock {
    timer: Option<Task<()>>,
    _visibility: gpui::Subscription,
    _activation: gpui::Subscription,
}

pub(in crate::desktop) fn live_clock(name: String, window: &mut Window, cx: &mut App) {
    window.use_keyed_state(name, cx, Clock::new);
}

impl Clock {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let visibility = cx.observe_window_visibility(window, |clock, state, window, cx| {
            clock.sync(
                state == WindowVisibility::Visible && window.is_window_active(),
                window,
                cx,
            );
        });
        let activation = cx.observe_window_activation(window, |clock, window, cx| {
            let live = window.is_visible() && window.is_window_active();
            clock.sync(live, window, cx);
            if live {
                cx.notify();
            }
        });
        let mut clock = Self {
            timer: None,
            _visibility: visibility,
            _activation: activation,
        };
        clock.sync(window.is_visible() && window.is_window_active(), window, cx);
        clock
    }

    fn sync(&mut self, live: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !live {
            // No frame may run to unmount this row while the window is hidden or inactive.
            self.timer = None;
        } else if self.timer.is_none() {
            self.timer = Some(cx.spawn_in(window, async move |clock, cx| {
                loop {
                    // Every clock ticks on the same second, so several live
                    // rows and panes share one frame and none drifts.
                    let past = chrono::Utc::now().timestamp_subsec_millis().min(999);
                    let next = Duration::from_millis(u64::from(1000 - past));
                    cx.background_executor().timer(next).await;
                    if clock.update_in(cx, |_, _, cx| cx.notify()).is_err() {
                        break;
                    }
                }
            }));
        }
    }
}

impl Conversation {
    pub(super) fn turn_line(
        &self,
        turn: &TurnOverview,
        fold: String,
        expanded: bool,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> AnyElement {
        let key = self.key;
        let p = transcript(Palette::current(cx));
        let live = turn.status.is_active();
        let mut text = match turn.status {
            TurnStatus::Working
                if self
                    .summary(cx)
                    .and_then(|s| s.worktree.as_ref())
                    .is_some_and(|t| {
                        t.state == bytebite_code_contracts::SessionWorktreeState::Provisioning
                    }) =>
            {
                "Creating worktree"
            }
            TurnStatus::Working => "Working",
            TurnStatus::Stopping => "Stopping",
            TurnStatus::Completed => "Worked",
            TurnStatus::Interrupted => "Interrupted",
            TurnStatus::Failed => "Failed",
        }
        .to_owned();
        let current = self.active_turn().is_some_and(|t| t.id == turn.id);
        if live && current && turn.settled_at_ms.is_none() {
            live_clock(format!("clock-{key}-{}", turn.id), window, cx);
        }
        if turn.settled_at_ms.is_some() || current {
            let end = turn
                .settled_at_ms
                .unwrap_or_else(|| chrono::Utc::now().timestamp_millis() as f64);
            text.push_str(
                if matches!(turn.status, TurnStatus::Working | TurnStatus::Completed) {
                    " for "
                } else {
                    " after "
                },
            );
            text.push_str(&duration(
                ((end - turn.started_at_ms) / 1000.).max(0.) as u64
            ));
        }
        let mut breakdown = None;
        if !live {
            let model = &turn.model_id.preview;
            if !model.is_empty() {
                let label = self
                    .check(cx)
                    .and_then(|c| c.availability.as_ref())
                    .and_then(|a| a.models.iter().find(|m| m.id == *model))
                    .map_or(model, |m| &m.label);
                text.push_str(" · ");
                text.push_str(label);
            }
            let reported = turn.progress.as_ref().and_then(|progress| progress.usage);
            let (tokens, tip) = usage(
                reported.map(|u| u.counts).unwrap_or_default(),
                reported.is_some_and(|u| u.coverage == TurnUsageCoverage::Complete),
            );
            breakdown = tip;
            text.push_str(" · ");
            text.push_str(&tokens);
        }
        let color = match turn.status {
            TurnStatus::Failed if turn.limit.is_none() => p.danger,
            _ => faint(p),
        };
        let content = div().min_w_0().truncate().child(text.clone());
        #[cfg(feature = "driver")]
        let content = content.relative().children(acceptance::visible::status(
            key,
            &turn.session_id,
            &turn.id,
            turn.status,
            cx,
        ));
        if live {
            return row()
                .w_full()
                .h(px(32.))
                .text_size(px(p.ui_size))
                .line_height(relative(1.5))
                .text_color(color)
                .child(content)
                .into_any_element();
        }
        let quiet = Palette {
            hover: transparent_black(),
            ..p
        };
        action(fold.clone(), text, quiet, cx, move |this, _, cx| {
            this.fold(&fold, cx)
        })
        .self_start()
        .max_w_full()
        .h(px(32.))
        .gap(px(4.))
        .text_size(px(p.ui_size))
        .line_height(relative(1.5))
        .text_color(color)
        .group("turn-line")
        .map(|row| {
            #[cfg(feature = "driver")]
            let row = row
                .relative()
                .child(acceptance::control_target(
                    key,
                    acceptance::Control::Output(acceptance::OutputControl::Activity),
                ))
                .when(turn.status == TurnStatus::Interrupted, |row| {
                    row.children(acceptance::render::target(
                        key,
                        acceptance::render::Input::Stop,
                        &turn.session_id,
                        &turn.id,
                        cx,
                    ))
                });
            row
        })
        .when(turn.status == TurnStatus::Failed, |row| {
            row.child(mark(
                if turn.limit.is_some() {
                    "clock"
                } else {
                    "circle-alert"
                },
                14.,
                if turn.limit.is_some() {
                    p.warning
                } else {
                    color
                },
            ))
        })
        .child(content.group_hover("turn-line", move |s| s.text_color(p.foreground)))
        .child(mark(
            if expanded {
                "chevron-down"
            } else {
                "chevron-right"
            },
            14.,
            color,
        ))
        .when_some(breakdown, |row, tip| {
            row.tooltip(move |w, cx| {
                gpui_component::tooltip::Tooltip::new(tip.clone()).build(w, cx)
            })
        })
        .into_any_element()
    }
}
#[cfg(test)]
mod tests {
    use super::{TokenCounts, count, duration, usage};
    #[test]
    fn durations_and_reported_counts_keep_their_units() {
        assert_eq!(duration(59), "59s");
        assert_eq!(duration(60), "1m 0s");
        assert_eq!(duration(3605), "1h 0m");
        assert_eq!(count(999_499), "999k");
        assert_eq!(count(999_500), "1M");
        let counts = TokenCounts {
            input_tokens: Some(9200),
            cached_input_tokens: Some(3000),
            ..Default::default()
        };
        let (label, tooltip) = usage(counts, false);
        assert_eq!(label, "9.2k input tokens (partial)");
        assert_eq!(tooltip.unwrap(), "Read from cache  3000\nNew input  6200");
        assert_eq!(usage(TokenCounts::default(), false).0, "Usage not reported");
    }
}
