//! Tabs and session rows share the beta ActivityMark glyphs and accessible labels.
use super::state::{ReadTimes, SessionState, session_state};
use crate::theme::Palette;
use bytebite_code_contracts::SessionSummary;
use gpui::{prelude::*, *};

#[derive(Clone, Copy)]
pub struct Indicator {
    glyph: &'static str,
    color: Hsla,
    pub expires: Option<i64>,
    pub label: &'static str,
}

impl Indicator {
    pub fn for_session(
        session: &SessionSummary,
        background: bool,
        now: i64,
        reads: &ReadTimes,
        p: Palette,
    ) -> Option<Self> {
        use SessionState::*;
        let mut state = session_state(session, background);
        let expires = reads.expiry(session, state);
        if expires.is_some_and(|at| at <= now) {
            state = if background { Background } else { Idle };
        }
        Self::for_state(state, expires.filter(|&at| at > now), p)
    }

    pub(super) fn for_state(state: SessionState, expires: Option<i64>, p: Palette) -> Option<Self> {
        use SessionState::*;
        // --agent-working and --agent-question are independent of the accent and
        // warning colors. These are the sRGB values of main.css's Tailwind tokens.
        let working = rgb(if p.dark { 0xf0b100 } else { 0xc07700 }).into();
        let question = p.agent_question();
        let (glyph, color, label) = match state {
            NeedsApproval => ("lock-circle", question, "Needs approval"),
            NeedsAnswer => ("question-mark-circle", question, "Needs answer"),
            Working => ("record", working, "Working"),
            Paused => ("pause-circle", p.muted, "Queue paused"),
            Limited => ("clock", p.warning, "Usage limit reached"),
            Error => ("x-circle", p.danger, "Error"),
            Failed => ("record", p.danger, "Failed"),
            Done => ("check-circle", p.success, "Done"),
            Background => ("record", p.muted, "Background tasks running"),
            Idle => return None,
        };
        Some(Self {
            expires,
            glyph,
            color,
            label,
        })
    }

    pub fn render(self) -> Svg {
        svg()
            .path(format!("icons/{}.svg", self.glyph))
            .size(px(16.))
            .flex_shrink_0()
            .text_color(self.color)
    }
}
