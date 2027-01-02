use bytebite_code_contracts::Item;
use std::collections::VecDeque;

/// The most a provider adapter keeps of a live output. A split fragment passes
/// it until its last piece brings the trim.
const RETAINED: usize = 8 * 1024 * 1024;
/// Room added past that, so a long fragment does not grow the ring per piece.
const OVERSHOOT: usize = 1024 * 1024;

/// Retains a live command output tail in a UTF-8-aligned ring buffer so capped
/// head trims advance the front without shifting retained bytes under the lock.
#[derive(Clone, Default)]
pub(super) struct LiveOutputTail {
    bytes: VecDeque<u8>,
}

impl LiveOutputTail {
    /// Keep the live item's metadata and move its only output copy into the ring.
    pub(super) fn split_item(item: &Item) -> (Item, Option<Self>) {
        Self::split_item_owned(item.clone())
    }

    /// Take an owned item, keeping its metadata and moving its output into the
    /// ring without cloning the retained bytes.
    pub(super) fn split_item_owned(mut item: Item) -> (Item, Option<Self>) {
        let output = item
            .work
            .as_mut()
            .map(|work| Self::from_string(std::mem::take(&mut work.output)));
        (item, output)
    }

    pub(super) fn from_string(output: String) -> Self {
        Self {
            bytes: output.into_bytes().into(),
        }
    }

    pub(super) fn len(&self) -> usize {
        self.bytes.len()
    }

    /// Test the physical location of a surviving byte without copying the tail.
    #[cfg(test)]
    pub(super) fn byte_address(&self, offset: usize) -> *const u8 {
        std::ptr::from_ref(&self.bytes[offset])
    }

    pub(super) fn is_char_boundary(&self, index: usize) -> bool {
        if index == 0 || index == self.bytes.len() {
            return true;
        }
        self.bytes
            .get(index)
            .is_some_and(|byte| (byte & 0b1100_0000) != 0b1000_0000)
    }

    pub(super) fn valid_trim(&self, fragment: &str, trim_start_bytes: u32) -> bool {
        let trim = trim_start_bytes as usize;
        if trim <= self.bytes.len() {
            self.is_char_boundary(trim)
        } else {
            let from_fragment = trim - self.bytes.len();
            from_fragment <= fragment.len() && fragment.is_char_boundary(from_fragment)
        }
    }

    /// Apply the head trim of an output delta before extending with its retained
    /// tail. A trim outside the text or within a character leaves it untouched.
    pub(super) fn append(&mut self, fragment: &str, trim_start_bytes: u32) -> bool {
        let trim = trim_start_bytes as usize;
        let from_output = trim.min(self.bytes.len());
        let Some(kept) = fragment.get(trim - from_output..) else {
            return false;
        };
        if !self.is_char_boundary(from_output) {
            return false;
        }
        if from_output > 0 {
            self.bytes.drain(..from_output);
        }
        let needed = self.bytes.len() + kept.len();
        if needed > self.bytes.capacity() {
            // The ring keeps its room after the trim, so never double past the cap.
            let capacity = if needed <= RETAINED {
                needed.next_power_of_two()
            } else {
                needed.next_multiple_of(OVERSHOOT)
            };
            self.bytes.reserve_exact(capacity - self.bytes.len());
        }
        self.bytes.extend(kept.as_bytes());
        true
    }

    /// Copy at most `max_bytes` from the front, stopping on a UTF-8 boundary,
    /// and report whether the preview covers the entire retained output.
    pub(super) fn preview(&self, max_bytes: usize) -> (String, bool) {
        let mut end = self.bytes.len().min(max_bytes);
        while !self.is_char_boundary(end) {
            end -= 1;
        }
        (self.slice(0, end), end == self.bytes.len())
    }

    /// Copy `[start..end]`, which must fall on UTF-8 character boundaries.
    pub(super) fn slice(&self, start: usize, end: usize) -> String {
        debug_assert!(start <= end && end <= self.bytes.len());
        debug_assert!(self.is_char_boundary(start) && self.is_char_boundary(end));
        if start == end {
            return String::new();
        }
        let mut out = Vec::with_capacity(end - start);
        let (first, second) = self.bytes.as_slices();
        if start < first.len() {
            let first_end = end.min(first.len());
            out.extend_from_slice(&first[start..first_end]);
        }
        if end > first.len() {
            let second_start = start.saturating_sub(first.len());
            let second_end = end - first.len();
            out.extend_from_slice(&second[second_start..second_end]);
        }
        String::from_utf8(out).expect("Live output tail is valid UTF-8")
    }

