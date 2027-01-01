//! A blinking caret draws the window twice a second. A step of a growing
//! reply that comes just before it waits for that frame, so a frame shows both.
use super::*;

/// The longest that a step may be early. Longer waits would show.
const EARLY: Duration = Duration::from_millis(50);
/// A timer can fire late. The step does not wait for more than this.
const LATE: Duration = Duration::from_millis(20);

impl Conversation {
    /// The field drew itself: a phase of its caret, a key or a selection.
    pub(in crate::desktop) fn caret_drawn(&mut self, _: Entity<TextareaState>, cx: &mut ViewCx) {
        self.conversation.caret = Some(cx.background_executor().now());
        self.conversation.shown.borrow().release(cx);
        self.release_rows(cx);
    }

    /// How long a step waits for the caret, or zero.
    pub(super) fn caret_wait(&self, cx: &App) -> Duration {
        let now = cx.background_executor().now();
        let due = self
            .conversation
            .caret
            .zip(Theme::global(cx).cursor_blink.interval())
            .and_then(|(last, interval)| (last + interval).checked_duration_since(now));
        match due {
            Some(due) if !due.is_zero() && due <= EARLY => due + LATE,
            _ => Duration::ZERO,
        }
    }
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod tests {
    use super::super::super::test_window::{Shown, on_a_window};
    use core::prelude::v1::test;
    use gpui::Focusable as _;
    use serde_json::json;
    use std::time::Duration;

    #[test]
    fn a_streaming_reply_and_the_caret_share_frames() {
        let name =
            "desktop::conversation::caret::tests::a_streaming_reply_and_the_caret_share_frames";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            shown.act(|this, window, cx| {
                let input = this.tabs[&this.state(cx).active].read(cx).input.clone();
                input.update(cx, |input, cx| input.focus_handle(cx).focus(window, cx));
            });
            let drawn = |shown: &mut Shown| {
                shown.read(|this, cx| {
                    let tab = this.tabs[&this.state(cx).active].read(cx);
                    (this.render_count, tab.body.read(cx).renders)
                })
            };
            let start = drawn(shown);
            let mut last = start;
            // A test draws at once and a screen at its next refresh, so what
            // happens at one time counts as one frame.
            let mut frames = 0;
            let mut look = |shown: &mut Shown| {
                let now = drawn(shown);
                frames += usize::from(now.0 != last.0);
                last = now;
            };
            let mut text = "A reply.".to_owned();
            // Three seconds, in which the caret changes six times.
            for revision in 1..=40 {
                text.push_str(" word");
                shown.apply(json!({
                    "kind":"contentAppended","sessionId":"one","itemId":"reply","field":"text",
                    "previousRevision":revision.to_string(),
                    "value":{
                        "preview":text,"complete":true,"byteLength":text.len().to_string(),
                        "textRef":{"id":"field","revision":(revision + 1).to_string()}
                    },
                    "fragment":" word","trimStartBytes":0,"outputDroppedBytes":null
                }));
                look(shown);
                for _ in 0..15 {
                    shown.cx.advance_clock(Duration::from_millis(5));
                    shown.cx.run_until_parked();
                    look(shown);
                }
            }
            assert_eq!(last.1 - start.1, 40, "a step was lost or drawn twice");
            assert!(frames <= 42, "{frames} frames for 40 steps and 6 phases");
        });
    }
}
