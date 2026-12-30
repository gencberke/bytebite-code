//! Settings uses the same provider and account grouping as the Usage button.
//! The more expensive local history scan starts only on Cost or Tokens.
mod summary;
use super::*;
use crate::usage::limits::{self, UsageView};
use bytebite_code_contracts::{ProviderDriver, UsageHistory, UsageHistoryQuery, UsagePeriod};
use summary::{history_summary, priced_amount, session_count};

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
    reports: Vec<UsageHistory>,
    reading: bool,
    failed: bool,
    by_time: bool,
}

impl Usage {
    fn period(&self) -> UsagePeriod {
        self.period.unwrap_or(UsagePeriod::Past30Days)
    }
    fn current(&self) -> Option<&UsageHistory> {
        self.reports.iter().find(|h| h.period == self.period())
    }

    fn start_read(&mut self) -> Option<UsagePeriod> {
        if self.reading || self.metric == Metric::Limits {
            return None;
        }
        self.reading = true;
        self.failed = false;
        Some(self.period())
    }

    // While a scan runs, period changes only update the visible selection.
    // Request at most the last one, and never read behind the Limits page.
    fn finish_read(&mut self, period: UsagePeriod, report: Option<UsageHistory>) -> bool {
        self.reading = false;
        if self.metric == Metric::Limits {
            return false;
        }
        // At most one successful result for each of the four periods.
        // Keep the last figures and their timestamp on a failed refresh.
        let current = self.period() == period;
        if let Some(result) = report.filter(|h| h.period == period) {
            self.reports.retain(|h| h.period != period);
            self.reports.push(result);
        } else if current {
            self.failed = true;
        }
        !current
    }

    pub(super) fn leave(&mut self) {
        let limits = self.limits.take();
        *self = Self {
            limits,
            // spawn_blocking keeps running after the page goes away.
            // Its completion still owns the only available scan slot.
            reading: self.reading,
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

fn limit_bar(share: i64, elapsed: Option<f64>, color: Hsla, p: Palette) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            // GPUI's slash shader measures horizontal runs in device pixels.
            let scale = window.scale_factor() * std::f32::consts::SQRT_2;
            let hatch = pattern_slash(p.muted.opacity(0.32), 2. * scale, 3. * scale);
            window.paint_quad(gpui::fill(bounds, hatch).corner_radii(px(3.)));
            if share > 0 {
                let width = bounds.size.width * (share as f32 / 100.);
                let fill = Bounds::new(bounds.origin, size(width, bounds.size.height));
                window.paint_quad(gpui::fill(fill, color).corner_radii(px(3.).min(width / 2.)));
            }
            if let Some(elapsed) = elapsed {
                let x =
                    bounds.origin.x + bounds.size.width * (limits::percent(elapsed) as f32 / 100.);
                let tick = Bounds::new(
                    point(x - px(1.), bounds.origin.y - px(2.)),
                    size(px(2.), px(10.)),
                );
                window.paint_quad(gpui::fill(tick, p.foreground).corner_radii(px(1.)));
            }
        },
    )
    .w_full()
    .h(px(6.))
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

    pub fn display_limits(&mut self, limits: UsageView, cx: &mut Context<Self>) {
        self.general_state.usage.limits = Some(limits);
        cx.notify();
    }

