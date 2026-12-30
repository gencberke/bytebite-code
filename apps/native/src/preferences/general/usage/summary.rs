//! Distinguish empty periods, incomplete sources and unpriced reports.
use super::{Metric, amount, limits};
use bytebite_code_contracts::{UsageProviderHistory, UsageSourceState, UsageTotals};

pub(super) fn session_count(count: u64) -> String {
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
    if totals.unpriced_tokens > 0. && tokens > 0. {
        let priced = tokens - totals.unpriced_tokens;
        let share = match limits::percent(priced / tokens) {
            0 if priced > 0. => "<1%".to_owned(),
            100 => ">99%".to_owned(),
            value => format!("{value}%"),
        };
        notices.push(format!(
            "{share} of tokens priced · {:.0} unpriced",
            totals.unpriced_tokens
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
