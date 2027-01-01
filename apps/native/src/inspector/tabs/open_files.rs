//! The list behind the number of open files: it finds one and closes any.
use super::strip::{control, glyph};
use super::*;
use gpui::{
    Bounds, Div, KeyDownEvent, MouseDownEvent, Pixels, ScrollHandle, Stateful, Subscription,
    canvas, deferred, div, px,
};
use gpui_component::input::{Input, InputEvent};

pub(super) struct OpenFiles {
    input: Entity<InputState>,
    query: String,
    chosen: usize,
    scroll: ScrollHandle,
    _typing: Subscription,
}

impl Inspector {
    fn toggle_open_files(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.open_files.is_some() {
            self.dismiss_open_files(w, cx);
            return;
        }
        // A web preview would cover the list.
        self.close_html(cx);
        let input = cx.new(|cx| InputState::new(w, cx).placeholder("Search open files"));
        let typing = cx.subscribe_in(&input, w, |this, input, event: &InputEvent, w, cx| {
            let Some(list) = &mut this.tabs.open_files else {
                return;
            };
            match event {
                InputEvent::Change => {
                    // Enter can also report a change, without one.
                    let query = input.read(cx).value().to_string();
                    if list.query != query {
                        list.query = query;
                        list.chosen = 0;
                        list.scroll.scroll_to_item(0);
                        cx.notify();
                    }
                }
                InputEvent::PressEnter { shift: false, .. } if !input.read(cx).is_composing() => {
                    let chosen = list.chosen;
                    if let Some(key) = this.listed_files().into_iter().nth(chosen) {
                        this.choose_open_file(key, w, cx);
                    }
                }
                _ => {}
            }
        });
        let files = self.tabs.deck.files();
        let chosen = (files.iter())
            .position(|key| key == &self.tabs.deck.current)
            .unwrap_or_default();
        let scroll = ScrollHandle::new();
        scroll.scroll_to_item(chosen);
        input.update(cx, |input, cx| input.focus(w, cx));
        self.tabs.open_files = Some(OpenFiles {
            input,
            query: String::new(),
            chosen,
            scroll,
            _typing: typing,
        });
        cx.notify();
    }

    fn dismiss_open_files(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.open_files.take().is_some() {
            self.focus_current_tab(w, cx);
            cx.notify();
        }
    }

    /// The open files that match what was typed, in the order of their tabs.
    fn listed_files(&self) -> Vec<Key> {
        let mut files = self.tabs.deck.files();
        if let Some(list) = &self.tabs.open_files {
            let needle = list.query.trim().replace('\\', "/").to_lowercase();
            files.retain(|key| {
                key.title()
                    .replace('\\', "/")
                    .to_lowercase()
                    .contains(&needle)
            });
        }
        files
    }

    fn choose_open_file(&mut self, key: Key, w: &mut Window, cx: &mut Context<Self>) {
        self.tabs.open_files = None;
        self.switch_tab(key, w, cx);
        self.focus_current_tab(w, cx);
        cx.notify();
    }

    fn close_listed_file(&mut self, key: Key, w: &mut Window, cx: &mut Context<Self>) {
        self.close_tab(key, false, w, cx);
        if self.tabs.deck.files().is_empty() {
            self.dismiss_open_files(w, cx);
            return;
        }
        let last = self.listed_files().len().saturating_sub(1);
        if let Some(list) = &mut self.tabs.open_files {
            list.chosen = list.chosen.min(last);
            // The button that had the focus left with its row.
            let input = list.input.clone();
            input.update(cx, |input, cx| input.focus(w, cx));
        }
        cx.notify();
    }