    pub(super) fn equals_str(&self, other: &str) -> bool {
        let other = other.as_bytes();
        if self.bytes.len() != other.len() {
            return false;
        }
        let (first, second) = self.bytes.as_slices();
        first == &other[..first.len()] && second == &other[first.len()..]
    }

    #[cfg(any(test, feature = "diagnostics"))]
    pub(super) fn materialize(&self) -> String {
        self.slice(0, self.bytes.len())
    }
}

#[cfg(test)]
mod tests {
    use super::{LiveOutputTail, OVERSHOOT, RETAINED};
    use crate::live_fragments::pieces;

    #[test]
    fn a_split_fragment_at_the_cap_does_not_double_the_ring() {
        let mut tail = LiveOutputTail::default();
        let line = "a line of output é\n".repeat(3000);
        while tail.len() + line.len() <= RETAINED {
            assert!(tail.append(&line, 0));
        }
        assert!(tail.append(&"b".repeat(RETAINED - tail.len()), 0));
        assert_eq!(tail.bytes.capacity(), RETAINED);
        let fragment = "c".repeat(128 * 1024);
        let trim = line.len() * 3;
        for _ in 0..4 {
            let mut expected = tail.materialize().split_off(trim);
            expected.push_str(&fragment);
            for (piece, trim) in pieces(&fragment, trim as u32) {
                assert!(tail.append(piece, trim));
            }
            assert!(tail.equals_str(&expected));
            assert!(tail.bytes.capacity() <= RETAINED + OVERSHOOT);
        }
    }

    #[test]
    fn preserves_utf8_preview_slicing_and_equality_across_deque_wrap() {
        let mut tail = LiveOutputTail::default();
        assert!(tail.append(&"a".repeat(1020), 0));
        // Trim front and push multibyte scalars so the ring buffer wraps around.
        assert!(tail.append(&"🙂".repeat(128), 512));
        assert!(tail.append("éλz", 12));
        let (first, second) = tail.bytes.as_slices();
        assert!(
            !first.is_empty() && !second.is_empty(),
            "test must exercise wrap"
        );

        let expected = format!("{}{}éλz", "a".repeat(1020 - 512 - 12), "🙂".repeat(128));
        assert_eq!(tail.len(), expected.len());
        assert!(tail.equals_str(&expected));
        assert_eq!(tail.materialize(), expected);

        // Preview stops cleanly on a scalar boundary when 512 lands inside a 4-byte emoji.
        let (preview, complete) = tail.preview(512);
        assert!(!complete);
        assert_eq!(preview, &expected[..512]);

        let (small_preview, _) = tail.preview(498);
        assert_eq!(small_preview, "a".repeat(496));

        // Slicing across the physical wrap boundary returns exact UTF-8.
        let mid_start = 496;
        let mid_end = 496 + 16;
        assert_eq!(
            tail.slice(mid_start, mid_end),
            &expected[mid_start..mid_end]
        );
    }

    #[test]
    fn owned_split_moves_the_output_without_copying_it() {
        use bytebite_code_contracts::{Item, ItemKind, WorkItem, WorkStatus};
        let output = "x".repeat(256 * 1024);
        let address = output.as_ptr();
        let item = Item {
            delegated_task_ids: None,
            child_request: None,
            skills: None,
            attachments: None,
            id: "item".into(),
            session_id: "session".into(),
            turn_id: "turn".into(),
            position: 0,
            completed: false,
            kind: ItemKind::CommandExecution,
            text: String::new(),
            created_at_ms: 0.0,
            provider_reference: None,
            work: Some(WorkItem {
                title: "Command".into(),
                status: WorkStatus::Running,
                output,
                output_dropped_bytes: 0,
                action: None,
                changes: vec![],
            }),
            subagent: None,
            child_item_id: None,
            sender_session_id: None,
            compaction: None,
            inline_compaction: None,
        };
        let (item, tail) = LiveOutputTail::split_item_owned(item);
        assert!(item.work.unwrap().output.is_empty());
        let tail = tail.unwrap();
        assert_eq!(tail.len(), 256 * 1024);
        assert_eq!(tail.byte_address(0), address);
    }

    #[test]
    fn rejects_invalid_trims_without_mutating_tail() {
        let mut tail = LiveOutputTail::from_string("é".into());
        for trim in [1, 3, 6] {
            assert!(!tail.valid_trim("λx", trim));
            assert!(!tail.append("λx", trim));
            assert!(tail.equals_str("é"));
        }
        assert!(tail.valid_trim("λx", 4));
        assert!(tail.append("λx", 4));
        assert!(tail.equals_str("x"));
    }
}
