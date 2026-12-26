//! A compaction Turn on Claude Code (GEN-73): the message `/compact`, with
//! optional instructions after it, and the frames that report it (verified
//! live with 2.1.330): `system/status` with `status: "compacting"`, then
//! `system/status` with `compact_result` and `system/compact_boundary` with
//! `compact_metadata {pre_tokens, post_tokens}`. The result frame reports no
//! model turn and no reply.
use bytebite_code_provider::protocol::{Outcome, ProviderEvent};
use serde_json::Value;
use std::time::Duration;
use tokio::{sync::mpsc, time::Instant};

// Claude Code 2.1.358 can send init only after summarizing. It repeats
// "compacting" about every 30 s. Allow missed reports, but bound even a
// provider that keeps reporting progress without returning a result.
const SILENCE_LIMIT: Duration = Duration::from_secs(90);
const TOTAL_LIMIT: Duration = Duration::from_secs(5 * 60);

/// A message that is `/compact`, alone or with instructions after it.
pub(crate) fn is_command(text: &str) -> bool {
    text.trim()
        .strip_prefix("/compact")
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
}

/// What a compaction Turn's frames reported so far.
#[derive(Default)]
pub(crate) struct Compacting {
    limit: Option<Instant>,
    deadline: Option<Instant>,
    confirmed: bool,
    failure: Option<String>,
}

impl Compacting {
    pub(crate) fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    fn progress(&mut self, now: Instant) {
        let limit = *self.limit.get_or_insert(now + TOTAL_LIMIT);
        self.deadline = Some(limit.min(now + SILENCE_LIMIT));
    }

    /// Reads a `system` frame of a compaction Turn; true when it was one of
    /// the compaction's own.
    pub(crate) fn frame(
        &mut self,
        frame: &Value,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> bool {
        match frame["subtype"].as_str() {
            Some("compact_boundary") => {
                let metadata = &frame["compact_metadata"];
                let tokens = |name: &str| {
                    metadata[name]
                        .as_u64()
                        .filter(|count| *count > 0)
                        .map(|count| count.min(u64::from(u32::MAX)) as u32)
                };
                if !self.confirmed {
                    self.confirmed = true;
                    let _ = events.send(ProviderEvent::Compacted {
                        tokens_before: tokens("pre_tokens"),
                        tokens_after: tokens("post_tokens"),
                    });
                }
                true
            }
            Some("status") if frame.get("compact_result").is_some() => {
                if frame["compact_result"] != "success" {
                    self.failure = Some(
                        frame["compact_error"]
                            .as_str()
                            .map(str::trim)
                            .filter(|error| !error.is_empty())
                            .unwrap_or("Claude Code could not compact the conversation.")
                            .into(),
                    );
                }
                true
            }
            Some("status") if frame["status"] == "compacting" => {
                self.progress(Instant::now());
                true
            }
            _ => false,
        }
    }

    /// The outcome of a compaction Turn whose result reported success: a
    /// failed or unconfirmed compaction fails it, and one Claude aborted for
    /// Stop is interrupted (T3 Code). `None` for any other Turn.
    pub(crate) fn outcome(&self, compaction: bool, stopping: bool) -> Option<Outcome> {
        if !compaction || self.confirmed {
            return None;
        }
        if stopping {
            return Some(Outcome::Interrupted);
        }
        Some(Outcome::Failed {
            message: self
                .failure
                .clone()
                .unwrap_or_else(|| "Claude Code did not compact the conversation.".into()),
            detail: None,
            limit: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_extends_the_silence_deadline_but_never_the_total_limit() {
        let mut compacting = Compacting::default();
        let start = Instant::now();
        assert_eq!(compacting.deadline(), None);
        compacting.progress(start);
        assert_eq!(compacting.deadline(), Some(start + SILENCE_LIMIT));
        for seconds in (30..300).step_by(30) {
            let now = start + Duration::from_secs(seconds);
            compacting.progress(now);
            assert!(compacting.deadline().unwrap() > now);
        }
        assert_eq!(compacting.deadline(), Some(start + TOTAL_LIMIT));
    }

    #[test]
    fn compact_with_or_without_instructions_is_the_command() {
        assert!(is_command("/compact"));
        assert!(is_command(" /compact keep the test plan "));
        assert!(!is_command("/compactor"));
        assert!(!is_command("please /compact"));
    }
}
