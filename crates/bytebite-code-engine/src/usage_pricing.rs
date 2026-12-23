//! Public list prices for estimating what provider usage would cost through
//! each provider's API. An estimate, never a bill: subscriptions, batch,
//! fast tiers, regional uplifts and discounts are not modelled.
//!
//! Rates are US dollars per million tokens, standard tier. OpenAI rates are
//! from developers.openai.com/api/docs/pricing (cache write is the 30-minute
//! write) and Anthropic rates from Anthropic's published model pricing (cache
//! write is the 5-minute write), updated 2026-12-22. Anthropic bills a
//! 1-hour cache write at twice the input rate for every model; only Claude
//! transcripts report such writes.
use bytebite_code_contracts::UsageCostSplit;
use bytebite_code_provider::usage_history::UsageTokens;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rates {
    input: f64,
    cache_read: f64,
    cache_write: Option<f64>,
    output: f64,
}

impl Rates {
    /// Anthropic's 1-hour cache write: twice the base input rate.
    fn cache_write_1h(&self) -> f64 {
        self.input * 2.0
    }
}

const fn rates(input: f64, cache_read: f64, cache_write: f64, output: f64) -> Rates {
    Rates {
        input,
        cache_read,
        cache_write: Some(cache_write),
        output,
    }
}

const fn without_write_rate(input: f64, cache_read: f64, output: f64) -> Rates {
    Rates {
        input,
        cache_read,
        cache_write: None,
        output,
    }
}

pub(super) struct ModelPrice {
    model: &'static str,
    standard: Rates,
    /// Rates for a request whose input (with cache reads and writes) exceeds
    /// this many tokens.
    long_context: Option<(u64, Rates)>,
}

const OPENAI_LONG_CONTEXT: u64 = 272_000;
const HAIKU_LONG_CONTEXT: u64 = 100_000;

const fn price(model: &'static str, standard: Rates) -> ModelPrice {
    ModelPrice {
        model,
        standard,
        long_context: None,
    }
}

const fn tiered(model: &'static str, standard: Rates, above: u64, long: Rates) -> ModelPrice {
    ModelPrice {
        model,
        standard,
        long_context: Some((above, long)),
    }
}

