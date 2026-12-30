//! Distinguish empty periods, incomplete sources and unpriced reports.
use super::{Metric, limits};
use bytebite_code_contracts::{
    ClaudeSubagentUsage, UsageProviderHistory, UsageSourceState, UsageTotals,
};

pub(super) fn token_count(tokens: f64) -> String {
    for (unit, suffix) in [(1e12, "T"), (1e9, "B"), (1e6, "M"), (1e3, "K")] {
        if tokens >= unit {
            let scaled = tokens / unit;
            let digits = if scaled >= 100. {
                0
            } else if scaled >= 10. {
                1
            } else {
                2
            };
            let rounded = format!("{scaled:.digits$}");
            let number = if digits == 0 {
                &rounded
            } else {
                rounded.trim_end_matches('0').trim_end_matches('.')
            };
            return format!("{number}{suffix}");
        }
    }
    format!("{tokens:.0}")
}

pub(super) fn usd(value: f64) -> String {
    if value > 0. && value < 0.005 {
        "<$0.01".to_owned()
    } else {
        format!("${value:.2}")
    }
}

pub(super) fn amount(metric: Metric, cost: Option<f64>, tokens: f64) -> String {
    if metric == Metric::Tokens {
        token_count(tokens)
    } else {
        cost.map_or_else(|| "Unpriced".to_owned(), usd)
    }
}

fn reported_label(reported: f64) -> String {
    if reported == 0. {
        "Free".into()
    } else {
        format!("{} reported", usd(reported))
    }
}

pub(super) fn cost_label(cost: Option<f64>, reported: Option<f64>) -> String {
    match (cost, reported) {
        (None, _) => "Unpriced".into(),
        (Some(total), None) => usd(total),
        (Some(total), Some(part)) if total > part => {
            format!("{} + {} estimated", reported_label(part), usd(total - part))
        }
        (_, Some(part)) => reported_label(part),
    }
}

pub(super) fn share(part: f64, total: f64) -> String {
    let fraction = if total > 0. { part / total } else { 0. };
    match limits::percent(fraction) {
        0 if fraction > 0. => "<1%".to_owned(),
        100 if fraction < 1. => ">99%".to_owned(),
        value => format!("{value}%"),
    }
}

pub(super) fn provider_detail(
    metric: Metric,
    provider: &UsageProviderHistory,
    all: &UsageTotals,
) -> String {
    let totals = &provider.totals;
    let tokens = totals.tokens.total_tokens;
    let cost = priced_amount(totals);
    let reported = totals.cost_by_type.reported_usd;
    let mut detail = session_count(u64::from(provider.sessions));
    if metric == Metric::Tokens {
        detail.push_str(&format!(
            " · {} of tokens · {}",
            share(tokens, all.tokens.total_tokens),
            cost_label(cost, reported)
        ));
    } else {
        if let Some(value) = cost {
            detail.push_str(&format!(" · {} of cost", share(value, all.cost_usd)));
        }
        detail.push_str(&format!(" · {} tokens", token_count(tokens)));
        if let Some(value) = reported {
            detail.push_str(&format!(" · {}", reported_label(value)));
        }
    }
    if cost.is_some() && totals.unpriced_tokens > 0. {
        detail.push_str(&format!(
            " · {} unpriced",
            token_count(totals.unpriced_tokens)
        ));
    }
    detail
}

pub(super) fn subagent_note(stats: &ClaudeSubagentUsage) -> String {
    let replies = |count| {
        if count == 1 {
            "1 reply".to_owned()
        } else {
            format!("{count} replies")
        }
    };
    let mut note = format!(
        "Cache writes include {} tokens from Claude native subagents across {}.",
        token_count(stats.cache_write_tokens),
        replies(stats.responses)
    );
    if stats.resumed_responses > 0 {
        note.push_str(&format!(
            " After gaps of at least 5 minutes, {} accounted for {} of those tokens",
            replies(stats.resumed_responses),
            token_count(stats.resumed_cache_write_tokens)
        ));
        if stats.cache_write_tokens > 0. {
            note.push_str(&format!(
                " ({})",
                share(stats.resumed_cache_write_tokens, stats.cache_write_tokens)
            ));
        }
        if stats.resumed_responses > 1 {
            note.push_str(&format!(
                ", up to {} in one reply",
                token_count(stats.largest_resumed_cache_write_tokens)
            ));
        }
        note.push('.');
    }
    note
}

fn session_count(count: u64) -> String {
    format!(
        "{count} {}",
        if count == 1 { "session" } else { "sessions" }
    )
}

// Call only for counted reports. A real zero-token Session can have a
// zero price. An empty period has no amount at all.
pub(super) fn priced_amount(totals: &UsageTotals) -> Option<f64> {
    (totals.unpriced_tokens == 0. || totals.tokens.total_tokens > totals.unpriced_tokens)
        .then_some(totals.cost_usd)
}

pub(super) struct HistorySummary {
    pub(super) total: String,
    pub(super) label: String,
    pub(super) notices: Vec<String>,
}

