//! Stacked provider history. A gap in pricing breaks its own series only.
use super::*;
use bytebite_code_contracts::{UsageHistoryBucket, UsageProviderHistory};

pub(super) fn chart_inks(p: Palette) -> [Hsla; 4] {
    let ink = p.foreground;
    [
        ink,
        ink.opacity(if p.dark { 0.66 } else { 0.70 }),
        ink.opacity(if p.dark { 0.42 } else { 0.46 }),
        ink.opacity(if p.dark { 0.22 } else { 0.24 }),
    ]
}

// No activity is zero. Activity without a price is unknown.
pub(super) fn point_value(bucket: &UsageHistoryBucket, name: &str, metric: Metric) -> Option<f64> {
    let Some(part) = bucket.providers.iter().find(|p| p.provider == name) else {
        return Some(0.);
    };
    if metric == Metric::Tokens {
        Some(part.tokens.total_tokens)
    } else {
        part.cost_usd
    }
}

fn scale(peak: f64) -> (f64, usize) {
    if peak <= 0. {
        return (0., 0);
    }
    let rough = peak / 3.;
    let magnitude = 10_f64.powf(rough.log10().floor());
    if magnitude == 0. {
        return (peak, 1);
    }
    let step = [1., 2., 2.5, 5., 10.]
        .into_iter()
        .map(|n| n * magnitude)
        .find(|&n| n >= rough)
        .unwrap_or(peak);
    (step, (peak / step - 1e-9).ceil() as usize)
}

fn tick(metric: Metric, value: f64, max: f64) -> String {
    if metric == Metric::Tokens {
        token_count(value)
    } else if value == 0. || max >= 10. {
        format!("${value:.0}")
    } else {
        // Keep at least two decimals, and enough precision to separate sub-cent ticks.
        let precise = format!("${value:.10}");
        let trimmed = precise.trim_end_matches('0');
        if trimmed.len() < precise.len() - 8 {
            format!("${value:.2}")
        } else {
            trimmed.to_owned()
        }
    }
}

impl Preferences {
    pub(super) fn series_ink(&self, name: &str, cx: &App) -> Hsla {
        let [codex, claude, opencode, other] = chart_inks(Palette::current(cx));
        match name {
            "Codex" => codex,
            "Claude" if self.appearance.provider_colors => rgb(0xd97757).into(),
            "Claude" => claude,
            "OpenCode" => opencode,
            "Antigravity" if self.appearance.provider_colors => rgb(0x3186ff).into(),
            _ => other,
        }
    }

    pub(super) fn history_chart(
        &self,
        history: &UsageHistory,
        providers: &[&UsageProviderHistory],
        metric: Metric,
        cx: &App,
    ) -> Div {
        const HEIGHT: f32 = 160.;
        let hourly = history.bucket_size == bytebite_code_contracts::UsageBucketSize::Hour;
        let title = match (metric, hourly) {
            (Metric::Tokens, true) => "Hourly tokens",
            (Metric::Tokens, false) => "Daily tokens",
            (_, true) => "Hourly cost",
            (_, false) => "Daily cost",
        };
        let buckets = &history.buckets;
        let peak = buckets
            .iter()
            .map(|b| {
                if metric == Metric::Tokens {
                    b.tokens.total_tokens
                } else {
                    b.cost_usd
                }
            })
            .fold(0., f64::max);
        let (step, ticks) = scale(if metric == Metric::Tokens && peak > 0. {
            peak.max(3.)
        } else {
            peak
        });
        let max = step * ticks as f64;
        let mut axis_width = 48_f32;
        let mut axis = div().relative().h(px(HEIGHT)).flex_shrink_0();
        let mut plot = div().relative().flex_1().min_w_0().h(px(HEIGHT));
        for i in 0..=ticks {
            let offset = HEIGHT * (1. - i as f32 / ticks.max(1) as f32);
            plot = plot.child(
                div()
                    .absolute()
                    .top(px(offset))
                    .w_full()
                    .h(px(1.))
                    .bg(Palette::current(cx).border),
            );
            let label = tick(metric, step * i as f64, max);
            axis_width = axis_width.max(label.len() as f32 * Palette::current(cx).ui_size * 0.6);
            axis = axis.child(
                self.note(label, cx)
                    .absolute()
                    .right_0()
                    .top(px(offset - (Palette::current(cx).ui_size + 2.) / 2.)),
            );
        }
        let mut labels = div().flex().justify_between().mr(px(axis_width + 8.));
        if !buckets.is_empty() {
            let last = buckets.len() - 1;
            for (i, bucket) in buckets.iter().enumerate() {
                if i == 0 || i == last || i == last / 2 {
                    labels = labels.child(self.note(period_label(bucket, hourly), cx));
                }
            }
        }
        if max > 0. {
            let series: Vec<_> = providers
                .iter()
                .map(|provider| {
                    let values: Vec<_> = buckets
                        .iter()
                        .map(|bucket| point_value(bucket, &provider.provider, metric))
                        .collect();
                    (self.series_ink(&provider.provider, cx), values)
                })
                .collect();
            let count = buckets.len();
            plot = plot.child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        let mut base = vec![0.; count];
                        for (ink, values) in series {
                            paint_series(window, bounds, metric, max, ink, &base, &values);
                            for (below, value) in base.iter_mut().zip(values) {
                                *below += value.unwrap_or_default();
                            }
                        }
                    },
                )
                .size_full(),
            );
        }
        column()
            .gap_2()
            .child(div().font_weight(FontWeight::MEDIUM).child(title))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(plot)
                    .child(axis.w(px(axis_width))),
            )
            .child(labels)
    }
}

fn paint_series(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    metric: Metric,
    max: f64,
    ink: Hsla,
    base: &[f64],
    values: &[Option<f64>],
) {
    let count = values.len();
    let pos = |index: usize, value: f64| {
        point(
            bounds.left() + bounds.size.width * (index as f32 / (count - 1).max(1) as f32),
            bounds.bottom() - bounds.size.height * (value / max) as f32,
        )
    };
    let mut start = 0;
    while start < count {
        let Some(first) = values[start] else {
            start += 1;
            continue;
        };
        let mut end = start + 1;
        while end < count && values[end].is_some() {
            if metric == Metric::Cost && values[end - 1] == Some(0.) && values[end] == Some(0.) {
                break;
            }
            end += 1;
        }
        let top = pos(start, base[start] + first);
        if end > start + 1 {
            let mut area = PathBuilder::fill();
            let mut line = PathBuilder::stroke(px(1.5));
            area.move_to(top);
            line.move_to(top);
            for i in start + 1..end {
                let next = pos(i, base[i] + values[i].unwrap_or_default());
                area.line_to(next);
                line.line_to(next);
            }
            for i in (start..end).rev() {
                area.line_to(pos(i, base[i]));
            }
            area.close();
            if let Ok(path) = area.build() {
                window.paint_path(path, ink.opacity(0.2));
            }
            if let Ok(path) = line.build() {
                window.paint_path(path, ink);
            }
        } else if first > 0. {
            let dot = Bounds::new(top - point(px(2.), px(2.)), size(px(4.), px(4.)));
            window.paint_quad(gpui::fill(dot, ink).corner_radii(px(2.)));
        }
        start = end;
    }
}