#[rustfmt::skip]
const PRICES: &[ModelPrice] = &[
    // Only this gateway has a verified Hy4 Flash rate.
    price("opencode-go/hy4-flash", without_write_rate(0.07, 0.003, 0.281)),
    // Standard global Gemini rates (cloud.google.com/model-garden/pricing, 2026-12-23).
    // No separate cache-write rate is in effect yet.
    price("gemini-4-neon", without_write_rate(3.0, 0.15, 15.0)),
    price("gemini-4-hydrogen", without_write_rate(1.50, 0.075, 7.50)),
    price("gemini-4-carbon", without_write_rate(4.0, 0.20, 20.0)),
    price("gemini-4-argon", without_write_rate(4.0, 0.20, 20.0)),
    // OpenAI (input, cached input, cache write, output).
    tiered("gpt-6.3-astra", rates(8.0, 0.40, 10.0, 40.0), OPENAI_LONG_CONTEXT, rates(16.0, 0.80, 20.0, 60.0)),
    tiered("gpt-6.2-astra", rates(8.0, 0.40, 10.0, 40.0), OPENAI_LONG_CONTEXT, rates(16.0, 0.80, 20.0, 60.0)),
    tiered("gpt-6.2-sol", rates(2.0, 0.10, 2.5, 10.0), OPENAI_LONG_CONTEXT, rates(4.0, 0.20, 5.0, 15.0)),
    tiered("gpt-6.1-sol", rates(2.0, 0.10, 2.5, 10.0), OPENAI_LONG_CONTEXT, rates(4.0, 0.20, 5.0, 15.0)),
    tiered("gpt-6.1-terra", rates(1.0, 0.05, 1.25, 5.0), OPENAI_LONG_CONTEXT, rates(2.0, 0.10, 2.5, 7.5)),
    tiered("gpt-6-astra", rates(10.0, 1.0, 12.5, 50.0), OPENAI_LONG_CONTEXT, rates(20.0, 2.0, 25.0, 75.0)),
    tiered("gpt-6-sol", rates(2.0, 0.20, 2.5, 10.0), OPENAI_LONG_CONTEXT, rates(4.0, 0.40, 5.0, 15.0)),
    tiered("gpt-6-luna", rates(0.10, 0.01, 0.125, 0.50), OPENAI_LONG_CONTEXT, rates(0.20, 0.02, 0.25, 0.75)),
    tiered("gpt-5.6-sol", rates(4.0, 0.40, 5.0, 20.0), OPENAI_LONG_CONTEXT, rates(8.0, 0.80, 10.0, 30.0)),
    tiered("gpt-5.6-terra", rates(2.0, 0.20, 2.5, 12.0), OPENAI_LONG_CONTEXT, rates(4.0, 0.40, 5.0, 18.0)),
    tiered("gpt-5.6-luna", rates(0.20, 0.02, 0.25, 1.20), OPENAI_LONG_CONTEXT, rates(0.40, 0.04, 0.50, 1.80)),
    // Models without a cache-write price bill writes at the input rate.
    tiered("gpt-5.5", rates(5.0, 0.50, 5.0, 30.0), OPENAI_LONG_CONTEXT, rates(10.0, 1.0, 10.0, 45.0)),
    tiered("gpt-5.4", rates(2.5, 0.25, 2.5, 15.0), OPENAI_LONG_CONTEXT, rates(5.0, 0.50, 5.0, 22.5)),
    price("gpt-5.4-mini", rates(0.75, 0.075, 0.75, 4.5)),
    price("gpt-5.3-codex", rates(1.75, 0.175, 1.75, 14.0)),
    price("gpt-5.2", rates(1.75, 0.175, 1.75, 14.0)),
    price("gpt-5.1", rates(1.25, 0.125, 1.25, 10.0)),
    price("gpt-5", rates(1.25, 0.125, 1.25, 10.0)),
    price("gpt-5-mini", rates(0.25, 0.025, 0.25, 2.0)),
    // Anthropic (input, cache read, 5-minute cache write, output).
    price("claude-fable-5-2", rates(8.0, 0.20, 10.0, 40.0)),
    price("claude-mythos-5-2", rates(8.0, 0.20, 10.0, 40.0)),
    price("claude-fable-5-1", rates(10.0, 0.25, 12.5, 50.0)),
    price("claude-mythos-5-1", rates(10.0, 0.25, 12.5, 50.0)),
    price("claude-fable-5", rates(10.0, 1.0, 12.5, 50.0)),
    price("claude-opus-5-6", rates(4.0, 0.20, 5.0, 20.0)),
    price("claude-opus-5-5", rates(4.0, 0.20, 5.0, 20.0)),
    price("claude-opus-5", rates(5.0, 0.50, 6.25, 25.0)),
    price("claude-opus-4-8", rates(5.0, 0.50, 6.25, 25.0)),
    price("claude-opus-4-7", rates(5.0, 0.50, 6.25, 25.0)),
    price("claude-opus-4-6", rates(5.0, 0.50, 6.25, 25.0)),
    price("claude-opus-4-5", rates(5.0, 0.50, 6.25, 25.0)),
    price("claude-sonnet-5-6", rates(2.0, 0.10, 2.5, 10.0)),
    price("claude-sonnet-5-5", rates(2.0, 0.10, 2.5, 10.0)),
    price("claude-sonnet-5", rates(2.0, 0.20, 2.5, 10.0)),
    price("claude-sonnet-4-6", rates(3.0, 0.30, 3.75, 15.0)),
    price("claude-sonnet-4-5", rates(3.0, 0.30, 3.75, 15.0)),
    tiered("claude-haiku-5-5", rates(0.10, 0.01, 0.125, 0.50), HAIKU_LONG_CONTEXT, rates(0.50, 0.05, 0.625, 2.50)),
    price("claude-haiku-4-5", rates(1.0, 0.10, 1.25, 5.0)),
];