pub(super) fn history_summary(
    metric: Metric,
    totals: &UsageTotals,
    providers: &[UsageProviderHistory],
) -> HistorySummary {
    let mut notices = Vec::new();
    let mut sessions = 0_u64;
    let mut incomplete = false;
    for provider in providers {
        sessions += u64::from(provider.sessions);
        if let Some(count) = provider.skipped_prompt_turns.filter(|n| *n > 0) {
            incomplete = true;
            let noun = if count == 1 { "turn" } else { "turns" };
            notices.push(format!(
                "{} totals exclude {count} {noun} without a complete token count.",
                provider.provider
            ));
        }
        for source in &provider.sources {
            let name = &provider.provider;
            let directory = &source.directory;
            let notice = match &source.state {
                UsageSourceState::Complete => continue,
                UsageSourceState::Missing => format!("{name}: no session history at {directory}."),
                UsageSourceState::Unreadable { message } => {
                    incomplete = true;
                    format!("{name}: {directory} could not be read ({message}).")
                }
                UsageSourceState::Partial {
                    unreadable_files,
                    malformed_records,
                } => {
                    incomplete = true;
                    let mut reasons = Vec::new();
                    if *unreadable_files != 0 {
                        let noun = if *unreadable_files == 1 {
                            "file"
                        } else {
                            "files"
                        };
                        reasons.push(format!("{unreadable_files} {noun} could not be read"));
                    }
                    if *malformed_records != 0 {
                        let noun = if *malformed_records == 1 {
                            "record was"
                        } else {
                            "records were"
                        };
                        reasons.push(format!("{malformed_records} {noun} skipped"));
                    }
                    if reasons.is_empty() {
                        reasons.push("some history could not be read".into());
                    }
                    format!("{name}: {}. Totals may be low.", reasons.join(" and "))
                }
            };
            notices.push(notice);
        }
    }
    let tokens = totals.tokens.total_tokens;
    let mut label = session_count(sessions);
    let total = if tokens == 0. && sessions == 0 {
        notices.push(
            if incomplete {
                "No complete usage reports in this period."
            } else {
                "No provider session history in this period."
            }
            .to_owned(),
        );
        "—".to_owned()
    } else {
        let price = priced_amount(totals);
        if metric == Metric::Cost && price.is_some() {
            label.push_str(if incomplete || totals.unpriced_tokens > 0. {
                " · Partial API estimate"
            } else {
                " · API estimate"
            });
        }
        amount(metric, price, tokens)
    };
    if metric == Metric::Cost
        && let Some(reported) = totals.cost_by_type.reported_usd
    {
        notices.push(if reported == 0. {
            "Includes free requests.".into()
        } else {
            format!("{} · excluded from cost by type", reported_label(reported))
        });
    }
    if totals.unpriced_tokens > 0. && tokens > 0. {
        notices.push(format!(
            "{} of tokens priced · {} unpriced",
            share(tokens - totals.unpriced_tokens, tokens),
            token_count(totals.unpriced_tokens)
        ));
    }
    HistorySummary {
        total,
        label,
        notices,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn reported_cost_is_identified_once_even_when_free_or_mixed_with_estimates() {
        let mut totals = UsageTotals::default();
        totals.tokens.total_tokens = 100.;
        totals.cost_by_type.reported_usd = Some(0.);
        let free = history_summary(Metric::Cost, &totals, &[]);
        assert_eq!(free.total, "$0.00");
        assert_eq!(free.notices, ["Includes free requests."]);

        totals.cost_usd = 1.25;
        totals.cost_by_type.input_usd = 0.25;
        totals.cost_by_type.reported_usd = Some(1.);
        totals.unpriced_tokens = 20.;
        let mixed = history_summary(Metric::Cost, &totals, &[]);
        assert_eq!(mixed.total, "$1.25");
        assert_eq!(
            mixed.notices,
            [
                "$1.00 reported · excluded from cost by type",
                "80% of tokens priced · 20 unpriced"
            ]
        );
        assert_eq!(
            history_summary(Metric::Tokens, &totals, &[]).notices,
            ["80% of tokens priced · 20 unpriced"]
        );
    }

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

    #[::core::prelude::v1::test]
    fn excluded_turns_remain_visible_with_or_without_counted_sessions() {
        let mut providers = vec![UsageProviderHistory {
            provider: "OpenCode".into(),
            sessions: 0,
            totals: Default::default(),
            skipped_prompt_turns: Some(1),
            sources: vec![],
        }];
        let mut totals = UsageTotals::default();
        let empty = history_summary(Metric::Cost, &totals, &providers);
        assert_eq!(empty.total, "—");
        assert_eq!(empty.label, "0 sessions");
        assert_eq!(
            empty.notices,
            [
                "OpenCode totals exclude 1 turn without a complete token count.",
                "No complete usage reports in this period."
            ]
        );
        providers.push(UsageProviderHistory {
            provider: "Claude".into(),
            sessions: 1,
            totals,
            skipped_prompt_turns: None,
            sources: vec![],
        });
        let zero = history_summary(Metric::Cost, &totals, &providers);
        assert_eq!(zero.total, "$0.00");
        assert_eq!(zero.label, "1 session · Partial API estimate");
        totals.tokens.total_tokens = 100.;
        totals.cost_usd = 1.25;
        providers[1].totals = totals;
        let counted = history_summary(Metric::Cost, &totals, &providers);
        assert_eq!(counted.total, "$1.25");
        assert_eq!(counted.label, "1 session · Partial API estimate");
        assert_eq!(counted.notices, [empty.notices[0].clone()]);
        assert_eq!(
            history_summary(Metric::Tokens, &totals, &providers).total,
            "100"
        );
    }
}
