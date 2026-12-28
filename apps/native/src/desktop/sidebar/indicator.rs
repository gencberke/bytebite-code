//! Tabs and session rows share the beta ActivityMark glyphs and accessible labels.
use super::*;

#[derive(Clone, Copy)]
pub(in crate::desktop) struct Indicator {
    glyph: &'static str,
    color: Hsla,
    pub(in crate::desktop) label: &'static str,
}

impl Indicator {
    pub(in crate::desktop) fn for_session(
        session: &SessionSummary,
        background: bool,
        now: i64,
        p: Palette,
    ) -> Option<Self> {
        use SessionState::*;
        let mut state = session_state(session, background);
        let fresh =
            session.unread || mark_expires_at(session.last_activity_at_ms, None) > now as f64;
        if matches!(state, Done | Failed) && !fresh {
            state = if background { Background } else { Idle };
        }
        // --agent-working and --agent-question are independent of the accent and
        // warning colors. These are the sRGB values of main.css's Tailwind tokens.
        let working = rgb(if p.dark { 0xf0b100 } else { 0xc07700 }).into();
        let question = rgb(if p.dark { 0xff6900 } else { 0xf54900 }).into();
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
            glyph,
            color,
            label,
        })
    }

    pub(in crate::desktop) fn render(self) -> Svg {
        mark(self.glyph, 16., self.color)
    }
}