    fn open_files_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let count = self.listed_files().len();
        let Some(list) = &mut self.tabs.open_files else {
            return;
        };
        if event.keystroke.modifiers.modified() || list.input.read(cx).is_composing() {
            return;
        }
        match event.keystroke.key.as_str() {
            "escape" => self.dismiss_open_files(w, cx),
            key @ ("up" | "down") if count > 0 => {
                list.chosen = if key == "up" {
                    list.chosen.saturating_sub(1)
                } else {
                    (list.chosen + 1).min(count - 1)
                };
                list.scroll.scroll_to_item(list.chosen);
                cx.notify();
            }
            _ => return,
        }
        w.prevent_default();
        cx.stop_propagation();
    }

    /// The number of open files. It stays in sight for as long as there are any.
    pub(super) fn open_files_button(
        &self,
        p: Palette,
        cx: &Context<Self>,
    ) -> Option<Stateful<Div>> {
        let count = self.tabs.deck.files().len();
        if !self.visible || count == 0 {
            return None;
        }
        let place = self.tabs.open_files_button.clone();
        let open = self.tabs.open_files.is_some();
        let button = control(
            "open-files",
            format!("Open files, {count}"),
            p,
            cx,
            |_, this, w, cx| this.toggle_open_files(w, cx),
        )
        .relative()
        .h(px(28.))
        .px(px(6.))
        .gap(px(2.))
        .text_color(p.muted)
        .when(open, |button| button.bg(p.hover))
        .child(count.to_string())
        .child(glyph("chevron-down-md", 16., p.muted))
        .child(
            canvas(
                move |bounds: Bounds<Pixels>, _, _| place.set(Some(bounds)),
                |_, _, _, _| (),
            )
            .absolute()
            .inset_0()
            .size_full(),
        )
        .when(!open, |button| {
            button.tooltip(|w, cx| crate::tooltip::Tooltip::new("Open files").build(w, cx))
        });
        #[cfg(feature = "driver")]
        let button = button.key_context("DriverOpenTabs");
        Some(button)
    }

    pub(super) fn open_files_list(
        &self,
        p: Palette,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let list = (self.tabs.open_files.as_ref()).filter(|_| self.visible)?;
        let small = px((p.ui_size - 2.).max(10.));
        let files = self.listed_files();
        let mut rows = div()
            .id("open-files-rows")
            .flex()
            .flex_col()
            .p(px(4.))
            .max_h(px(320.))
            .overflow_y_scroll()
            .track_scroll(&list.scroll);
        if files.is_empty() {
            rows = rows.child(
                div()
                    .p(px(8.))
                    .text_color(p.muted)
                    .child("No open file matches."),
            );
        }
        for (i, key) in files.into_iter().enumerate() {
            let preview = self.tabs.deck.preview.as_ref() == Some(&key);
            let path = key.title().to_owned();
            let (folder, name) = names::split_path(&path);
            let folder = folder.trim_end_matches(['/', '\\']).to_owned();
            let name = name.to_owned();
            let choose = key.clone();
            rows = rows.child(
                div()
                    .id(("open-file", i))
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(28.))
                    .gap(px(8.))
                    .pl(px(8.))
                    .pr(px(4.))
                    .rounded(px(8.))
                    .cursor_default()
                    .aria_label(path.clone())
                    .when(i == list.chosen, |row| row.bg(p.hover))
                    .hover(move |row| row.bg(p.hover))
                    .child(glyph(names::file_glyph(&path), 14., p.muted))
                    .child(
                        div()
                            .flex_none()
                            .max_w(px(176.))
                            .truncate()
                            .when(preview, |name| name.italic())
                            .child(name.clone()),
                    )
                    // The end of a path tells files apart, so its start is cut.
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis_start()
                            .text_size(small)
                            .text_color(p.muted)
                            .child(folder),
                    )
                    .child(
                        control(
                            ("close-open-file", i),
                            format!("Close {name}"),
                            p,
                            cx,
                            move |_, this, w, cx| this.close_listed_file(key.clone(), w, cx),
                        )
                        .size(px(20.))
                        .child(glyph("x", 14., p.muted)),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.choose_open_file(choose.clone(), w, cx);
                    })),
            );
        }
        let button = self.tabs.open_files_button.clone();
        let panel = div()
            .id("open-files-list")
            .absolute()
            .top(px(34.))
            // Its edge meets the button's. Close side panel stands right of both.
            .right(px(38. + self.header_room))
            .w(px(304.))
            .occlude()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(12.))
            .border_1()
            .border_color(p.border)
            .bg(p.popover)
            .text_color(p.foreground)
            .text_size(px(p.ui_size))
            .line_height(px(20.))
            .shadow(p.floating_shadow())
            .capture_key_down(cx.listener(Self::open_files_key))
            .on_mouse_down_out(cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                // The button closes its own list.
                let own = button.get().is_some_and(|b| b.contains(&event.position));
                if !own && this.tabs.open_files.take().is_some() {
                    cx.notify();
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(36.))
                    .gap(px(8.))
                    .px(px(12.))
                    .border_b_1()
                    .border_color(p.border)
                    .child(glyph("search", 16., p.muted))
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&list.input)
                                .aria_label("Search open files")
                                .appearance(false)
                                .bordered(false)
                                .focus_bordered(false)
                                .w_full()
                                .p_0()
                                .text_size(px(p.ui_size)),
                        ),
                    ),
            )
            .child(rows)
            .child(
                div()
                    .flex_none()
                    .p(px(4.))
                    .border_t_1()
                    .border_color(p.border)
                    .child(
                        control(
                            "close-all-files",
                            "Close all files",
                            p,
                            cx,
                            |_, this, w, cx| {
                                this.tabs.open_files = None;
                                let files = this.tabs.deck.files();
                                this.close_files(files, w, cx);
                            },
                        )
                        .h(px(28.))
                        .px(px(8.))
                        .justify_start()
                        .child("Close all files"),
                    ),
            );
        // Above the page, which comes after the header.
        Some(deferred(panel))
    }
}
