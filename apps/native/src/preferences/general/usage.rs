//! Settings uses the same provider and account grouping as the Usage button.
//! The more expensive local history scan starts only on Cost or Tokens.
use super::*;
use crate::usage::limits::{self, UsageView};
use bytebite_code_contracts::{UsageHistory, UsageHistoryQuery, UsagePeriod, UsageSourceState};

#[derive(Clone, Copy, PartialEq, Default)]
enum Metric {
    Cost,
    Tokens,
    #[default]
    Limits,
}

#[derive(Default)]
pub(super) struct Usage {
    pub(super) limits: Option<UsageView>,
    metric: Metric,
    period: Option<UsagePeriod>,
    history: Option<UsageHistory>,
    reading: bool,
    failed: bool,
    by_time: bool,
}

impl Usage {
    fn period(&self) -> UsagePeriod {
        self.period.unwrap_or(UsagePeriod::Past30Days)
    }
    pub(super) fn leave(&mut self) {
        let limits = self.limits.take();
        *self = Self {
            limits,
            ..Default::default()
        };
    }
}

fn amount(metric: Metric, cost: Option<f64>, tokens: f64) -> String {
    if metric == Metric::Tokens {
        return format!("{tokens:.0}");
    }
    cost.map_or_else(
        || "Unpriced".to_owned(),
        |usd| {
            if usd > 0. && usd < 0.01 {
                "< $0.01".to_owned()
            } else {
                format!("${usd:.2}")
            }
        },
    )
}

impl Preferences {
    pub fn showing_limits(&self) -> bool {
        self.visible
            && !self.onboarding
            && self.page == Page::Usage
            && self.general_state.usage.metric == Metric::Limits
    }

    pub(in crate::preferences) fn sync_limits(&mut self, model: &Model) {
        self.general_state.usage.limits = Some(limits::view(
            &model.snapshot,
            chrono::Utc::now().timestamp_millis() as f64,
        ));
    }

