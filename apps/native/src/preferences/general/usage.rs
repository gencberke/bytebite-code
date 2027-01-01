//! Settings uses the same provider and account grouping as the Usage button.
//! The more expensive local history scan starts only on Cost or Tokens.
mod breakdown;
mod chart;
mod summary;
use super::*;
use crate::usage::limits::{self, UsageView};
use bytebite_code_contracts::{ProviderDriver, UsageHistory, UsageHistoryQuery, UsagePeriod};
use summary::{amount, history_summary, priced_amount, token_count};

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
        let p = Palette::current(cx);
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
                header = header.child(self.note(label, cx));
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
                .icon(crate::preferences::dialog::glyph("arrow-rotate-cw"))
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
            return page.child(self.limits_panel(state.limits.as_ref(), cx));
        }
        let current = state.current();
        if state.failed && !state.reading {
            page = page.child(
                actions()
                    .child(self.error(
                        if current.is_some() {
                            "Usage history could not be read again. Figures are from the last read."
                        } else {
                            "Usage history could not be read."
                        },
                        cx,
                    ))
                    .child(button("usage-retry", "Retry", cx, |this, _, cx| {
                        this.read_usage(cx)
                    })),
            );
        }
        if state.reading {
            page = page.child(self.note("Reading usage…", cx));
        }
        if let Some(history) = current {
            page = page.child(self.history_panel(history, state.metric, cx));
        }
        page
    }

    fn limits_panel(&self, view: Option<&UsageView>, cx: &App) -> Div {
        let Some(view) = view.filter(|v| !v.providers.is_empty()) else {
            return self.note(limits::no_provider_limits_label(), cx);
        };
        let width = self.content_width();
        let card_width = if width >= 576. {
            (width - 24.) / 2.
        } else {
            width
        };
        let p = Palette::current(cx);
        let mut grid = div().flex().flex_wrap().gap_6();
        for provider in &view.providers {
            let mut entry = column().gap_2().w(px(card_width)).child(
                actions()
                    .child(self.settings_provider_mark(&provider.provider, cx))
                    .child(
                        div()
                            .flex_1()
                            .font_weight(FontWeight::MEDIUM)
                            .child(provider.provider.clone()),
                    )
                    .when_some(provider.plan.clone(), |row, plan| {
                        row.child(self.note(plan, cx))
                    }),
            );
            if let Some(reason) = &provider.unavailable {
                entry = entry.child(self.note(reason.clone(), cx));
            }
            for window in &provider.windows {
                let card = self.card(cx).p_3().gap_3().child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap_1p5()
                        .child(self.note(window.label.clone(), cx).flex_1())
                        .child(
                            div()
                                .text_size(px(p.ui_size + 6.))
                                .line_height(px(p.ui_size + 6.))
                                .font_weight(FontWeight::MEDIUM)
                                .when(window.lowest <= 0.1, |e| e.text_color(p.danger))
                                .child(format!("{}%", limits::percent(window.left))),
                        )
                        .child(self.note("left", cx)),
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
                                self.note(label, cx)
                                    .min_w_0()
                                    .truncate()
                                    .text_color(p.foreground),
                            )
                        })
                        .child(
                            self.note(format!("{share}%"), cx)
                                .flex_none()
                                .text_color(color),
                        );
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
                                .child(self.note(reset.clone(), cx)),
                        );
                    } else if meter.awaiting_refresh {
                        row = row.child(self.note(limits::awaiting_refresh_label(), cx).ml_auto());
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
        ), cx));
        let coverage = priced_amount(totals);
        let estimate = self.note(report.label, cx).id("usage-estimate").when(
            metric == Metric::Cost && coverage.is_some(),
            |label| label.tooltip(|window, cx| {
                crate::tooltip::Tooltip::new(concat!(
                    "Uses provider-reported costs when available and standard API rates otherwise. ",
                    "Plan limits and subscription charges are separate."
                )).build(window, cx)
            }),
        );
        let mut summary = column().gap_4().child(
            column()
                .gap_1()
                .child(
                    div()
                        .text_size(px(Palette::current(cx).ui_size + 12.))
                        .line_height(px(34.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(report.total),
                )
                .child(estimate),
        );
        for notice in report.notices {
            summary = summary.child(self.note(notice, cx));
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
        let active: Vec<_> = history
            .providers
            .iter()
            .filter(|p| p.sessions > 0 || p.totals.tokens.total_tokens > 0.)
            .collect();
        let chart = (tokens.total_tokens > 0.
            && !history.buckets.is_empty()
            && (metric == Metric::Tokens || coverage.is_some()))
        .then(|| self.history_chart(history, &active, metric, cx));
        // Keep the chart in engine order even when ranking the legend by usage.
        let mut legend = active.clone();
        legend.sort_by(|a, b| {
            let by_tokens = b
                .totals
                .tokens
                .total_tokens
                .total_cmp(&a.totals.tokens.total_tokens);
            if metric == Metric::Cost {
                b.totals
                    .cost_usd
                    .total_cmp(&a.totals.cost_usd)
                    .then(by_tokens)
            } else {
                by_tokens
            }
        });
        for provider in legend {
            let name = &provider.provider;
            inactive.retain(|p| *p != name.as_str());
            let entry = &provider.totals;
            summary = summary.child(
                column()
                    .gap_1()
                    .child(
                        actions()
                            .child(
                                div()
                                    .size(px(8.))
                                    .rounded_full()
                                    .bg(self.series_ink(name, cx)),
                            )
                            .child(self.settings_provider_mark(name, cx))
                            .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                            .child(div().font_weight(FontWeight::MEDIUM).child(amount(
                                metric,
                                priced_amount(entry),
                                entry.tokens.total_tokens,
                            ))),
                    )
                    .child(self.note(summary::provider_detail(metric, provider, totals), cx)),
            );
        }
        for provider in inactive {
            summary = summary.child(
                column()
                    .gap_1()
                    .child(
                        actions()
                            .child(self.settings_provider_mark(provider, cx))
                            .child(provider.to_owned()),
                    )
                    .child(self.note("No usage reported in this period.", cx)),
            );
        }
        let width = self.content_width();
        panel = panel.child(match chart {
            Some(chart) if width >= 576. => div()
                .flex()
                .gap_8()
                .child(summary.w(px(240.)))
                .child(chart.flex_1()),
            Some(chart) => column().gap_8().child(summary).child(chart),
            None => summary,
        });
        if tokens.total_tokens == 0. {
            return panel;
        }
        let hourly = history.bucket_size == bytebite_code_contracts::UsageBucketSize::Hour;
        let mut grid = actions().gap_y_4().gap_x_6();
        let columns = if width >= 660. {
            6.
        } else if width >= 400. {
            3.
        } else {
            2.
        };
        for (label, value) in [
            ("Processed tokens", token_count(tokens.total_tokens)),
            ("Input", token_count(tokens.input_tokens)),
            ("Cache read", token_count(tokens.cache_read_tokens)),
            ("Cache write", token_count(tokens.cache_write_tokens)),
            ("Output", token_count(tokens.output_tokens)),
            (
                "Est. cache savings",
                amount(Metric::Cost, coverage.map(|_| totals.cache_savings_usd), 0.),
            ),
        ] {
            grid = grid.child(
                column()
                    .gap_1()
                    .w(px(((width + 24.) / columns - 24.).floor().max(1.)))
                    .child(self.note(label, cx))
                    .child(div().font_weight(FontWeight::MEDIUM).child(value)),
            );
        }
        let mut values = column().gap_3().child(grid);
        if metric == Metric::Tokens
            && let Some(stats) = &history.claude_subagents
        {
            values = values.child(self.note(summary::subagent_note(stats), cx));
        }
        panel = panel.child(self.section("Totals", values, cx));
        if let Some(split) = self.type_split(metric, totals, cx) {
            panel = panel.child(split);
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
        let table = if by_time {
            self.time_table(history, &active, metric, hourly, cx)
        } else {
            self.model_table(history, metric, cx)
        };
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
    if let Some(d) = chrono::DateTime::from_timestamp_millis(item.start_ms as i64) {
        return d
            .with_timezone(&chrono::Local)
            .format(if hourly { "%-I %p" } else { "%b %-d" })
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