/// The table's name for a recorded model id: lowercased, without a provider
/// prefix (`openai/`), a context variant (`[1m]`) or a dated snapshot suffix
/// (`-20261101`, `-2026-11-01`). Bare family names such as `opus` are
/// generation-ambiguous and stay unpriced.
fn table_name(model: &str) -> String {
    let mut name = model.trim().to_ascii_lowercase();
    if let Some(bracket) = name.find('[') {
        name.truncate(bracket);
    }
    if let Some(slash) = name.rfind('/') {
        name.drain(..=slash);
    }
    let is_digits = |text: &[u8]| text.iter().all(u8::is_ascii_digit);
    let bytes = name.len();
    if bytes > 9 && name.as_bytes()[bytes - 9] == b'-' && is_digits(&name.as_bytes()[bytes - 8..]) {
        name.truncate(bytes - 9);
    } else if bytes > 11
        && name.as_bytes()[bytes - 11] == b'-'
        && is_digits(&name.as_bytes()[bytes - 10..bytes - 6])
        && name.as_bytes()[bytes - 6] == b'-'
        && is_digits(&name.as_bytes()[bytes - 5..bytes - 3])
        && name.as_bytes()[bytes - 3] == b'-'
        && is_digits(&name.as_bytes()[bytes - 2..])
    {
        name.truncate(bytes - 11);
    }
    name
}

/// The estimated cost of one request, split by token type, and what its cache
/// reads saved against the input rate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PricedRequest {
    pub cost: UsageCostSplit,
    pub cache_savings_usd: f64,
}