    fn read_usage(&mut self, cx: &mut Context<Self>) {
        if !self.visible || self.onboarding || self.page != Page::Usage {
            return;
        }
        let Some(period) = self.general_state.usage.start_read() else {
            return;
        };
        let engine = self.general_state.engine.clone();
        let job = tokio::task::spawn_blocking(move || {
            engine.read_usage_history(UsageHistoryQuery { period })
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                let state = &mut this.general_state.usage;
                if state.finish_read(period, result.ok().and_then(Result::ok)) {
                    this.read_usage(cx);
                }
                if this.visible && !this.onboarding && this.page == Page::Usage {
                    cx.notify();
                }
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
        let p = self.palette;
        let mut group = actions().gap_0p5().p_0p5().bg(p.code).rounded(px(12.));
        for (index, &(value, label)) in choices.iter().enumerate() {
            let selected = value == current;
            group = group.child(
                Button::new((title, index))
                    .small()
                    .ghost()
                    .h(px(24.))
                    .px_3()
                    .rounded(px(8.))
                    .selected(selected)
                    .accessibility_label(label)
                    .text_color(if selected { p.foreground } else { p.muted })
                    .when(selected, |b| {
                        b.border_1()
                            .border_color(p.border)
                            .bg(if p.dark {
                                p.foreground.opacity(0.15)
                            } else {
                                p.background
                            })
                            .shadow(vec![
                                BoxShadow::new(
                                    px(0.),
                                    px(1.),
                                    hsla(0., 0., 0., if p.dark { 0.35 } else { 0.05 }),
                                )
                                .blur_radius(px(1.)),
                            ])
                    })
                    .child(
                        div()
                            .text_size(px((p.ui_size - 2.).max(10.)))
                            .font_weight(FontWeight::MEDIUM)
                            .child(label),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if value != current {
                            change(this, value, cx)
                        }
                    })),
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
                    if v != Metric::Limits && state.current().is_none() && !state.failed {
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
                .icon(IconName::RotateCw)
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
        let current = state.current();
        if state.failed && !state.reading {
            page = page.child(
                actions()
                    .child(self.error(if current.is_some() {
                        "Usage history could not be read again. Figures are from the last read."
                    } else {
                        "Usage history could not be read."
                    }))
                    .child(button("usage-retry", "Retry", cx, |this, _, cx| {
                        this.read_usage(cx)
                    })),
            );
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
                let card = self.card().p_3().gap_3().child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap_1p5()
                        .child(self.note(window.label.clone()).flex_1())
                        .child(
                            div()
                                .text_size(px(p.ui_size + 6.))
                                .line_height(px(p.ui_size + 6.))
                                .font_weight(FontWeight::MEDIUM)
                                .when(window.lowest <= 0.1, |e| e.text_color(p.danger))
                                .child(format!("{}%", limits::percent(window.left))),
                        )
                        .child(self.note("left")),
                );
                let mut meters = div()
                    .grid()
                    .grid_cols(if window.meters.len() > 1 { 2 } else { 1 })
                    .gap_x_4()
                    .gap_y_3();
                for meter in &window.meters {
                    let share = limits::percent(meter.left);
                    let color = if meter.left <= 0.1 { p.danger } else { p.muted };
                    let mut row = div()
                        .flex()
                        .items_baseline()
                        .gap_1p5()
                        .when_some(meter.label.clone(), |row, label| {
                            row.child(
                                self.note(label)
                                    .min_w_0()
                                    .truncate()
                                    .text_color(p.foreground),
                            )
                        })
                        .child(self.note(format!("{share}%")).flex_none().text_color(color));
                    if let Some(reset) = &meter.reset_label {
                        row = row.child(
                            div()
                                .ml_auto()
                                .flex_none()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    svg()
                                        .path("icons/arrow-rotate-cw.svg")
                                        .size(px(12.))
                                        .text_color(p.muted),
                                )
                                .child(self.note(reset.clone())),
                        );
                    } else if meter.awaiting_refresh {
                        row = row.child(self.note(limits::awaiting_refresh_label()).ml_auto());
                    }
                    meters = meters.child(column().gap_1p5().child(row).child(limit_bar(
                        share,
                        meter.elapsed,
                        color,
                        p,
                    )));
                }
                entry = entry.child(card.child(meters));
            }
            grid = grid.child(entry);
        }
        grid
    }

