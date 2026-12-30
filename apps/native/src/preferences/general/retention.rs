use super::*;
use bytebite_code_contracts::{
    ARCHIVE_RETENTION_SETTING_KEY as ARCHIVED, INACTIVITY_ARCHIVE_SETTING_KEY as INACTIVE,
};
use bytebite_code_native_client::retention::period_command;

pub(super) const OUTPUT: &str = "general.deleteOutputAfterDays";
type Period = (Option<u32>, &'static str);
const ARCHIVE_OPTIONS: &[Period] = &[
    (None, "Off"),
    (Some(3), "3 days"),
    (Some(7), "7 days"),
    (Some(14), "14 days"),
    (Some(20), "20 days"),
    (Some(30), "30 days"),
];
const OUTPUT_OPTIONS: &[Period] = &[
    (None, "Off"),
    (Some(7), "7 days"),
    (Some(14), "14 days"),
    (Some(30), "30 days"),
    (Some(90), "90 days"),
];

// Setting events and local receipts arrive independently. A direct read
// after a write covers a disconnected subscription and accepted no-ops.
// A reconnect can supersede it, but a lagging event cannot roll it back.
#[derive(Default)]
pub(super) struct Periods {
    epoch: String,
    sequence: Option<u32>,
    output: Option<u32>,
    archived: Option<u32>,
    refreshing: Option<Uuid>,
    failed: bool,
}

impl Periods {
    fn observe(&mut self, settings: &SettingsSnapshot) {
        if self.sequence.is_some_and(|n| n >= settings.sequence) {
            return;
        }
        let read = |key: &str| {
            settings
                .settings
                .iter()
                .find(|s| s.key == key)
                .and_then(|s| period(key, &s.value))
        };
        self.sequence = Some(settings.sequence);
        self.output = read(OUTPUT);
        self.archived = read(ARCHIVED);
        self.failed = false;
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Proposal {
    request: Uuid,
    key: &'static str,
    previous: Option<u32>,
    days: u32,
    bytes: Option<u64>,
}

impl Proposal {
    fn confirmed(self, request: Uuid, current: Option<u32>) -> bool {
        self.request == request
            && self.previous == current
            && (self.key == ARCHIVED || self.bytes.is_some())
    }
}

fn period_options(
    saved: Option<u32>,
    options: &[Period],
    enabled: bool,
) -> Vec<(Option<u32>, String, bool)> {
    let mut items: Vec<_> = options
        .iter()
        .map(|(value, label)| (*value, label.to_string(), enabled))
        .collect();
    if let Some(days) = saved
        && !options.iter().any(|entry| entry.0 == saved)
    {
        let unit = if days == 1 { "day" } else { "days" };
        items.push((saved, format!("{days} {unit}"), false));
    }
    items
}

fn amount(bytes: u64) -> String {
    let (scale, unit) = if bytes >= 1_000_000_000 {
        (1_000_000_000, "GB")
    } else if bytes >= 1_000_000 {
        (1_000_000, "MB")
    } else if bytes >= 1000 {
        (1000, "KB")
    } else {
        return format!("{bytes} bytes");
    };
    let rounded = format!("{:.2}", bytes as f64 / scale as f64);
    format!(
        "{} {unit}",
        rounded.trim_end_matches('0').trim_end_matches('.')
    )
}

fn period(key: &str, value: &Value) -> Option<u32> {
    let days = u32::try_from(value.as_u64()?).ok()?;
    match key {
        INACTIVE if (1..=90).contains(&days) => Some(days),
        ARCHIVED if ARCHIVE_OPTIONS.iter().any(|(n, _)| *n == Some(days)) => Some(days),
        OUTPUT if OUTPUT_OPTIONS.iter().any(|(n, _)| *n == Some(days)) => Some(days),
        _ => None,
    }
}

fn needs_confirmation(key: &str, previous: Option<u32>, next: Option<u32>) -> bool {
    matches!(key, OUTPUT | ARCHIVED)
        && next.is_some_and(|days| previous.is_none_or(|old| days < old))
}

impl Preferences {
    pub(in crate::preferences) fn sync_periods(
        &mut self,
        epoch: &str,
        settings: &SettingsSnapshot,
    ) -> bool {
        let reset = self.general_state.periods.epoch != epoch;
        if reset {
            self.general_state.retention = None;
            self.general_state.periods = Periods {
                epoch: epoch.to_owned(),
                ..Default::default()
            };
        }
        self.general_state.periods.observe(settings);
        reset
    }

    #[cfg(feature = "driver")]
    pub fn output_retention(&self) -> Value {
        let review = self.general_state.retention.filter(|p| p.key == OUTPUT);
        json!({
            "days": self.period(OUTPUT),
            "busy": self.period_busy(OUTPUT),
            "review": review.map(|p| p.days),
            "bytes": review.and_then(|p| p.bytes),
        })
    }

    pub(super) fn refresh_deletion_periods(&mut self, cx: &mut Context<Self>) {
        let token = Uuid::new_v4();
        self.general_state.periods.refreshing = Some(token);
        let engine = self.general_state.engine.clone();
        let job = tokio::task::spawn_blocking(move || engine.read_settings());
        cx.spawn(async move |this, cx| {
            let result = job.await;
            _ = this.update(cx, |this, cx| {
                let periods = &mut this.general_state.periods;
                if periods.refreshing != Some(token) {
                    return;
                }
                periods.refreshing = None;
                if let Ok(Ok(settings)) = result {
                    periods.failed = false;
                    periods.observe(&settings);
                } else {
                    periods.failed = true;
                }
                this.invalidate_proposal();
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn period(&self, key: &str) -> Option<u32> {
        match key {
            OUTPUT => self.general_state.periods.output,
            ARCHIVED => self.general_state.periods.archived,
            _ => period(key, self.value(key)),
        }
    }

    fn period_busy(&self, key: &str) -> bool {
        let periods = &self.general_state.periods;
        self.general_state.saving(key)
            || (matches!(key, OUTPUT | ARCHIVED)
                && (periods.refreshing.is_some() || periods.failed))
    }

    pub(super) fn invalidate_proposal(&mut self) {
        if let Some(proposal) = self.general_state.retention
            && proposal.previous != self.period(proposal.key)
        {
            self.general_state.retention = None;
        }
    }

    fn save_period(&mut self, key: &'static str, days: Option<u32>, cx: &mut Context<Self>) {
        if self.period_busy(key) {
            return;
        }
        // Off is always safe. An extension is only safe while the engine
        // still has the exact policy presented to the owner.
        let target = (days.is_some() && matches!(key, ARCHIVED | OUTPUT)).then(|| {
            bytebite_code_native_client::workspace_access::LocalTarget::retention(
                &self.general_state.periods.epoch,
                key,
                self.period(key),
            )
        });
        self.send_to(period_command(key, days), target, cx);
    }

    fn propose_period(&mut self, key: &'static str, next: Option<u32>, cx: &mut Context<Self>) {
        if self.period_busy(key) {
            return;
        }
        self.general_state.retention = None;
        self.notice = None;
        let previous = self.period(key);
        if previous == next {
            cx.notify();
            return;
        }
        if !needs_confirmation(key, previous, next) {
            self.save_period(key, next, cx);
            return;
        }
        let Some(days) = next else { return };
        let request = Uuid::new_v4();
        self.general_state.retention = Some(Proposal {
            request,
            key,
            previous,
            days,
            bytes: None,
        });
        cx.notify();
        if key != OUTPUT {
            return;
        }
        let engine = self.general_state.engine.clone();
        let preview = tokio::task::spawn_blocking(move || {
            engine
                .preview_output_deletion(days)
                .ok()?
                .byte_length
                .parse::<u64>()
                .ok()
        });
        cx.spawn(async move |this, cx| {
            let bytes = preview.await.ok().flatten();
            let _ = this.update(cx, |this, cx| {
                let Some(proposal) = this
                    .general_state
                    .retention
                    .as_mut()
                    .filter(|p| p.request == request)
                else {
                    return;
                };
                if bytes.is_some() {
                    proposal.bytes = bytes;
                } else {
                    this.general_state.retention = None;
                    this.notice = Some(
                        "Could not calculate the output size. Choose a period to try again.".into(),
                    );
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn confirmation(&self, p: Proposal, cx: &Context<Self>) -> Div {
        let (message, label) = match (p.key, p.bytes) {
            (ARCHIVED, _) => (
                format!(
                    "Permanently delete sessions archived for {} days or longer? This may immediately remove their subagent sessions, history and attachments. Project files stay.",
                    p.days
                ),
                Some("Enable deletion"),
            ),
            (_, None) => ("Calculating the output size…".into(), None),
            (_, Some(bytes)) => {
                let amount = if bytes == 0 {
                    "No output will be deleted now.".into()
                } else {
                    format!("This deletes about {} of output now.", amount(bytes))
                };
                (
                    format!(
                        "{amount} After {} days of session inactivity, successful calls lose output larger than 4 KiB. Pinned sessions and sessions with pending work are skipped. Deleted output cannot be restored.",
                        p.days
                    ),
                    Some(if bytes == 0 {
                        "Enable deletion"
                    } else {
                        "Delete output"
                    }),
                )
            }
        };
        let buttons = actions()
            .child(
                button("cancel-retention", "Cancel", cx, |this, _, cx| {
                    this.general_state.retention = None;
                    cx.notify();
                })
                .ghost(),
            )
            .when_some(label, |buttons, label| {
                buttons.child(
                    button("confirm-retention", label, cx, move |this, _, cx| {
                        if !this.period_busy(p.key)
                            && this.general_state.retention.is_some_and(|active| {
                                active.confirmed(p.request, this.period(p.key))
                            })
                        {
                            this.general_state.retention = None;
                            this.save_period(p.key, Some(p.days), cx);
                        }
                    })
                    .danger(),
                )
            });
        div()
            .flex()
            .flex_col()
            .gap_2()
            .px_4()
            .py_2()
            .child(self.note(message))
            .child(buttons)
    }

    fn period_row(
        &self,
        key: &'static str,
        title: &'static str,
        description: &str,
        options: &[Period],
        cx: &Context<Self>,
    ) -> Div {
        let saved = self.period(key);
        let busy = self.period_busy(key);
        let generation = self.general_state.generation;
        let choices = period_options(saved, options, !busy);
        let picker = self.select_control(title, 224., saved, choices, cx, move |this, days, cx| {
            if this.general_state.generation == generation && this.period(key) == saved {
                this.propose_period(key, days, cx);
            }
        });
        div()
            .flex()
            .flex_col()
            .child(self.row(title, description, picker))
            .when(self.general_state.saving(key), |row| {
                row.child(self.note("Saving…").px_4().pb_2())
            })
            .when_some(
                self.general_state
                    .retention
                    .filter(|p| p.key == key && p.previous == saved),
                |row, p| row.child(self.confirmation(p, cx)),
            )
    }

    pub(in crate::preferences) fn archive(&self, cx: &Context<Self>) -> Div {
        let mut card=self.card()
            .child(self.period_row(INACTIVE,"Archive inactive sessions after","Applies immediately to inactive sessions. Pinned sessions and sessions with work in progress stay active.",ARCHIVE_OPTIONS,cx))
            .child(self.period_row(ARCHIVED,"Delete archived sessions after","Permanently deletes archived sessions, their subagent sessions, history and attachments without further confirmation. This includes manual archives and may happen immediately. Project files stay.",ARCHIVE_OPTIONS,cx))
            .child(self.period_row(OUTPUT,"Delete old command and tool output","Messages, file changes and what each command did stay. Deleted output cannot be restored.",OUTPUT_OPTIONS,cx));
        if self.general_state.periods.failed {
            card = card.child(
                self.row(
                    "Could not refresh deletion settings",
                    "Check the saved periods before making another change.",
                    button("refresh-periods", "Retry", cx, |this, _, cx| {
                        this.refresh_deletion_periods(cx)
                    })
                    .disabled(self.general_state.periods.refreshing.is_some()),
                ),
            );
        }
        if let (Some(a), Some(b)) = (self.period(INACTIVE), self.period(ARCHIVED)) {
            card=card.child(self.note(format!("After {a} {} of inactivity, a session moves to Archived. Unless restored, it is deleted {b} days later ({} days total).",if a==1{"day"}else{"days"},a+b)).px_4().py_2());
        }
        column().child(card).child(self.archived_sessions(cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn deletion_requires_a_current_preview_and_confirmation_even_for_zero_bytes() {
        let request = Uuid::new_v4();
        let mut pending = Proposal {
            request,
            key: OUTPUT,
            previous: Some(30),
            days: 7,
            bytes: None,
        };
        assert!(!pending.confirmed(request, Some(30)));
        pending.bytes = Some(0);
        assert!(pending.confirmed(request, Some(30)));
        assert!(!pending.confirmed(request, None));
        assert!(!pending.confirmed(Uuid::new_v4(), Some(30)));
    }

    #[::core::prelude::v1::test]
    fn increasing_or_disabling_retention_is_safe_but_invalid_periods_never_enable_cleanup() {
        for key in [ARCHIVED, OUTPUT] {
            assert!(needs_confirmation(key, None, Some(7)));
            assert!(needs_confirmation(key, Some(14), Some(7)));
            assert!(!needs_confirmation(key, Some(7), Some(14)));
            assert!(!needs_confirmation(key, Some(7), None));
            assert_eq!(period(key, &json!(6)), None);
        }
        assert_eq!(period(INACTIVE, &json!(6)), Some(6));
        assert_eq!(period(OUTPUT, &json!(90)), Some(90));
        assert_eq!(period(ARCHIVED, &json!(90)), None);
    }

    #[::core::prelude::v1::test]
    fn legacy_inactivity_intervals_remain_visible_without_becoming_new_presets() {
        for n in [1, 6, 90] {
            let saved = period(INACTIVE, &json!(n));
            let options = period_options(saved, ARCHIVE_OPTIONS, true);
            let entry = options.iter().find(|item| item.0 == saved).unwrap();
            assert_eq!(
                entry.1,
                if n == 1 {
                    "1 day".into()
                } else {
                    format!("{n} days")
                }
            );
            assert!(!entry.2);
        }
        assert!(
            period_options(Some(7), ARCHIVE_OPTIONS, false)
                .iter()
                .all(|item| !item.2)
        );
    }
}
