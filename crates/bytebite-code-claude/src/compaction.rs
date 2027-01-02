//! A compaction Turn on Claude Code (GEN-73): the message `/compact`, with
//! optional instructions after it, and the frames that report it (verified
//! live with 2.1.330): `system/status` with `status: "compacting"`, then
//! `system/status` with `compact_result` and `system/compact_boundary` with
//! `compact_metadata {pre_tokens, post_tokens}`. The result frame reports no
//! model turn and no reply.
use bytebite_code_contracts::CompactionState;
use bytebite_code_provider::protocol::{Outcome, ProviderEvent};
use serde_json::Value;
use std::time::Duration;
use tokio::{sync::mpsc, time::Instant};
use uuid::Uuid;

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

/// Claude's own compaction inside an ordinary Turn, which the Turn goes on
/// around: `compacting`, repeated while it runs, then a status with
/// `compact_result` and `compact_boundary`. It only shows the Turn's history
/// and never decides how the Turn ends. Claude can also report the boundary
/// alone, for a summary it had prepared.
#[derive(Default)]
pub(crate) struct Inline {
    /// The reference of the compaction still running.
    running: Option<String>,
    /// An empty status said the running one is over, but not yet how.
    ending: bool,
    /// A result settled a compaction whose boundary is still to come.
    boundary_due: bool,
    /// Time for the Turn's `init`, which Claude can hold back while it compacts.
    startup: Compacting,
}

impl Inline {
    /// Until when a Turn that is not yet verified may wait for `init`. It means
    /// nothing once the Turn is verified: a working Turn has no such limit.
    pub(crate) fn startup_deadline(&self) -> Option<Instant> {
        self.startup.deadline()
    }

    /// Reads a root frame of an ordinary Turn. Other readers still see the
    /// frame, such as the check of a status's permission mode.
    pub(crate) fn frame(&mut self, frame: &Value, events: &mpsc::UnboundedSender<ProviderEvent>) {
        // Claude writes again, so the last compaction has nothing more to say.
        if matches!(frame["type"].as_str(), Some("assistant" | "stream_event")) {
            self.boundary_due = false;
            self.stop_ending(events);
            return;
        }
        let (reference, state) = match frame["subtype"].as_str() {
            Some("status") if frame["status"] == "compacting" => {
                self.startup.progress(Instant::now());
                self.stop_ending(events);
                if self.running.is_some() {
                    return;
                }
                self.boundary_due = false;
                let reference = new_reference();
                self.running = Some(reference.clone());
                (reference, CompactionState::Running)
            }
            Some("status") => {
                let result = frame["compact_result"].as_str();
                // A status about something else leaves the compaction running.
                if result.is_none()
                    && !(frame.get("status").is_some_and(Value::is_null)
                        && frame["permissionMode"].is_null())
                {
                    return;
                }
                let Some(result) = result else {
                    self.ending = self.running.is_some();
                    return;
                };
                let Some(reference) = self.running.take() else {
                    return;
                };
                self.ending = false;
                self.boundary_due = result == "success";
                let state = if self.boundary_due {
                    CompactionState::Completed
                } else {
                    CompactionState::Failed
                };
                (reference, state)
            }
            Some("compact_boundary") => {
                if std::mem::take(&mut self.boundary_due) {
                    return;
                }
                self.ending = false;
                let reference = self.running.take().unwrap_or_else(new_reference);
                (reference, CompactionState::Completed)
            }
            _ => return,
        };
        let _ = events.send(ProviderEvent::InlineCompaction { reference, state });
    }

    /// The run so far was not this prompt's: what it left open ends with it.
    pub(crate) fn discard(&mut self, events: &mpsc::UnboundedSender<ProviderEvent>) {
        stop(std::mem::take(self).running, events);
    }

    /// One that ended without a result or a boundary did not compact.
    fn stop_ending(&mut self, events: &mpsc::UnboundedSender<ProviderEvent>) {
        if std::mem::take(&mut self.ending) {
            stop(self.running.take(), events);
        }
    }
}

fn stop(running: Option<String>, events: &mpsc::UnboundedSender<ProviderEvent>) {
    if let Some(reference) = running {
        let _ = events.send(ProviderEvent::InlineCompaction {
            reference,
            state: CompactionState::Stopped,
        });
    }
}

fn new_reference() -> String {
    format!("claude-compaction:{}", Uuid::new_v4())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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

    /// What an ordinary Turn's frames report, with each compaction numbered.
    fn inline(frames: &[Value]) -> Vec<(usize, CompactionState)> {
        let (events, mut reported) = mpsc::unbounded_channel();
        let mut inline = Inline::default();
        for frame in frames {
            inline.frame(frame, &events);
        }
        let mut seen: Vec<String> = Vec::new();
        std::iter::from_fn(|| reported.try_recv().ok())
            .map(|event| {
                let ProviderEvent::InlineCompaction { reference, state } = event else {
                    panic!("unexpected event: {event:?}");
                };
                let known = seen.iter().position(|known| *known == reference);
                let number = known.unwrap_or_else(|| {
                    seen.push(reference);
                    seen.len() - 1
                });
                (number, state)
            })
            .collect()
    }

    #[test]
    fn each_compaction_inside_a_turn_is_one_row_however_claude_reports_it() {
        use CompactionState::{Completed, Failed, Running, Stopped};
        let status = |status: Value| json!({"subtype":"status","status":status});
        let compacting = || status(json!("compacting"));
        let result =
            |result: &str| json!({"subtype":"status","status":null,"compact_result":result});
        let boundary = || json!({"subtype":"compact_boundary","compact_metadata":{}});

        // Progress repeats, and the result and the boundary name the same end.
        assert_eq!(
            inline(&[compacting(), compacting(), result("success"), boundary()]),
            [(0, Running), (0, Completed)]
        );
        assert_eq!(
            inline(&[compacting(), boundary(), result("success")]),
            [(0, Running), (0, Completed)]
        );
        // A prepared summary has only its boundary, and each one is its own.
        assert_eq!(
            inline(&[boundary(), boundary()]),
            [(0, Completed), (1, Completed)]
        );
        // A later compaction is a new row, also after a failed one.
        assert_eq!(
            inline(&[compacting(), result("failed"), compacting(), boundary()]),
            [(0, Running), (0, Failed), (1, Running), (1, Completed)]
        );
        // Another status does not end it. An empty one does, once Claude goes on.
        let reply = || json!({"type":"stream_event"});
        assert_eq!(
            inline(&[
                compacting(),
                status(json!("requesting")),
                json!({"subtype":"status","status":null,"permissionMode":"default"}),
                reply(),
            ]),
            [(0, Running)]
        );
        assert_eq!(
            inline(&[compacting(), status(Value::Null), reply()]),
            [(0, Running), (0, Stopped)]
        );
        // How it ended can follow the empty status.
        assert_eq!(
            inline(&[compacting(), status(Value::Null), boundary(), reply()]),
            [(0, Running), (0, Completed)]
        );
        // A result without its boundary does not hide a later compaction.
        assert_eq!(
            inline(&[compacting(), result("success"), reply(), boundary()]),
            [(0, Running), (0, Completed), (1, Completed)]
        );
        // Nothing ran, so nothing is shown.
        assert_eq!(inline(&[result("failed"), status(Value::Null)]), []);
    }
}
