use super::OUTPUT_LIMIT;
use bytebite_code_provider::{
    AGENT_TOKEN_PREFIX, agent_endpoint::AGENT_TOKEN_BODY_LEN, redact_agent_credential_bytes,
};
use std::{borrow::Cow, collections::VecDeque};

/// The most of a credential that can stand on one side of a cut through it.
const CREDENTIAL_PART: usize = AGENT_TOKEN_PREFIX.len() + AGENT_TOKEN_BODY_LEN - 1;

/// Retains the latest UTF-8-aligned command bytes between Codex notifications.
#[derive(Default)]
pub(super) struct CommandOutputTail<const LIMIT: usize = OUTPUT_LIMIT> {
    bytes: VecDeque<u8>,
    dropped_bytes: u32,
}

impl<const LIMIT: usize> CommandOutputTail<LIMIT> {
    pub(super) fn from_output(output: String, dropped_bytes: u32) -> Self {
        Self {
            bytes: output.into_bytes().into(),
            dropped_bytes,
        }
    }

    pub(super) fn append(&mut self, delta: &str) -> u32 {
        let previous = self.bytes.len();
        let cut = (previous + delta.len()).saturating_sub(LIMIT);
        let mut from_tail = cut.min(previous);
        while self
            .bytes
            .get(from_tail)
            .is_some_and(|byte| byte & 0b1100_0000 == 0b1000_0000)
        {
            from_tail += 1;
        }
        let from_delta = delta.ceil_char_boundary(cut.saturating_sub(previous));
        self.blank_cut_credential(from_tail);
        drop(self.bytes.drain(..from_tail));

        let retained = &delta.as_bytes()[from_delta..];
        let needed = self.bytes.len() + retained.len();
        if needed > self.bytes.capacity() {
            let capacity = needed.next_power_of_two().min(LIMIT);
            self.bytes.reserve_exact(capacity - self.bytes.len());
        }
        self.bytes.extend(retained);

        // Each incoming delta is bounded by the Codex frame limit.
        let trimmed = (from_tail + from_delta) as u32;
        self.dropped_bytes = self.dropped_bytes.saturating_add(trimmed);
        trimmed
    }

    /// Blank what a cut at `at` keeps of a credential. Without its prefix the
    /// rest could no longer be recognized and removed.
    fn blank_cut_credential(&mut self, at: usize) {
        if at == 0 || at == self.bytes.len() {
            return;
        }
        let end = (at + CREDENTIAL_PART).min(self.bytes.len());
        let around: Vec<u8> = self
            .bytes
            .range(at.saturating_sub(CREDENTIAL_PART)..end)
            .copied()
            .collect();
        if matches!(redact_agent_credential_bytes(&around), Cow::Owned(_)) {
            self.bytes
                .range_mut(at..end)
                .take_while(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(*byte))
                .for_each(|byte| *byte = b' ');
        }
    }

    pub(super) fn dropped_bytes(&self) -> u32 {
        self.dropped_bytes
    }

    pub(super) fn materialize(&self) -> (String, u32) {
        let (first, second) = self.bytes.as_slices();
        let mut bytes = Vec::with_capacity(self.bytes.len());
        bytes.extend_from_slice(first);
        bytes.extend_from_slice(second);
        // The physical split of the deque may fall within a scalar.
        let output = String::from_utf8(bytes).expect("Command output tail is valid UTF-8");
        (output, self.dropped_bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_valid_output_when_a_scalar_spans_the_deque_wrap() {
        let mut tail = CommandOutputTail::<OUTPUT_LIMIT>::default();
        assert_eq!(tail.append(&"a".repeat(OUTPUT_LIMIT - 1)), 0);
        assert_eq!(tail.append("🙂"), 3);
        let (output, dropped) = tail.materialize();
        assert_eq!(output, format!("{}🙂", "a".repeat(OUTPUT_LIMIT - 4)));
        assert_eq!(dropped, 3);
    }

    #[test]
    fn rounds_a_cut_inside_a_retained_scalar() {
        let mut tail = CommandOutputTail::<OUTPUT_LIMIT>::from_output(
            format!("🙂{}", "x".repeat(OUTPUT_LIMIT - 4)),
            0,
        );
        assert_eq!(tail.append("z"), 4);
        assert_eq!(
            tail.materialize(),
            (format!("{}z", "x".repeat(OUTPUT_LIMIT - 4)), 4)
        );
    }

    #[test]
    fn rounds_a_cut_inside_the_delta_and_saturates_the_total() {
        let mut tail = CommandOutputTail::<OUTPUT_LIMIT>::from_output("é".into(), u32::MAX - 1);
        let retained = "b".repeat(OUTPUT_LIMIT - 1);
        assert_eq!(tail.append(&format!("🙂{retained}")), 6);
        assert_eq!(tail.materialize(), (retained, u32::MAX));
    }

    #[test]
    fn bounds_capacity_after_growing_a_partial_aggregate() {
        let initial = "a".repeat(OUTPUT_LIMIT / 2 + 5);
        let mut tail = CommandOutputTail::<OUTPUT_LIMIT>::from_output(initial.clone(), 0);
        assert_eq!(tail.append("🙂"), 0);
        assert!(tail.bytes.capacity() <= OUTPUT_LIMIT);
        assert_eq!(tail.materialize(), (format!("{initial}🙂"), 0));
    }

    #[test]
    fn a_cut_through_a_credential_keeps_nothing_of_it() {
        let secret = format!("{AGENT_TOKEN_PREFIX}{}", "k".repeat(AGENT_TOKEN_BODY_LEN));
        for cut in 1..secret.len() {
            let mut tail = CommandOutputTail::<64>::default();
            tail.append(&secret[..30]);
            tail.append(&secret[30..]);
            let more = format!(" {}", "x".repeat(64 - secret.len() + cut - 1));
            assert_eq!(tail.append(&more), cut as u32);
            let kept = " ".repeat(secret.len() - cut);
            assert_eq!(tail.materialize(), (format!("{kept}{more}"), cut as u32));
        }
    }
}
