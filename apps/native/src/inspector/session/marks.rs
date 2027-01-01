//! A subagent's mark as the beta draws it: its provider's artwork with the
//! child's state on the corner.
use crate::{provider_mark::provider_mark, theme::Palette};
use gpui::{Div, Hsla, Svg, div, prelude::*, px, rgb, svg};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge {
    Running,
    Background,
    NeedsAnswer,
    NeedsApproval,
    Done,
    Failed,
    /// Settled without an outcome.
    Neutral,
}

pub(super) fn glyph(name: &'static str, size: f32, color: Hsla) -> Svg {
    svg()
        .path(format!("icons/{name}.svg"))
        .size(px(size))
        .flex_none()
        .text_color(color)
}

/// `--agent-working`, independent of the accent.
pub(super) fn working(p: Palette) -> Hsla {
    rgb(if p.dark { 0xf0b100 } else { 0xc07700 }).into()
}

impl Badge {
    fn draw(self, size: f32, p: Palette) -> Svg {
        let (name, color) = match self {
            Self::Running => ("record", working(p)),
            Self::Background => ("record", p.muted),
            Self::NeedsAnswer => ("question-mark-circle", p.agent_question()),
            Self::NeedsApproval => ("lock-circle", p.agent_question()),
            Self::Done => ("check-circle", p.success),
            Self::Failed => ("record", p.danger),
            Self::Neutral => ("empty-circle", p.chat_faint()),
        };
        glyph(name, size, color)
    }
}

fn known(provider: &str) -> bool {
    matches!(
        provider.to_ascii_lowercase().as_str(),
        "codex" | "claude" | "claude-code" | "claude code" | "opencode" | "antigravity"
    )
}

fn mark(provider: &str, colors: bool, p: Palette) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(16.))
        .map(|mark| {
            if known(provider) {
                mark.child(provider_mark(provider, colors, p))
            } else {
                mark.child(glyph("robot", 14., p.muted))
            }
        })
}

pub fn child_mark(provider: &str, badge: Badge, colors: bool, p: Palette) -> Div {
    mark(provider, colors, p).relative().child(
        div()
            .absolute()
            .right(px(-3.))
            .bottom(px(-3.))
            .p(px(1.))
            .rounded_full()
            .bg(p.background)
            .child(badge.draw(10., p)),
    )
}

/// One mark for each child, up to five. The first is in front with the state
/// of them all; only the left edge of the others shows.
pub fn child_stack(providers: &[String], badge: Badge, colors: bool, p: Palette) -> Div {
    let front = providers.first().map_or("", String::as_str);
    let behind = providers.iter().take(5).skip(1).rev();
    div()
        .flex()
        .flex_none()
        .items_center()
        // Cut off before the mark in front, so nothing shows through it.
        .children(behind.map(|provider| {
            div()
                .flex_none()
                .w(px(7.))
                .mr(px(1.))
                .overflow_hidden()
                .child(mark(provider, colors, p))
        }))
        .child(child_mark(front, badge, colors, p))
}
