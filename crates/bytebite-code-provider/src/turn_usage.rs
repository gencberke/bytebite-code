//! A Turn's usage when its provider reports it in parts.
use bytebite_code_contracts::{TokenCounts, TurnUsage, TurnUsageCoverage};

/// The usage of a Turn whose provider reported it in two parts, such as a
/// Turn that went on into pushed input: the sum of both. A part or a count
/// that is missing leaves the sum partial.
pub fn summed(earlier: Option<TurnUsage>, later: Option<TurnUsage>) -> Option<TurnUsage> {
    let (earlier, later) = match (earlier, later) {
        (Some(earlier), Some(later)) => (earlier, later),
        (Some(one), None) | (None, Some(one)) => {
            return Some(TurnUsage {
                coverage: TurnUsageCoverage::Partial,
                ..one
            });
        }
        (None, None) => return None,
    };
    let mut whole = earlier.coverage == TurnUsageCoverage::Complete
        && later.coverage == TurnUsageCoverage::Complete;
    let mut add = |a: Option<u32>, b: Option<u32>| match (a, b) {
        (Some(a), Some(b)) => a.checked_add(b),
        (None, None) => None,
        (Some(one), None) | (None, Some(one)) => {
            whole = false;
            Some(one)
        }
    };
    let (a, b) = (earlier.counts, later.counts);
    let counts = TokenCounts {
        input_tokens: add(a.input_tokens, b.input_tokens),
        output_tokens: add(a.output_tokens, b.output_tokens),
        cached_input_tokens: add(a.cached_input_tokens, b.cached_input_tokens),
        cache_creation_input_tokens: add(
            a.cache_creation_input_tokens,
            b.cache_creation_input_tokens,
        ),
        reasoning_output_tokens: add(a.reasoning_output_tokens, b.reasoning_output_tokens),
    };
    let usage = TurnUsage {
        counts,
        coverage: if whole {
            TurnUsageCoverage::Complete
        } else {
            TurnUsageCoverage::Partial
        },
        ..later
    };
    usage.is_valid().then_some(usage)
}