    fn history_panel(&self, history: &UsageHistory, metric: Metric, cx: &Context<Self>) -> Div {
        let totals = &history.totals;
        let tokens = totals.tokens;
        let report = history_summary(metric, totals, &history.providers);
        let scanned = chrono::DateTime::from_timestamp_millis(history.scanned_at_ms as i64)
            .map(|time| {
                format!(
                    "Last read {}. ",
                    time.with_timezone(&chrono::Local)
                        .format("%b %-d, %-I:%M %p")
                )
            })
            .unwrap_or_default();
        let mut panel = column().gap_8().child(self.note(format!(
            "{scanned}Includes local provider history from other apps. Saved Antigravity and OpenCode turn totals fill gaps and stay unpriced."
        )));
        let mut summary = column().gap_2().child(
            actions()
                .child(
                    div()
                        .text_size(px(self.palette.ui_size + 12.))
                        .line_height(px(34.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(report.total),
                )
                .child(self.note(report.label)),
        );
        for notice in report.notices {
            summary = summary.child(self.note(notice));
        }

        // Named profiles can share a provider. Keep historical rows after
        // removal, but only configured providers need an inactive row.
        let configured = self
            .checks
            .iter()
            .map(|check| check.provider.as_str())
            .chain(self.profiles.iter().map(|profile| match profile.driver {
                ProviderDriver::Codex => "Codex",
                ProviderDriver::Claude => "Claude",
            }));
        let mut inactive = Vec::new();
        for name in configured {
            if !inactive.contains(&name) {
                inactive.push(name);
            }
        }
        let mut breakdown = self.card();
        for provider in &history.providers {
            if provider.sessions == 0 && provider.totals.tokens.total_tokens == 0. {
                continue;
            }
            inactive.retain(|name| *name != provider.provider.as_str());
            let mut detail = session_count(u64::from(provider.sessions));
            if provider.totals.unpriced_tokens > 0. {
                detail.push_str(&format!(
                    " · {:.0} unpriced tokens",
                    provider.totals.unpriced_tokens
                ));
            }
            breakdown = breakdown.child(self.row(
                provider.provider.clone(),
                &detail,
                amount(
                    metric,
                    priced_amount(&provider.totals),
                    provider.totals.tokens.total_tokens,
                ),
            ));
        }
        let has_rows = !inactive.is_empty()
            || tokens.total_tokens > 0.
            || history.providers.iter().any(|p| p.sessions > 0);
        for provider in inactive {
            breakdown = breakdown.child(self.row(
                provider.to_owned(),
                "No usage reported in this period.",
                div(),
            ));
        }
        panel = panel.child(summary.when(has_rows, |s| s.child(breakdown)));
        if tokens.total_tokens == 0. {
            return panel;
        }
        let coverage = priced_amount(totals);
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

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::UsageTotals;

    #[::core::prelude::v1::test]
    fn failed_reread_keeps_the_selected_period_and_its_original_scan_time() {
        use UsagePeriod::*;
        let mut usage = Usage {
            metric: Metric::Cost,
            ..Default::default()
        };
        let report = |period, scanned_at_ms| UsageHistory {
            period,
            scanned_at_ms,
            since_ms: 0.,
            until_ms: scanned_at_ms,
            bucket_size: bytebite_code_contracts::UsageBucketSize::Day,
            totals: UsageTotals {
                cost_usd: scanned_at_ms / 100.,
                ..Default::default()
            },
            providers: vec![],
            models: vec![],
            buckets: vec![],
            claude_subagents: None,
        };
        for (period, time) in [(Past30Days, 100.), (Past7Days, 200.)] {
            usage.period = Some(period);
            assert_eq!(usage.start_read(), Some(period));
            assert!(!usage.finish_read(period, Some(report(period, time))));
        }
        usage.period = Some(Past30Days);
        assert_eq!(usage.start_read(), Some(Past30Days));
        assert!(!usage.finish_read(Past30Days, None));
        assert!(usage.failed);
        assert_eq!(usage.current(), Some(&report(Past30Days, 100.)));
        assert_eq!(usage.start_read(), Some(Past30Days));
        assert!(!usage.finish_read(Past30Days, Some(report(Past30Days, 300.))));
        assert_eq!(usage.current(), Some(&report(Past30Days, 300.)));
        assert!(!usage.failed);
    }

    #[::core::prelude::v1::test]
    fn leaving_during_a_scan_never_starts_parallel_or_hidden_reads() {
        use UsagePeriod::*;
        let mut usage = Usage {
            metric: Metric::Tokens,
            ..Default::default()
        };
        assert_eq!(usage.start_read(), Some(Past30Days));
        for period in [Past7Days, Past24Hours, Past90Days] {
            usage.leave();
            usage.metric = Metric::Cost;
            usage.period = Some(period);
            assert_eq!(usage.start_read(), None);
        }
        assert!(usage.finish_read(Past30Days, None));
        assert_eq!(usage.start_read(), Some(Past90Days));
        usage.leave();
        assert!(!usage.finish_read(Past90Days, None));
        assert_eq!(usage.start_read(), None);
    }
}
