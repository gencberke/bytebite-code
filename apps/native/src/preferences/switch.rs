//! The beta uses different thumb colors for each dark-mode state.
//! gpui-component exposes one theme-wide thumb, so keep the switch behavior
//! in gpui-base and style its track and thumb with the local settings palette.
use super::*;
use gpui_base::{LogicalStyledExt, Switch, SwitchThumb, SwitchTrack, spring};
use gpui_component::ActiveTheme;

#[derive(IntoElement)]
pub(crate) struct SettingsSwitch {
    control: Switch,
    id: ElementId,

    motion: bytebite_code_contracts::MotionPreference,
    checked: bool,
    disabled: bool,
}

impl Preferences {
    pub(super) fn switch(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        checked: bool,
    ) -> SettingsSwitch {
        SettingsSwitch::new(id, label, checked, self.appearance.motion)
    }
}

impl SettingsSwitch {
    pub(crate) fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        checked: bool,
        motion: bytebite_code_contracts::MotionPreference,
    ) -> Self {
        let id = id.into();
        Self {
            control: Switch::new(id.clone())
                .accessibility_label(label)
                .checked(checked),
            id,
            motion,
            checked,
            disabled: false,
        }
    }

    pub(crate) fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub(crate) fn on_change(
        mut self,
        handler: impl Fn(&bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.control = self
            .control
            .on_change(move |value, _, window, cx| handler(&value, window, cx));
        self
    }
}

impl RenderOnce for SettingsSwitch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = Palette::current(cx);
        let focus = window
            .use_keyed_state(self.id.clone(), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        let focused =
            !self.disabled && focus.is_focused(window) && window.last_input_was_keyboard();
        let size = px(16.);
        let offset = spring(
            (self.id.clone(), "thumb"),
            if self.checked { size } else { px(0.) },
            cx.theme().motion_tokens().spring_move.with_travel(
                !self.disabled && !crate::theme::motion_reduced(self.motion, cx.reduce_motion()),
            ),
            window,
            cx,
        );
        let track_color = if self.checked {
            p.accent
        } else {
            p.foreground.opacity(if p.dark { 0.22 } else { 0.20 })
        };
        let thumb = match (p.dark, self.checked) {
            (false, _) => p.background,
            (true, true) => p.accent_text,
            (true, false) => p.foreground,
        };
        let opacity = if self.disabled { 0.5 } else { 1. };
        // Fade the thumb against the card surface so the track cannot bleed through it.
        let surface = p.background.blend(p.code);
        let thumb = surface.blend(thumb.opacity(opacity));
        let ink = hsla(0., 0., 0., if p.dark { 0.35 } else { 0.05 });
        let mut shadows =
            vec![BoxShadow::new(px(0.), px(1.), ink.opacity(opacity)).blur_radius(px(1.))];
        if !p.dark {
            shadows.push(
                BoxShadow::new(px(0.), px(0.), p.foreground.opacity(0.18 * opacity))
                    .spread_radius(px(1.)),
            );
        }
        let track = SwitchTrack::new((self.id, "track"))
            .checked(self.checked)
            .disabled(self.disabled)
            .w(size * 2. + px(4.))
            .h(size + px(4.))
            .flex_shrink_0()
            .rounded_full()
            .flex_row_dir(cx)
            .items_center()
            .border_1()
            .border_color(cx.theme().transparent)
            .p(px(1.))
            .bg(track_color.opacity(opacity))
            .when(focused, |el| {
                el.child(
                    div()
                        .absolute()
                        .top(px(-4.))
                        .left(px(-4.))
                        .right(px(-4.))
                        .bottom(px(-4.))
                        .rounded_full()
                        .border_2()
                        .border_color(p.ring),
                )
            })
            .child(
                SwitchThumb::new(self.checked)
                    .disabled(self.disabled)
                    .rounded_full()
                    .size(size)
                    .inset_s(offset, cx)
                    .bg(thumb)
                    .shadow(shadows),
            );
        self.control
            .disabled(self.disabled)
            .track_focus(&focus)
            .flex()
            .items_start()
            .when(self.disabled, |el| el.cursor_not_allowed())
            .child(track)
    }
}
