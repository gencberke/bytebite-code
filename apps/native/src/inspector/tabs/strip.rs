use super::*;
use gpui::{Anchor, Div, KeyDownEvent, MouseButton, Render, Role, Stateful, div, px, svg};
use gpui_component::{
    IconName, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent},
    menu::{ContextMenuExt, DropdownMenu, PopupMenuItem},
    tooltip::Tooltip,
};

fn glyph(name: &'static str, size: f32, color: gpui::Hsla) -> gpui::Svg {
    svg()
        .path(format!("icons/{name}.svg"))
        .size(px(size))
        .flex_none()
        .text_color(color)
}

fn control(
    id: impl Into<gpui::ElementId>,
    label: impl Into<gpui::SharedString>,
    p: Palette,
    cx: &Context<Inspector>,
    handler: impl Fn(&mut Inspector, &mut Window, &mut Context<Inspector>) + 'static,
) -> Stateful<Div> {
    let handler = std::rc::Rc::new(handler);
    let pressed = handler.clone();
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.into())
        .tab_index(0)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .rounded(px(8.))
        .hover(move |style| style.bg(p.hover))
        .focus_visible(move |style| style.border_1().border_color(p.accent))
        .on_click(cx.listener(move |this, _, w, cx| {
            cx.stop_propagation();
            handler(this, w, cx)
        }))
        .on_key_down(cx.listener(move |this, e: &KeyDownEvent, w, cx| {
            if matches!(e.keystroke.key.as_str(), "enter" | "space") && !e.is_held {
                cx.stop_propagation();
                pressed(this, w, cx)
            }
        }))
}

impl Key {
    fn glyph(&self) -> Option<&'static str> {
        Some(match self {
            Self::Tool(Tab::New) => return None,
            Self::Tool(Tab::Changes) => "compare",
            Self::Tool(Tab::Files) => "folders",
            Self::Tool(Tab::Session) => "robot",
            Self::SideChat => "chats",
            Self::File(_) => "file-document",
        })
    }
}

struct DragTab {
    owner: gpui::EntityId,
    generation: u64,
    key: Key,
}
struct DragTitle(String);
impl Render for DragTitle {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .max_w(px(240.))
            .truncate()
            .child(self.0.clone())
    }
}