    fn read_usage(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.general_state.usage;
        if state.reading || state.metric == Metric::Limits {
            return;
        }
        let period = state.period();
        state.reading = true;
        state.failed = false;
        let generation = self.general_state.generation;
        let engine = self.general_state.engine.clone();
        let job = tokio::task::spawn_blocking(move || {
            engine.read_usage_history(UsageHistoryQuery { period })
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                if this.general_state.generation != generation {
                    return;
                }
                let state = &mut this.general_state.usage;
                state.reading = false;
                if state.period() != period {
                    this.read_usage(cx);
                } else {
                    match result {
                        Ok(Ok(history)) => state.history = Some(history),
                        _ => state.failed = true,
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn usage_choices<T: Copy + PartialEq + 'static>(
        &self,
        title: &'static str,
        current: T,
        choices: &[(T, &'static str)],
        cx: &Context<Self>,
        change: impl Fn(&mut Self, T, &mut Context<Self>) + Copy + 'static,
    ) -> Div {
        let mut group = actions()
            .gap_0p5()
            .p_0p5()
            .bg(self.palette.code)
            .rounded_md();
        for (index, &(value, label)) in choices.iter().enumerate() {
            group = group.child(
                button((title, index), label, cx, move |this, _, cx| {
                    if value != current {
                        change(this, value, cx)
                    }
                })
                .ghost()
                .h(px(24.))
                .px_3()
                .selected(value == current)
                .when(value == current, |b| b.bg(self.palette.panel)),
            );
        }
        group
    }

    pub(in crate::preferences) fn usage_page(&self, cx: &Context<Self>) -> Div {
        use UsagePeriod::*;
        let state = &self.general_state.usage;
        let limits = state.metric == Metric::Limits;
        let mut header = actions()
            .gap_3()
            .child(self.usage_choices(
                "Usage view",
                state.metric,
                &[
                    (Metric::Cost, "Cost"),
                    (Metric::Tokens, "Tokens"),
                    (Metric::Limits, "Limits"),
                ],
                cx,
                |this, v, cx| {
                    let state = &mut this.general_state.usage;
                    state.metric = v;
                    if v != Metric::Limits
                        && state
                            .history
                            .as_ref()
                            .is_none_or(|h| h.period != state.period())
                    {
                        this.read_usage(cx);
                    }
                    cx.notify();
                },
            ))
            .child(div().flex_1());
        if limits {
            if let Some(label) = state.limits.as_ref().and_then(|v| v.updated_label.clone()) {
                header = header.child(self.note(label));
            }
        } else {
            header = header.child(self.usage_choices(
                "Usage period",
                state.period(),
                &[
                    (Past24Hours, "24 hours"),
                    (Past7Days, "7 days"),
                    (Past30Days, "30 days"),
                    (Past90Days, "90 days"),
                ],
                cx,
                |this, v, cx| {
                    this.general_state.usage.period = Some(v);
                    this.read_usage(cx);
                    cx.notify();
                },
            ));
        }
        header = header.child(
            Button::new("usage-refresh")
                .small()
                .ghost()
                .size(px(28.))
                .icon(IconName::RefreshCw)
                .accessibility_label(if limits {
                    "Refresh usage limits"
                } else {
                    "Refresh usage"
                })
                .disabled(if limits {
                    self.usage.iter().any(|report| report.reading)
                } else {
                    state.reading
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if limits {
                        this.send(
                            Command::RefreshUsageLimits {
                                command_id: id(),
                                provider_instance: None,
                            },
                            cx,
                        );
                    } else {
                        this.read_usage(cx);
                    }
                })),
        );
        let mut page = column().gap_8().child(header);
        if limits {
            return page.child(self.limits_panel(state.limits.as_ref()));
        }
        let current = state
            .history
            .as_ref()
            .filter(|h| h.period == state.period());
        if state.failed {
            page = page.child(self.error(if current.is_some() {
                "Usage history could not be read again. Figures are from the last read."
            } else {
                "Usage history could not be read."
            }));
        }
        if state.reading {
            page = page.child(self.note("Reading usage…"));
        }
        if let Some(history) = current {
            page = page.child(self.history_panel(history, state.metric, cx));
        }
        page
    }

    fn limits_panel(&self, view: Option<&UsageView>) -> Div {
        let Some(view) = view.filter(|v| !v.providers.is_empty()) else {
            return self.note(limits::no_provider_limits_label());
        };
        let width = self.content_width();
        let card_width = if width >= 576. {
            (width - 24.) / 2.
        } else {
            width
        };
        let p = self.palette;
        let mut grid = div().flex().flex_wrap().gap_6();
        for provider in &view.providers {
            let mut entry = column().gap_2().w(px(card_width)).child(
                actions()
                    .child(self.settings_provider_mark(&provider.provider))
                    .child(
                        div()
                            .flex_1()
                            .font_weight(FontWeight::MEDIUM)
                            .child(provider.provider.clone()),
                    )
                    .when_some(provider.plan.clone(), |row, plan| {
                        row.child(self.note(plan))
                    }),
            );
            if let Some(reason) = &provider.unavailable {
                entry = entry.child(self.note(reason.clone()));
            }
            for window in &provider.windows {
                let left = window
                    .meters
                    .iter()
                    .map(|m| m.left)
                    .reduce(f64::min)
                    .unwrap_or(0.);
                let mut card = self.card().p_3().gap_3().rounded(px(8.)).child(
                    actions()
                        .child(self.note(window.label.clone()).flex_1())
                        .child(
                            div()
                                .text_size(px(p.ui_size + 6.))
                                .font_weight(FontWeight::MEDIUM)
                                .when(left <= 0.1, |e| e.text_color(p.danger))
                                .child(format!("{}%", limits::percent(left))),
                        )
                        .child(self.note("left")),
                );
                for meter in &window.meters {
                    let share = limits::percent(meter.left);
                    let color = if meter.left <= 0.1 { p.danger } else { p.muted };
                    let refill = meter.reset_label.clone().or_else(|| {
                        meter
                            .awaiting_refresh
                            .then(|| limits::awaiting_refresh_label().to_string())
                    });
                    card = card.child(
                        column()
                            .gap_1p5()
                            .child(
                                actions()
                                    .when_some(meter.label.clone(), |row, label| {
                                        row.child(
                                            self.note(label).truncate().text_color(p.foreground),
                                        )
                                    })
                                    .child(self.note(format!("{share}%")).text_color(color))
                                    .when_some(refill, |row, time| {
                                        row.child(self.note(time).ml_auto())
                                    }),
                            )
                            .child(
                                div().h(px(6.)).rounded_full().bg(p.hover).child(
                                    div()
                                        .h_full()
                                        .rounded_full()
                                        .w(relative(share as f32 / 100.))
                                        .bg(color),
                                ),
                            ),
                    );
                }
                entry = entry.child(card);
            }
            grid = grid.child(entry);
        }
        grid
    }

    fn history_panel(&self, history: &UsageHistory, metric: Metric, cx: &Context<Self>) -> Div {
        let totals = &history.totals;
        let tokens = totals.tokens;
        let coverage = priced_amount(totals);
        let incomplete = history.providers.iter().any(|p| {
            p.sources.iter().any(|s| {
                matches!(
                    s.state,
                    UsageSourceState::Unreadable { .. } | UsageSourceState::Partial { .. }
                )
            })
        });
        let mut panel = column().gap_8().child(self.note("Includes local provider history from other apps. API estimates use published prices and are not a bill."));
        if incomplete {
            panel = panel.child(
                self.note("Some provider history could not be read. Totals may be incomplete."),
            );
        }
        if tokens.total_tokens == 0. {
            return panel.child(self.note(if incomplete {
                "No complete usage reports in this period."
            } else {
                "No provider session history in this period."
            }));
        }
        let mut summary = column().gap_2().child(
            actions()
                .child(
                    div()
                        .text_size(px(self.palette.ui_size + 12.))
                        .line_height(px(34.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(amount(metric, coverage, tokens.total_tokens)),
                )
                .child(self.note(if metric == Metric::Tokens {
                    "Tokens"
                } else if totals.unpriced_tokens > 0. || incomplete {
                    "Partial API estimate"
                } else {
                    "API estimate"
                })),
        );
        if totals.unpriced_tokens > 0. {
            summary =
                summary.child(self.note(format!("{:.0} unpriced tokens", totals.unpriced_tokens)));
        }
        let mut breakdown = self.card();
        for provider in &history.providers {
            breakdown = breakdown.child(self.row(
                provider.provider.clone(),
                &format!("{} sessions", provider.sessions),
                amount(
                    metric,
                    priced_amount(&provider.totals),
                    provider.totals.tokens.total_tokens,
                ),
            ));
        }
        panel = panel.child(summary.child(breakdown));
        let hourly = history.period == UsagePeriod::Past24Hours;
        let amount_at = |b: &bytebite_code_contracts::UsageHistoryBucket| {
            if metric == Metric::Tokens {
                b.tokens.total_tokens
            } else {
                b.cost_usd
            }
        };
        let peak = history.buckets.iter().map(amount_at).fold(0_f64, f64::max);
        if peak > 0.
            && let (Some(first), Some(last)) = (history.buckets.first(), history.buckets.last())
        {
            let mut bars = div()
                .flex()
                .items_end()
                .gap(px(1.))
                .h(px(124.))
                .border_b_1()
                .border_color(self.palette.border);
            for bucket in &history.buckets {
                bars = bars.child(
                    div()
                        .flex_1()
                        .h(relative((amount_at(bucket) / peak) as f32))
                        .bg(self.palette.accent),
                );
            }
            let title = match (metric, hourly) {
                (Metric::Tokens, true) => "Tokens by hour",
                (Metric::Tokens, false) => "Tokens by day",
                (_, true) => "Cost by hour",
                (_, false) => "Cost by day",
            };
            let labels = actions()
                .child(self.note(period_label(first, hourly)))
                .child(div().flex_1())
                .child(self.note(period_label(last, hourly)));
            panel = panel.child(self.section(title, column().gap_1().child(bars).child(labels)));
        }
        let mut grid = actions().gap_y_4().gap_x_6();
        let width = self.content_width();
        let columns = if width >= 660. {
            6.
        } else if width >= 400. {
            3.
        } else {
            2.
        };
        for (label, value) in [
            ("Processed tokens", format!("{:.0}", tokens.total_tokens)),
            ("Input", format!("{:.0}", tokens.input_tokens)),
            ("Cache read", format!("{:.0}", tokens.cache_read_tokens)),
            ("Cache write", format!("{:.0}", tokens.cache_write_tokens)),
            ("Output", format!("{:.0}", tokens.output_tokens)),
            (
                "Est. cache savings",
                amount(Metric::Cost, coverage.map(|_| totals.cache_savings_usd), 0.),
            ),
        ] {
            grid = grid.child(
                column()
                    .gap_1()
                    .w(px(((width + 24.) / columns - 24.).floor().max(1.)))
                    .child(self.note(label))
                    .child(div().font_weight(FontWeight::MEDIUM).child(value)),
            );
        }
        let mut values = column().gap_3().child(grid);
        if metric == Metric::Tokens
            && let Some(stats) = &history.claude_subagents
        {
            values = values.child(self.note(format!(
                "Cache writes include {:.0} tokens from Claude native subagents across {} replies.",
                stats.cache_write_tokens, stats.responses
            )));
        }
        panel = panel.child(self.section("Totals", values));
        if metric == Metric::Tokens || coverage.is_some() {
            let cost = totals.cost_by_type;
            let parts = if metric == Metric::Tokens {
                [
                    tokens.input_tokens,
                    tokens.cache_read_tokens,
                    tokens.cache_write_tokens,
                    tokens.output_tokens,
                    0.,
                ]
            } else {
                [
                    cost.input_usd,
                    cost.cache_read_usd,
                    cost.cache_write_usd,
                    cost.output_usd,
                    cost.reported_usd.unwrap_or_default(),
                ]
            };
            let total = parts.iter().sum::<f64>();
            if total > 0. {
                let p = self.palette;
                let mut bar = div().flex().h(px(8.)).rounded_full().overflow_hidden();
                let mut legend = actions().gap_4();
                for ((name, value), color) in
                    ["Input", "Cache read", "Cache write", "Output", "Reported"]
                        .into_iter()
                        .zip(parts)
                        .zip([p.accent, p.success, p.warning, p.danger, p.muted])
                {
                    if value == 0. {
                        continue;
                    }
                    bar = bar.child(div().w(relative((value / total) as f32)).h_full().bg(color));
                    legend =
                        legend.child(
                            actions()
                                .child(div().size(px(8.)).rounded_full().bg(color))
                                .child(self.note(format!(
                                    "{name}  {}",
                                    amount(metric, Some(value), value)
                                ))),
                        );
                }
                panel = panel.child(self.section(
                    if metric == Metric::Tokens {
                        "Tokens by type"
                    } else {
                        "Cost by type"
                    },
                    column().gap_2().child(bar).child(legend),
                ));
            }
        }
        let by_time = self.general_state.usage.by_time;
        let choices = self.usage_choices(
            "Usage breakdown",
            by_time,
            &[
                (false, "Model"),
                (true, if hourly { "Hour" } else { "Day" }),
            ],
            cx,
            |this, v, cx| {
                this.general_state.usage.by_time = v;
                cx.notify();
            },
        );
        let mut table = self.card();
        if by_time {
            for item in history
                .buckets
                .iter()
                .rev()
                .filter(|item| item.tokens.total_tokens > 0.)
            {
                let covered = item
                    .providers
                    .iter()
                    .any(|p| p.tokens.total_tokens > 0. && p.cost_usd.is_some());
                let detail = item
                    .providers
                    .iter()
                    .map(|p| {
                        format!(
                            "{} {}",
                            p.provider,
                            amount(metric, p.cost_usd, p.tokens.total_tokens)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" · ");
                table = table.child(self.row(
                    period_label(item, hourly),
                    &detail,
                    amount(
                        metric,
                        covered.then_some(item.cost_usd),
                        item.tokens.total_tokens,
                    ),
                ));
            }
        } else {
            let mut models = history.models.iter().collect::<Vec<_>>();
            if metric == Metric::Tokens {
                models.sort_by(|a, b| b.tokens.total_tokens.total_cmp(&a.tokens.total_tokens));
            }
            let secondary = if metric == Metric::Tokens {
                Metric::Cost
            } else {
                Metric::Tokens
            };
            for model in models {
                table = table.child(
                    self.row(
                        model.model.clone(),
                        &model.provider,
                        actions()
                            .gap_4()
                            .child(amount(metric, model.cost_usd, model.tokens.total_tokens))
                            .child(self.note(amount(
                                secondary,
                                model.cost_usd,
                                model.tokens.total_tokens,
                            ))),
                    ),
                );
            }
        }
        panel.child(
            column()
                .gap_3()
                .child(
                    actions()
                        .child(
                            div()
                                .flex_1()
                                .font_weight(FontWeight::MEDIUM)
                                .child("Breakdown"),
                        )
                        .child(choices),
                )
                .child(table),
        )
    }
}

fn period_label(item: &bytebite_code_contracts::UsageHistoryBucket, hourly: bool) -> String {
    if hourly && let Some(d) = chrono::DateTime::from_timestamp_millis(item.start_ms as i64) {
        return d
            .with_timezone(&chrono::Local)
            .format("%b %-d, %H:%M")
            .to_string();
    }
    item.day.clone()
}

fn priced_amount(totals: &bytebite_code_contracts::UsageTotals) -> Option<f64> {
    (totals.tokens.total_tokens > totals.unpriced_tokens).then_some(totals.cost_usd)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn unknown_prices_do_not_turn_into_free_usage() {
        let mut totals = bytebite_code_contracts::UsageTotals::default();
        totals.tokens.total_tokens = 10.;
        totals.unpriced_tokens = 10.;
        assert_eq!(
            amount(Metric::Cost, priced_amount(&totals), 10.),
            "Unpriced"
        );
        totals.unpriced_tokens = 0.;
        assert_eq!(amount(Metric::Cost, priced_amount(&totals), 10.), "$0.00");
    }
}
