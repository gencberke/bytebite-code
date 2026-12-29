//! Only painted actions participate in keyboard navigation. Their identities
//! survive changes to optional rows such as Fork and Copy thread ID.
use super::*;

pub(super) struct MenuKeys<'a> {
    window: &'a mut Window,
    palette: Palette,
    rows: Vec<(FocusHandle, usize)>,
    separators: usize,
}

impl<'a> MenuKeys<'a> {
    pub(super) fn new(window: &'a mut Window, palette: Palette) -> Self {
        Self {
            window,
            palette,
            rows: Vec::new(),
            separators: 0,
        }
    }

    pub(super) fn separator(&mut self) -> Div {
        self.separators += 1;
        separator(self.palette).my(px(4.)).mx(px(-4.))
    }

    pub(super) fn item(
        &mut self,
        button: Stateful<Div>,
        id: &'static str,
        first: Option<&FocusHandle>,
        cx: &mut Cx,
    ) -> Stateful<Div> {
        let handle = first.cloned().unwrap_or_else(|| {
            self.window
                .use_keyed_state(format!("session-action-key-{id}"), cx, |_, cx| {
                    cx.focus_handle()
                })
                .read(cx)
                .clone()
        });
        self.rows
            .push((handle.clone(), self.rows.len() + self.separators));
        let p = self.palette;
        button
            .role(Role::MenuItem)
            .track_focus(&handle)
            .focus(move |style| style.bg(p.hover))
            .on_mouse_move(move |_, w, cx| {
                if !w.last_input_was_keyboard() {
                    handle.focus(w, cx);
                }
            })
    }

    pub(super) fn finish(self, menu: Div, cx: &mut Cx) -> Div {
        let available = (self.window.viewport_size().height.as_f32() - 64.).max(28.);
        let scroll = (available < self.rows.len() as f32 * 28. + 28.).then(|| {
            self.window
                .use_keyed_state("session-actions-scroll", cx, |_, _| ScrollHandle::new())
                .read(cx)
                .clone()
        });
        let navigate = scroll.clone();
        let rows = self.rows;
        let menu = menu
            .id("session-actions")
            .key_context("SessionActions")
            .role(Role::Menu)
            .on_key_down(move |event, w, cx| {
                let Some(current) = rows.iter().position(|(handle, _)| handle.is_focused(w)) else {
                    return;
                };
                let key = &event.keystroke;
                if key.key == "tab" {
                    w.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                if key.modifiers.modified() {
                    return;
                }
                let last = rows.len() - 1;
                let next = match key.key.as_str() {
                    "down" => (current + 1).min(last),
                    "up" => current.saturating_sub(1),
                    "home" | "pageup" => 0,
                    "end" | "pagedown" => last,
                    _ => return,
                };
                cx.stop_propagation();
                w.prevent_default();
                let (handle, index) = &rows[next];
                if let Some(scroll) = &navigate {
                    scroll.scroll_to_item(*index);
                }
                handle.focus(w, cx);
            });
        // Leave the shadow outside the scroll clip when every row fits.
        column().child(menu.when_some(scroll, |menu, scroll| {
            menu.max_h(px(available))
                .overflow_y_scroll()
                .track_scroll(&scroll)
        }))
    }
}