impl Inspector {
    pub(in crate::inspector) fn file_limit_reached(&self) -> bool {
        self.tabs.deck.limited
    }
    fn move_tab(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        if to >= self.tabs.deck.order.len() {
            return;
        }
        self.tabs.deck.reorder(from, to);
        self.tabs.cursor = to;
        self.tabs.strip.scroll_to_item(to);
        self.panel_changed(cx);
        cx.notify();
    }
    fn tab_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if !self.visible {
            return;
        }
        let at = self.tabs.cursor;
        let last = self.tabs.deck.order.len() - 1;
        let Some(key) = self.tabs.deck.order.get(at).cloned() else {
            return;
        };
        let mods = &event.keystroke.modifiers;
        if mods.platform || mods.control {
            return;
        }
        let to = match event.keystroke.key.as_str() {
            "left" => at.saturating_sub(1),
            "right" => (at + 1).min(last),
            "home" => 0,
            "end" => last,
            "enter" | "space" => {
                self.switch_tab(key, w, cx);
                cx.stop_propagation();
                return;
            }
            "delete" => {
                self.close_tab(key, w, cx);
                cx.stop_propagation();
                return;
            }
            _ => return,
        };
        if mods.alt && mods.shift {
            self.move_tab(at, to, cx);
        } else {
            self.tabs.cursor = to;
            self.tabs.strip.scroll_to_item(to);
            cx.notify();
        }
        cx.stop_propagation();
    }
    pub fn tabs(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let generation = self.generation;
        let deck = &self.tabs.deck;
        let mut strip = div()
            .id("panel-tabs")
            .tab_index(0)
            .aria_label("Panel tabs")
            .flex()
            .items_center()
            .gap(px(2.))
            .h_full()
            .min_w_0()
            .overflow_x_scroll()
            .track_scroll(&self.tabs.strip)
            .on_key_down(cx.listener(Self::tab_key));
        if self.visible {
            for (i, key) in deck.order.iter().enumerate() {
                let active = key == &deck.current;
                let title = if key == &Key::SideChat && self.tabs.side_status == "Needs reply" {
                    "Side chat · Needs reply".to_owned()
                } else {
                    key.title().to_owned()
                };
                let label = title.rsplit('/').next().unwrap_or(&title).to_owned();
                let select = key.clone();
                let close = key.clone();
                let middle = key.clone();
                let close_menu = key.clone();
                let weak = cx.weak_entity();
                let drag = DragTab {
                    owner: cx.entity_id(),
                    generation,
                    key: key.clone(),
                };
                let tab = div()
                    .id(("inspector-tab", i))
                    .flex()
                    .h(px(28.))
                    .min_w(px(64.))
                    .rounded(px(8.))
                    .flex_none()
                    .items_center()
                    .pl_2()
                    .pr_1()
                    .max_w(px(176.))
                    .cursor_pointer()
                    .aria_label(title.clone())
                    .text_color(if active { p.foreground } else { p.muted })
                    .when(active, |tab| tab.bg(p.code))
                    .when(!active && self.tabs.cursor == i, |tab| tab.bg(p.selected))
                    .when(!active, |tab| tab.hover(move |tab| tab.bg(p.hover)))
                    .when_some(key.glyph(), |tab, name| {
                        tab.child(div().mr(px(6.)).child(glyph(name, 14., p.muted)))
                    })
                    .child(div().min_w_0().truncate().child(label.clone()))
                    .child(
                        control(
                            ("close-inspector-tab", i),
                            format!("Close {title}"),
                            p,
                            cx,
                            move |this, w, cx| {
                                if this.generation == generation {
                                    this.close_tab(close.clone(), w, cx);
                                }
                            },
                        )
                        .size(px(20.))
                        .child(glyph("x", 14., if active { p.foreground } else { p.muted }))
                        .tooltip(|w, cx| Tooltip::new("Close tab").build(w, cx)),
                    )
                    .tooltip(move |w, cx| Tooltip::new(title.clone()).build(w, cx))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        if this.generation == generation {
                            this.switch_tab(select.clone(), w, cx);
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |this, _, w, cx| {
                            cx.stop_propagation();
                            if this.generation == generation {
                                this.close_tab(middle.clone(), w, cx);
                            }
                        }),
                    )
                    .on_drag(drag, move |_, _, _, cx| {
                        cx.new(|_| DragTitle(label.clone()))
                    })
                    .on_drop(cx.listener(move |this, drag: &DragTab, _, cx| {
                        if drag.owner == cx.entity_id()
                            && this.generation == generation
                            && drag.generation == generation
                            && let Some(from) =
                                this.tabs.deck.order.iter().position(|key| key == &drag.key)
                        {
                            this.move_tab(from, i, cx);
                        }
                    }))
                    .context_menu(move |menu, _, cx| {
                        let _ = weak.update(cx, |this, cx| this.close_html(cx));
                        let weak = weak.clone();
                        let key = close_menu.clone();
                        menu.item(PopupMenuItem::new("Close").on_click(move |_, w, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                if this.generation == generation {
                                    this.close_tab(key.clone(), w, cx)
                                }
                            });
                        }))
                    });
                strip = strip.child(tab);
            }
        }
        let picker = self.visible && self.tabs.overflow && deck.order.len() > 1;
        let strip_scroll = self.tabs.strip.clone();
        let owner = cx.weak_entity();
        let multiple = self.visible && deck.order.len() > 1;
        let mut header = div()
            .on_children_prepainted(move |children, w, cx| {
                // Measure without the picker's own footprint, even while it is shown.
                let reserved = if picker {
                    children.get(2).map_or(px(0.), |b| b.size.width + px(4.))
                } else {
                    px(0.)
                };
                let overflow = multiple && strip_scroll.max_offset().x > reserved + px(1.);
                if overflow != picker {
                    let owner = owner.clone();
                    w.defer(cx, move |_, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            if this.generation == generation && this.tabs.overflow != overflow {
                                this.tabs.overflow = overflow;
                                this.tabs.strip.scroll_to_item(this.tabs.cursor);
                                cx.notify();
                            }
                        });
                    });
                }
            })
            .flex()
            .items_center()
            .w_full()
            .h(px(36.))
            .text_size(px(p.ui_size))
            .line_height(px(20.))
            .flex_none()
            .pl(px(4.))
            .pr(px(6.))
            .gap(px(4.))
            .child(strip);
        if self.visible {
            header = header.child(
                control("new-inspector-tab", "New tab", p, cx, move |this, w, cx| {
                    if this.generation == generation {
                        this.select(Tab::New, w, cx);
                    }
                })
                .size(px(28.))
                .child(glyph("plus", 16., p.muted))
                .tooltip(|w, cx| Tooltip::new("New tab").build(w, cx)),
            );
            if picker {
                let weak = cx.weak_entity();
                let entries = deck.order.clone();
                let selected = deck.current.clone();
                header = header.child(
                    Button::new("pick-panel-tab")
                        .ghost()
                        .small()
                        .icon(IconName::ChevronDown)
                        .tooltip("Open tabs")
                        .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, cx| {
                            let _ = weak.update(cx, |this, cx| this.close_html(cx));
                            menu = menu.max_h(px(320.)).scrollable(true);
                            for key in &entries {
                                let weak = weak.clone();
                                let target = key.clone();
                                menu = menu.item(
                                    PopupMenuItem::new(key.title().to_owned())
                                        .checked(key == &selected)
                                        .on_click(move |_, w, cx| {
                                            let _ = weak.update(cx, |this, cx| {
                                                if this.generation == generation {
                                                    this.switch_tab(target.clone(), w, cx)
                                                }
                                            });
                                        }),
                                );
                            }
                            menu
                        }),
                );
            }
            header = header.child(div().flex_1().min_w_0());
            if deck.current != NEW && !self.side_selected() && !self.loading {
                header = header.child(
                    Button::new("refresh")
                        .ghost()
                        .small()
                        .icon(IconName::RefreshCw)
                        .tooltip("Refresh")
                        .on_click(cx.listener(move |this, _, w, cx| {
                            if this.generation == generation {
                                this.reload(w, cx)
                            }
                        })),
                );
            }
        }
        header
            .when(!self.visible, |header| header.child(div().flex_1()))
            .child(
                control("close", "Close side panel", p, cx, |_, _, cx| {
                    cx.emit(InspectorEvent::Close)
                })
                .size(px(28.))
                .child(glyph("x", 16., p.muted))
                .tooltip(|w, cx| Tooltip::new("Close side panel").build(w, cx)),
            )
    }

    pub(super) fn start_search(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(w, cx).placeholder("Search files"));
        cx.subscribe_in(&input, w, |this, input, event: &InputEvent, w, cx| {
            if this.tabs.search.as_ref() != Some(input) || !this.visible {
                return;
            }
            match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { shift: false, .. } => {
                    if !input.read(cx).is_composing()
                        && let Some(path) = this.matches(cx).into_iter().next()
                    {
                        this.open_file(path, w, cx);
                    }
                }
                _ => {}
            }
        })
        .detach();
        self.tabs.search = Some(input);
    }
    fn matches(&self, cx: &Context<Self>) -> Vec<String> {
        let Some(search) = &self.tabs.search else {
            return Vec::new();
        };
        let needle = search
            .read(cx)
            .value()
            .trim()
            .replace('\\', "/")
            .to_lowercase();
        if needle.is_empty() {
            return Vec::new();
        }
        let deck = &self.tabs.deck;
        let mut seen = std::collections::HashSet::new();
        deck.order
            .iter()
            .filter_map(|key| match key {
                Key::File(path) if !key.temporary() => Some(path),
                _ => None,
            })
            .chain(deck.changed_paths.iter())
            .chain(deck.tree.files.iter())
            .filter(|path| {
                path.replace('\\', "/").to_lowercase().contains(&needle)
                    && seen.insert(path.as_str())
            })
            .take(50)
            .cloned()
            .collect()
    }
    pub(in crate::inspector) fn open_page(&self, cx: &mut Context<Self>) -> Div {
        let mut page = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .p(px(16.))
            .gap(px(8.))
            .text_size(px(self.palette.ui_size))
            .line_height(px(20.));
        let (Some(input), Some(session)) = (&self.tabs.search, &self.session) else {
            return page;
        };
        let generation = self.generation;
        let p = self.palette;
        let focus = input.clone();
        let escape = input.clone();
        page = page.child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .h(px(36.))
                .gap(px(8.))
                .px(px(12.))
                .rounded(px(8.))
                .bg(p.code)
                .cursor_text()
                .capture_key_down(cx.listener(move |_, event: &KeyDownEvent, w, cx| {
                    if event.keystroke.key == "escape"
                        && !escape.read(cx).is_composing()
                        && !escape.read(cx).value().is_empty()
                    {
                        escape.update(cx, |input, cx| input.set_value("", w, cx));
                        cx.stop_propagation();
                        cx.notify();
                    }
                }))
                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                    focus.update(cx, |input, cx| input.focus(w, cx))
                })
                .child(glyph("search", 16., p.muted))
                .child(
                    div().flex_1().min_w_0().child(
                        Input::new(input)
                            .aria_label("Search files")
                            .appearance(false)
                            .bordered(false)
                            .focus_bordered(false)
                            .w_full()
                            .p_0()
                            .text_size(px(p.ui_size)),
                    ),
                ),
        );
        if !input.read(cx).value().trim().is_empty() {
            let paths = self.matches(cx);
            let mut list = div()
                .id("inspector-matches")
                .min_w_0()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(div().text_color(p.muted).p_2().child(
                    if paths.is_empty() && self.loading {
                        "Loading files…"
                    } else if paths.is_empty() {
                        "No matching files"
                    } else {
                        "Matching files"
                    },
                ));
            for (i, path) in paths.into_iter().enumerate() {
                list = list.child(
                    div()
                        .id(("inspector-match", i))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .h(px(32.))
                        .px(px(8.))
                        .rounded(px(8.))
                        .cursor_pointer()
                        .truncate()
                        .hover(move |el| el.bg(p.hover))
                        .child(glyph("file-document", 16., p.muted))
                        .child(div().truncate().min_w_0().child(path.clone()))
                        .on_click(cx.listener(move |this, _, w, cx| {
                            if this.generation == generation {
                                this.open_file(path.clone(), w, cx)
                            }
                        })),
                );
            }
            return page.child(list).child(
                div()
                    .text_color(p.muted)
                    .child("Search includes opened files, changes and loaded folders."),
            );
        }
        let workspace = session
            .workspace
            .trim_end_matches(['/', '\\'])
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or_default();
        let mut tools = div()
            .id("inspector-open")
            .flex()
            .flex_col()
            .gap(px(4.))
            .min_h_0()
            .overflow_y_scroll();
        let overview = &self.tabs.overview;
        for (key, summary) in [
            (Key::Tool(Tab::Changes), self.overview_label()),
            (Key::Tool(Tab::Files), workspace),
            (Key::Tool(Tab::Session), overview.agents.as_str()),
            (Key::SideChat, self.tabs.side_status),
        ] {
            if key == Key::SideChat && (!self.tabs.tools || session.archived) {
                continue;
            }
            let label = key.title().to_owned();
            let icon = key.glyph().unwrap();
            let changes = key == Key::Tool(Tab::Changes);
            let detail = if key == Key::Tool(Tab::Files) {
                session.workspace.clone()
            } else {
                summary.to_owned()
            };
            let mut row = control(label.clone(), label.clone(), p, cx, move |this, w, cx| {
                if this.generation != generation {
                    return;
                }
                match &key {
                    Key::Tool(tab) => this.select(*tab, w, cx),
                    Key::SideChat => this.request_side(cx),
                    Key::File(_) => unreachable!(),
                }
            })
            .h(px(36.))
            .px(px(8.))
            .gap(px(8.))
            .child(glyph(icon, 16., p.muted))
            .child(div().flex_none().child(label))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_right()
                    .text_size(px((p.ui_size - 2.).max(10.)))
                    .text_color(p.muted)
                    .child(summary.to_owned()),
            );
            if changes && (overview.additions > 0 || overview.deletions > 0) {
                row = row.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .text_size(px((p.ui_size - 2.).max(10.)))
                        .when(overview.additions > 0, |el| {
                            el.child(
                                div()
                                    .text_color(p.success)
                                    .child(format!("+{}", overview.additions)),
                            )
                        })
                        .when(overview.deletions > 0, |el| {
                            el.child(
                                div()
                                    .text_color(p.danger)
                                    .child(format!("−{}", overview.deletions)),
                            )
                        }),
                );
            }
            if !detail.is_empty() {
                row = row.tooltip(move |w, cx| Tooltip::new(detail.clone()).build(w, cx));
            }
            tools = tools.child(row);
        }
        page.child(div().flex_1())
            .child(tools)
            .child(div().flex_1())
    }
}
