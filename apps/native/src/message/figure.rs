//! The frame that drawings and visual replies share with a code block: what the
//! block is and its actions, over the figure or over its source.
use super::{CODE_LINE_HEIGHT, CopyWords, copy_button};
use crate::theme::Palette;
use gpui::{
    AnyElement, App, FontWeight, IntoElement, Role, SharedString, Stateful, Window, div,
    prelude::*, px, relative,
};
use gpui_component::Icon;
use gpui_kit_assets::IconName;

/// The label row of a code block.
pub(super) const HEADER: f32 = 32.;

pub(super) struct Figure<'a> {
    pub id: &'a str,
    pub label: SharedString,
    /// Names the action that leaves the source.
    pub show: &'static str,
    pub showing_source: bool,
    pub source: SharedString,
}

impl Figure<'_> {
    /// The card with its header. Its content follows as a child.
    pub fn card(
        &self,
        palette: Palette,
        toggle: impl Fn(&mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<gpui::Div> {
        let (label, icon) = if self.showing_source {
            (self.show, IconName::Eye)
        } else {
            ("Show code", IconName::SquareCode)
        };
        let focus = palette.focus_ring();
        let button = div()
            .id("show-source")
            .flex()
            .items_center()
            .justify_center()
            .size(px(24.))
            .rounded(px(6.))
            .cursor_default()
            .role(Role::Button)
            .aria_label(label)
            .tab_index(0)
            .focus_visible(move |style| style.shadow(focus.clone()))
            .hover(move |style| style.bg(palette.hover).text_color(palette.foreground))
            .tooltip(move |window, cx| crate::tooltip::Tooltip::new(label).build(window, cx))
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                toggle(cx)
            })
            .child(Icon::new(icon).size(px(14.)));
        let source = self.source.clone();
        let words = CopyWords {
            label: "Copy code",
            copied: "Copied",
            icon: true,
            pointed: false,
        };
        let copy = copy_button(
            self.id,
            "code",
            move || source.to_string(),
            words,
            palette,
            window,
            cx,
        );
        let header = heading(palette)
            .gap(px(8.))
            .pr(px(4.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(self.label.clone()),
            )
            .child(button)
            .child(copy);
        div()
            .id(SharedString::from(format!("figure/{}", self.id)))
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .rounded(px(12.))
            .bg(palette.code)
            .child(header)
    }

    pub fn source(&self, palette: Palette, cx: &App) -> AnyElement {
        div()
            .id("source")
            .overflow_x_scroll()
            .whitespace_nowrap()
            .px(px(12.))
            .py(px(8.))
            .font_family(gpui_base::Theme::global(cx).tokens.typography.mono.clone())
            .text_size(px(palette.code_size))
            .line_height(relative(CODE_LINE_HEIGHT))
            .text_color(palette.code_text())
            .child(self.source.clone())
            .into_any_element()
    }
}

/// The text of a header, as in `with_code_label`.
pub(super) fn heading(palette: Palette) -> gpui::Div {
    div()
        .h(px(HEADER))
        .pl(px(12.))
        .flex()
        .items_center()
        .text_size(px((palette.ui_size - 2.).max(10.)))
        .line_height(relative(CODE_LINE_HEIGHT))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.chat_faint())
}
