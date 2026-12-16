use super::OUTPUT_LIMIT;
use std::collections::VecDeque;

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
}
