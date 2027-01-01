use super::*;
use bytebite_code_contracts::{KeepAwakeState, ProviderUpdateState};
use sidebar::StatusPosition;

/// What the controls show that can change without a notify of the window.
#[derive(PartialEq)]
pub(super) struct Footer {
    position: StatusPosition,
    updated: bool,
    awaiting_sample: bool,
    awake: bytebite_code_contracts::KeepAwakeStatus,
}

impl Desktop {
    pub(super) fn status_bar(
        &self,
        position: StatusPosition,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let style = StyleRefinement::default().flex_shrink_0();
        let style = match position {
            StatusPosition::Rail => style.w(px(40.)),
            StatusPosition::Bottom => style.absolute().left_0().bottom(px(8.)),
            StatusPosition::Sidebar => style.w_full(),
        };
        let footer = Footer {
            position,
            updated: self.usage_watch.updated.showing(),
            awaiting_sample: self.usage_watch.awaiting_sample,
            awake: self.awake.status(),
        };
        Region::mount(&self.status, footer, style, window, cx)
    }

    pub(super) fn draw_status(
        &mut self,
        footer: &Footer,
        _: &mut Window,
        cx: &mut Cx,
    ) -> AnyElement {
        let &Footer {
            position, updated, ..
        } = footer;
        let p = if position == StatusPosition::Sidebar {
            sidebar::sidebar_palette(Palette::current(cx))
        } else {
            Palette::current(cx)
        };
        let p = Palette {
            muted: p.sidebar_secondary,
            ..p
        };
        let mut footer = match position {
            StatusPosition::Rail => column().items_center().pb(px(12.)).w(px(40.)),
            StatusPosition::Bottom | StatusPosition::Sidebar => row().h(px(36.)),
        }
        .gap(px(2.))
        .px(px(8.))
        .child(
            action("settings", "Settings", p, cx, |this, w, cx| {
                if this.dismiss(cx) {
                    this.show_settings(false, w, cx);
                }
            })
            .size(px(24.))
            .justify_center()
            .child(mark("settings", 14., p.sidebar_secondary))
            .tooltip(|w, cx| {
                bytebite_code_native::tooltip::Tooltip::new("Settings")
                    .key_binding(Some(shortcut_keys(",", cx)))
                    .build(w, cx)
            }),
        );
        for (which, popover, glyph) in [
            (usage::Panel::Updates, Popover::Updates, "circle-arrow-up"),
            (usage::Panel::Usage, Popover::Usage, "chart-column"),
            (usage::Panel::Resources, Popover::Resources, "gauge"),
        ] {
            if which == usage::Panel::Usage && position == StatusPosition::Sidebar {
                footer = footer.child(fill());
            }
            let highlight = which == usage::Panel::Updates
                && self
                    .model
                    .read(cx)
                    .snapshot
                    .provider_updates
                    .entries
                    .iter()
                    .any(|e| {
                        matches!(
                            e.state,
                            ProviderUpdateState::Available | ProviderUpdateState::Failed
                        )
                    });
            let popup = popover.clone();
            let mut ink = p;
            let glyph = if which == usage::Panel::Updates && updated {
                ink.muted = p.success;
                "check-circle-filled"
            } else {
                glyph
            };
            let mut label =
                usage::label(which, self.model.read(cx), self.usage_watch.awaiting_sample);
            if which == usage::Panel::Usage
                && let Some((hint, critical)) = &self.usage_watch.closest
            {
                label.push_str(" · ");
                label.push_str(hint);
                if *critical {
                    ink.muted = p.danger;
                }
            }
            let label = SharedString::from(label);
            let owner = cx.weak_entity();
            footer = footer.child(
                menu_action(
                    format!("sidebar-{which:?}"),
                    label.clone(),
                    p,
                    cx,
                    move |this, w, cx| this.toggle(popover.clone(), w, cx),
                )
                .justify_center()
                .child(mark(glyph, 14., ink.muted))
                .tooltip(move |window, cx| {
                    if which == usage::Panel::Resources {
                        Self::resource_tooltip(owner.clone(), cx)
                    } else {
                        bytebite_code_native::tooltip::Tooltip::new(label.clone()).build(window, cx)
                    }
                })
                .size(px(24.))
                .when(highlight, |d| {
                    d.relative().child(
                        div()
                            .absolute()
                            .top(px(3.))
                            .right(px(3.))
                            .size(px(6.))
                            .rounded_full()
                            .bg(p.foreground),
                    )
                })
                .when(self.state(cx).popover.as_ref() == Some(&popup), |d| {
                    d.bg(p.selected)
                }),
            );
        }
        let awake = self.awake.status();
        let label = format!("Keep computer awake, {}", menus::awake_status(&awake));
        let open = self.state(cx).popover == Some(Popover::Awake);
        let ink = if open || awake.state == KeepAwakeState::Held {
            p.foreground
        } else {
            p.sidebar_secondary
        };
        let cup = div()
            .relative()
            .size(px(14.))
            .child(mark("coffee", 14., ink));
        let cup = match awake.state {
            KeepAwakeState::Held => cup.child(
                div()
                    .absolute()
                    .top(px(-2.))
                    .right(px(-2.))
                    .size(px(6.))
                    .rounded_full()
                    .bg(p.foreground),
            ),
            KeepAwakeState::Failed => cup.child(
                div()
                    .absolute()
                    .top(px(-4.))
                    .right(px(-4.))
                    .size(px(10.))
                    .rounded(px(2.))
                    .bg(p.sidebar)
                    .child(mark("warning", 10., p.warning)),
            ),
            KeepAwakeState::Inactive => cup,
        };
        footer = footer.child(
            menu_action("keep-awake", label.clone(), p, cx, |this, w, cx| {
                this.toggle(Popover::Awake, w, cx)
            })
            .size(px(24.))
            .justify_center()
            .aria_expanded(open)
            .when(open, |d| d.bg(p.hover))
            .child(cup)
            .tooltip(move |w, cx| {
                bytebite_code_native::tooltip::Tooltip::new(label.clone()).build(w, cx)
            }),
        );
        footer.into_any_element()
    }
    pub(in crate::desktop) fn status_body(
        &self,
        content: impl IntoElement,
        position: Option<StatusPosition>,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let Some(position) = position else {
            return content.into_any_element();
        };
        let mut body = row()
            .relative()
            .flex_1()
            .min_h_0()
            .items_stretch()
            .overflow_hidden();
        let show = !self.state(cx).peeking();
        if position == StatusPosition::Rail {
            body = body.child(
                column()
                    .flex_shrink_0()
                    .w(px(StatusPosition::reserved(Some(position))))
                    .justify_end()
                    .when(show, |d| d.child(self.status_bar(position, window, cx))),
            );
        }
        body.child(column().flex_1().min_h_0().child(content))
            .when(show && position == StatusPosition::Bottom, |d| {
                d.child(self.status_bar(position, window, cx))
            })
            .into_any_element()
    }
}
