use super::{Palette, context::Row};
use crate::activity::state::SessionState;
use gpui::{Div, ParentElement as _, Styled, div, prelude::FluentBuilder as _, px, svg};

pub(super) fn mark(name: &'static str, size: f32, p: Palette) -> Div {
    div()
        .size(px(20.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .child(
            svg()
                .path(format!("icons/{name}.svg"))
                .size(px(size))
                .text_color(p.muted),
        )
}

pub(super) fn key_hint(keys: &[&'static str], label: &'static str, p: Palette) -> Div {
    let mut caps = div().flex().gap(px(2.)).items_center().flex_none();
    for key in keys {
        caps = caps.child(
            div()
                .h(px(20.))
                .min_w(px(20.))
                .px(px(4.))
                .rounded(px(4.))
                .border_1()
                .border_color(p.border)
                .bg(p.code)
                .flex()
                .items_center()
                .justify_center()
                .line_height(px(16.))
                .child(*key),
        );
    }
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(caps)
        .child(label)
}

pub(super) fn session_status(row: &Row, p: Palette) -> Div {
    use SessionState::*;
    let mark = match row.state {
        Working | Background => Some(("activity", p.accent)),
        NeedsApproval => Some(("badge-alert", p.warning)),
        NeedsAnswer => Some(("message-circle", p.warning)),
        Limited => Some(("hourglass", p.warning)),
        Paused => Some(("circle-pause", p.warning)),
        Error | Failed => Some(("circle-alert", p.danger)),
        Done => Some(("circle-check", p.success)),
        Idle if row.unread => Some(("circle-dot", p.accent)),
        _ => None,
    };
    div().flex_none().when_some(mark, |d, (name, color)| {
        d.child(
            svg()
                .path(format!("icons/{name}.svg"))
                .size(px(14.))
                .text_color(color),
        )
    })
}