impl ModelPrice {
    pub(super) fn lookup(model: &str) -> Option<&'static Self> {
        let name = table_name(model);
        PRICES
            .iter()
            .find(|entry| entry.model == name || entry.model == model)
    }

    pub(super) fn request(&self, tokens: &UsageTokens) -> Option<PricedRequest> {
        let request_input = tokens.input + tokens.cache_read + tokens.cache_write;
        let rates = match self.long_context {
            Some((above, long)) if request_input > above => long,
            _ => self.standard,
        };
        let usd = |count: u64, rate: f64| count as f64 * rate / 1_000_000.0;
        let one_hour = tokens.cache_write_1h.min(tokens.cache_write);
        let write_rate = if tokens.cache_write > 0 {
            rates.cache_write?
        } else {
            0.0
        };
        Some(PricedRequest {
            cost: UsageCostSplit {
                reported_usd: None,
                input_usd: usd(tokens.input, rates.input),
                cache_read_usd: usd(tokens.cache_read, rates.cache_read),
                cache_write_usd: usd(tokens.cache_write - one_hour, write_rate)
                    + usd(one_hour, rates.cache_write_1h()),
                // Reasoning is part of output and is not charged again.
                output_usd: usd(tokens.output, rates.output),
            },
            cache_savings_usd: usd(tokens.cache_read, rates.input - rates.cache_read),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn price_request(model: &str, tokens: &UsageTokens) -> Option<PricedRequest> {
        ModelPrice::lookup(model)?.request(tokens)
    }

    fn tokens(input: u64, cache_read: u64, cache_write: u64, output: u64) -> UsageTokens {
        UsageTokens {
            input,
            cache_read,
            cache_write,
            cache_write_1h: 0,
            output,
            reasoning: output / 2,
        }
    }

    #[test]
    fn a_request_is_priced_by_token_type_and_reasoning_is_not_charged_twice() {
        let priced = price_request(
            "claude-opus-5-5",
            &tokens(1_000_000, 2_000_000, 100_000, 10_000),
        )
        .unwrap();
        assert_eq!(
            priced.cost,
            UsageCostSplit {
                reported_usd: None,
                input_usd: 4.0,
                cache_read_usd: 0.4,
                cache_write_usd: 0.5,
                output_usd: 0.2,
            }
        );
        assert!((priced.cache_savings_usd - 7.6).abs() < 1e-9);
    }

    #[test]
    fn snapshot_prefix_and_variant_names_use_the_base_price() {
        let short = tokens(50_000, 0, 0, 0);
        for model in [
            "claude-haiku-5-5-20261101",
            "anthropic/claude-haiku-5-5",
            "Claude-Haiku-5-5[1m]",
        ] {
            let cost = price_request(model, &short).unwrap().cost.input_usd;
            assert!((cost - 0.005).abs() < 1e-12, "{model}: {cost}");
        }
        let cost = price_request("gpt-5-2025-08-07", &short)
            .unwrap()
            .cost
            .input_usd;
        assert!((cost - 0.0625).abs() < 1e-12);
    }

    #[test]
    fn december_prices_include_cache_and_long_context_rates() {
        let short = tokens(100_000, 100_000, 50_000, 10_000);
        for (model, expected) in [
            ("gpt-6.3-astra", 1.74),
            ("claude-opus-5-6", 0.87),
            ("claude-sonnet-5-6", 0.435),
        ] {
            let cost = price_request(model, &short).unwrap().cost;
            let total =
                cost.input_usd + cost.cache_read_usd + cost.cache_write_usd + cost.output_usd;
            assert!((total - expected).abs() < 1e-9, "{model}");
        }
        let long = price_request("gpt-6.3-astra", &tokens(100_000, 200_000, 0, 10_000)).unwrap();
        assert!((long.cost.output_usd - 0.60).abs() < 1e-9);
        assert!((long.cache_savings_usd - 3.04).abs() < 1e-9);
    }

    #[test]
    fn unverified_gateway_and_cache_write_rates_stay_unpriced() {
        assert_eq!(price_request("other/hy4-flash", &tokens(10, 0, 0, 1)), None);
        assert_eq!(price_request("gemini-4-neon", &tokens(10, 0, 1, 1)), None);
    }

    #[test]
    fn unknown_and_family_names_are_unpriced() {
        let one = tokens(1, 0, 0, 1);
        for model in [
            "opus",
            "sonnet",
            "<synthetic>",
            "gpt-9-nova",
            "model-123🙂123",
            "",
        ] {
            assert_eq!(price_request(model, &one), None, "{model}");
        }
    }

    #[test]
    fn a_long_request_uses_the_long_context_rates() {
        let short = price_request("gpt-6.2-sol", &tokens(272_000, 0, 0, 0)).unwrap();
        assert!((short.cost.input_usd - 0.544).abs() < 1e-9);
        let long = price_request("gpt-6.2-sol", &tokens(200_000, 72_001, 0, 0)).unwrap();
        assert!((long.cost.input_usd - 0.8).abs() < 1e-9);
        assert!((long.cost.cache_read_usd - 72_001.0 * 0.20 / 1e6).abs() < 1e-12);
    }

    #[test]
    fn one_hour_cache_writes_are_priced_at_twice_the_input_rate() {
        let mut split = tokens(0, 0, 100_000, 0);
        split.cache_write_1h = 60_000;
        for (model, five_minute, input) in [
            ("claude-opus-5-5", 5.0, 4.0),
            ("claude-sonnet-4-6", 3.75, 3.0),
            ("claude-haiku-5-5", 0.125, 0.10),
        ] {
            let cost = price_request(model, &split).unwrap().cost.cache_write_usd;
            let expected = (40_000.0 * five_minute + 60_000.0 * 2.0 * input) / 1e6;
            assert!(
                (cost - expected).abs() < 1e-9,
                "{model}: {cost} != {expected}"
            );
        }
    }
}
