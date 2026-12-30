//! Metrics and breakdowns from the selected report. Never reprice a bucket or model.
use super::*;
use bytebite_code_contracts::{UsageHistoryBucket, UsageProviderHistory, UsageTotals};

fn type_values(metric: Metric, totals: &UsageTotals) -> [f64; 4] {
    let t = totals.tokens;
    let c = totals.cost_by_type;
    if metric == Metric::Tokens {
        [
            t.input_tokens,
            t.cache_read_tokens,
            t.cache_write_tokens,
            t.output_tokens,
        ]
    } else {
        // Reported amounts have no reliable per-token attribution.
        [
            c.input_usd,
            c.cache_read_usd,
            c.cache_write_usd,
            c.output_usd,
        ]
    }
}

fn bucket_cost(bucket: &UsageHistoryBucket) -> String {
    if bucket
        .providers
        .iter()
        .any(|p| p.tokens.total_tokens > 0. && p.cost_usd.is_some())
    {
        summary::usd(bucket.cost_usd)
    } else {
        "—".into()
    }
}

fn measures(metric: Metric, cost: String, tokens: String) -> (String, String) {
    if metric == Metric::Tokens {
        (tokens, cost)
    } else {
        (cost, tokens)
    }
}

impl Preferences {
    pub(super) fn type_split(&self, metric: Metric, totals: &UsageTotals) -> Option<Div> {
        let values = type_values(metric, totals);
        let total = values.iter().sum::<f64>();
        if total <= 0. {
            return None;
        }
        let [output, write, input, read] = chart::chart_inks(self.palette);
        let mut bar = div().flex().gap_0p5().h(px(8.));
        let mut legend = actions().gap_x_4().gap_y_1();
        for ((name, value), color) in ["Input", "Cache read", "Cache write", "Output"]
            .into_iter()
            .zip(values)
            .zip([input, read, write, output])
        {
            if value <= 0. {
                continue;
            }
            let label = amount(metric, Some(value), value);
            let tip = format!("{name} · {label} · {}", summary::share(value, total));
            bar = bar.child(
                div()
                    .id(name)
                    .flex_basis(px(0.))
                    .flex_grow((value / total) as f32)
                    .min_w(px(4.))
                    .h_full()
                    .rounded(px(2.))
                    .bg(color)
                    .tooltip(move |w, cx| {
                        gpui_component::tooltip::Tooltip::new(tip.clone()).build(w, cx)
                    }),
            );
            legend = legend.child(
                actions()
                    .gap_1p5()
                    .child(div().size(px(8.)).rounded(px(2.)).bg(color))
                    .child(self.note(name))
                    .child(self.note(label).text_color(self.palette.foreground)),
            );
        }
        Some(self.section(
            if metric == Metric::Tokens {
                "Tokens by type"
            } else {
                "Cost by type"
            },
            column().gap_2().child(bar).child(legend),
        ))
    }

    pub(super) fn time_table(
        &self,
        history: &UsageHistory,
        active: &[&UsageProviderHistory],
        metric: Metric,
        hourly: bool,
    ) -> Div {
        let mut table = column().gap_3();
        let wide = self.content_width() >= (active.len() + 3) as f32 * self.palette.ui_size * 7.;
        let cell = || div().flex_1().min_w_0().text_right();
        let row = || div().flex().gap_2();
        let (_, other) = measures(metric, "Cost".into(), "Tokens".into());
        if wide {
            let mut head = row().child(self.note(if hourly { "Hour" } else { "Day" }).flex_1());
            for provider in active {
                head = head.child(cell().child(self.note(provider.provider.clone())));
            }
            table = table.child(
                head.child(cell().child(self.note("Total")))
                    .child(cell().child(self.note(other))),
            );
        }
        for bucket in history
            .buckets
            .iter()
            .rev()
            .filter(|b| b.tokens.total_tokens > 0.)
        {
            let label = period_label(bucket, hourly);
            let (total, secondary) = measures(
                metric,
                bucket_cost(bucket),
                token_count(bucket.tokens.total_tokens),
            );
            let mut line = if wide {
                row().child(div().flex_1().child(label.clone()))
            } else {
                actions()
            };
            for provider in active {
                let name = &provider.provider;
                let text = chart::point_value(bucket, name, metric)
                    .map_or_else(|| "—".into(), |v| amount(metric, Some(v), v));
                line = line.child(if wide {
                    cell().child(self.note(text))
                } else {
                    self.note(format!("{name} {text}"))
                });
            }
            table = table.child(if wide {
                line.child(cell().child(total))
                    .child(cell().child(self.note(secondary)))
            } else {
                column()
                    .gap_1()
                    .child(
                        actions()
                            .child(div().flex_1().child(label))
                            .child(total)
                            .child(self.note(secondary)),
                    )
                    .child(line)
            });
        }
        table
    }

