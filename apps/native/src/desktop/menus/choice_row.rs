//! Radio menus keep the check on the saved choice while focus moves independently.
use super::*;
use std::rc::Rc;

pub(in crate::desktop) struct ChoiceRow {
    pub id: String,
    pub label: String,
    pub description: String,
    pub icon: Option<&'static str>,
    pub warning: bool,
    /// None is an informational row for a provider with one fixed mode.
    pub checked: Option<bool>,
}

impl ChoiceRow {
    pub(in crate::desktop) fn content(self, p: Palette) -> Div {
        row()
            .w_full()
            .px(px(8.))
            .py(px(6.))
            .gap(px(8.))
            .when_some(self.icon, |el, icon| {
                el.child(
                    mark(icon, 16., if self.warning { p.warning } else { p.muted })
                        .self_start()
                        .mt(px(2.)),
                )
            })
            .child(
                column()
                    .flex_1()
                    .when(self.icon.is_some(), |el| el.gap(px(2.)))
                    .child(
                        div()
                            .line_height(px(p.ui_size + 6.))
                            .when(self.warning, |el| el.text_color(p.warning))
                            .child(self.label),
                    )
                    .child(caption(self.description, p).line_height(px(p.ui_size + 2.))),
            )
            .when_some(self.checked, |el, checked| {
                el.child(
                    div()
                        .size(px(16.))
                        .flex_none()
                        .when(checked, |el| el.child(mark("check-lg", 16., p.foreground))),
                )
            })
    }
}

pub(in crate::desktop) fn choice_panel(p: Palette) -> Div {
    panel(p)
        .w(px(288.))
        .p(px(4.))
        .gap_0()
        .font_weight(FontWeight::NORMAL)
}

pub(in crate::desktop) fn choice_menu(
    label: &'static str,
    header: Option<Div>,
    rows: Vec<ChoiceRow>,
    p: Palette,
    window: &mut Window,
    cx: &mut Cx,
    choose: impl Fn(&mut Desktop, usize, &mut Window, &mut Cx) + 'static,
) -> Div {
    if rows.len() == 1 && rows[0].checked.is_none() {
        // A fixed policy only explains the current mode. There is no menu.
        return choice_panel(p).children(rows.into_iter().map(|row| row.content(p)));
    }
    let count = rows.len();
    let offset = usize::from(header.is_some());
    let state = window.use_keyed_state(format!("radio-{label}-{count}"), cx, |w, cx| {
        let menu = cx.focus_handle();
        let handles: Vec<_> = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.checked.is_some())
            .map(|(index, _)| (index, cx.focus_handle()))
            .collect();
        if w.last_input_was_keyboard()
            && let Some((_, first)) = handles.first()
        {
            first.focus(w, cx);
        } else {
            menu.focus(w, cx);
        }
        (menu, handles, ScrollHandle::new())
    });
    let (menu, handles, scroll) = state.read(cx);
    let navigate = state.clone();
    let mut list = column()
        .id(format!("choices-{label}"))
        .px(px(4.))
        .role(Role::Menu)
        .track_focus(menu)
        .aria_label(label)
        .max_h(px((window.viewport_size().height.as_f32() - 64.).max(48.)))
        .overflow_y_scroll()
        .track_scroll(scroll)
        .on_key_down(move |event, w, cx| {
            let (_, handles, scroll) = navigate.read(cx);
            let count = handles.len();
            if count == 0 {
                return;
            }
            let current = handles.iter().position(|(_, h)| h.is_focused(w));
            let next = match event.keystroke.key.as_str() {
                "down" => current.map_or(0, |i| (i + 1) % count),
                "up" => (current.unwrap_or(0) + count - 1) % count,
                "home" => 0,
                "end" => count - 1,
                "tab" => return cx.stop_propagation(),
                _ => return,
            };
            scroll.scroll_to_item(handles[next].0 + offset);
            let handle = handles[next].1.clone();
            cx.stop_propagation();
            handle.focus(w, cx);
        })
        .children(header);
    let choose = Rc::new(choose);
    let mut enabled = handles.iter();
    for (index, item) in rows.into_iter().enumerate() {
        let Some(checked) = item.checked else {
            list = list.child(item.content(p).flex_none());
            continue;
        };
        let select = choose.clone();
        let Some((_, handle)) = enabled.next() else {
            continue;
        };
        let handle = handle.clone();
        let button = action(
            item.id.clone(),
            item.label.clone(),
            Palette {
                hover: if handle.is_focused(window) {
                    p.hover
                } else {
                    transparent_black()
                },
                ..p
            },
            cx,
            move |this, window, cx| {
                if this.dismiss(cx) {
                    this.focus_editor(window, cx);
                    select(this, index, window, cx);
                }
            },
        )
        .role(Role::MenuItemRadio)
        .aria_toggled(checked.into())
        .aria_description(item.description.clone())
        .w_full()
        .h_auto()
        .rounded(px(8.))
        .track_focus(&handle)
        .focus(move |s| s.bg(p.hover))
        .focus_visible(move |s| s.bg(p.hover))
        .on_mouse_move(move |_, w, cx| handle.focus(w, cx))
        .child(item.content(p));
        list = list.child(button);
    }
    choice_panel(p).px_0().child(list)
}