    pub(super) fn model_table(&self, history: &UsageHistory, metric: Metric) -> Div {
        let mut models: Vec<_> = history.models.iter().collect();
        if metric == Metric::Tokens {
            models.sort_by(|a, b| b.tokens.total_tokens.total_cmp(&a.tokens.total_tokens));
        }
        let (first, last) = measures(metric, "Cost".into(), "Tokens".into());
        let row = || div().flex().gap_3().items_start();
        let rank = || div().w(px(24.));
        let cost_width = px(self.palette.ui_size * 8.);
        let tokens_width = px(self.palette.ui_size * 5.);
        let value = |is_cost| {
            div()
                .w(if is_cost { cost_width } else { tokens_width })
                .text_right()
        };
        let percent = || div().w(px(self.palette.ui_size * 4.)).text_right();
        let cost_first = metric == Metric::Cost;
        let wide = self.content_width() >= self.palette.ui_size * 34.;
        let mut table = column().gap_4();
        if wide {
            table = table.child(
                row()
                    .child(rank().child(self.note("#")))
                    .child(self.note("Model").flex_1())
                    .child(value(cost_first).child(self.note(first)))
                    .child(percent().child(self.note("Share")))
                    .child(value(!cost_first).child(self.note(last))),
            );
        }
        let peak = models.first().map_or(0., |m| {
            if cost_first {
                m.cost_usd.unwrap_or_default()
            } else {
                m.tokens.total_tokens
            }
        });
        for (index, model) in models.into_iter().enumerate() {
            let tokens = model.tokens.total_tokens;
            let cost = summary::cost_label(
                model.cost_usd,
                model.cost_by_type.and_then(|s| s.reported_usd),
            );
            let (primary, secondary) = measures(metric, cost, token_count(tokens));
            let (part, whole) = if cost_first {
                (model.cost_usd, history.totals.cost_usd)
            } else {
                (Some(tokens), history.totals.tokens.total_tokens)
            };
            let share = part.map(|n| summary::share(n, whole)).unwrap_or_default();
            let mut name = column().gap_1p5().flex_1().child(
                row()
                    .child(self.settings_provider_mark(&model.provider))
                    .child(div().min_w_0().flex_1().child(model.model.clone())),
            );
            if let Some(n) = part.filter(|&n| n > 0. && peak > 0.) {
                name = name.child(
                    div().max_w(px(192.)).h(px(2.)).child(
                        div()
                            .h_full()
                            .min_w(px(8.))
                            .w(relative((n / peak) as f32))
                            .rounded_full()
                            .bg(self.series_ink(&model.provider)),
                    ),
                );
            }
            let line = row()
                .child(rank().child(self.note((index + 1).to_string())))
                .child(name);
            table = table.child(if wide {
                line.child(value(cost_first).child(primary))
                    .child(percent().child(self.note(share)))
                    .child(value(!cost_first).child(self.note(secondary)))
            } else {
                column().gap_1().child(line).child(
                    actions()
                        .child(primary)
                        .child(self.note(share))
                        .child(self.note(secondary)),
                )
            });
        }
        table
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::{UsageBucketProvider, UsageTokenTotals};

    #[::core::prelude::v1::test]
    fn bucket_distinguishes_no_activity_unknown_prices_and_free_requests() {
        let mut bucket = UsageHistoryBucket {
            start_ms: 0.,
            day: "2026-12-30".into(),
            tokens: UsageTokenTotals {
                total_tokens: 20.,
                ..Default::default()
            },
            cost_usd: 0.,
            providers: vec![UsageBucketProvider {
                provider: "OpenCode".into(),
                tokens: UsageTokenTotals {
                    total_tokens: 20.,
                    ..Default::default()
                },
                cost_usd: None,
            }],
        };
        assert_eq!(chart::point_value(&bucket, "Codex", Metric::Cost), Some(0.));
        assert_eq!(chart::point_value(&bucket, "OpenCode", Metric::Cost), None);
        assert_eq!(
            chart::point_value(&bucket, "OpenCode", Metric::Tokens),
            Some(20.)
        );
        assert_eq!(bucket_cost(&bucket), "—");
        bucket.providers[0].cost_usd = Some(0.);
        assert_eq!(bucket_cost(&bucket), "$0.00");
    }
}
