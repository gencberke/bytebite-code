use super::{Action as Input, Dialog, Item, Phase};
use crate::theme::Palette;
use gpui::{prelude::*, *};

fn row() -> Div {
    div().flex().items_center().min_w_0().gap(px(8.))
}
fn column() -> Div {
    div().flex().flex_col().min_w_0().gap(px(6.))
}
fn note(text: impl Into<SharedString>, p: Palette) -> Div {
    div()
        .min_w_0()
        .whitespace_normal()
        .text_size(px((p.ui_size - 2.).max(10.)))
        .text_color(p.muted)
        .child(text.into())
}
fn icon(name: &str, color: Hsla) -> Svg {
    svg()
        .path(format!("icons/{name}.svg"))
        .size(px(16.))
        .flex_shrink_0()
        .text_color(color)
}

// GPUI carries the original press across a repaint. The second
// click on Preview must never count as a separate confirmation.
fn single_click(event: &ClickEvent) -> bool {
    event.click_count() <= 1
        && !matches!(event, ClickEvent::Mouse(mouse) if mouse.down.click_count > 1)
}

impl Item {
    fn description(&self) -> String {
        let entry = &self.entry;
        let total = entry.messages.saturating_add(entry.omitted);
        let time = chrono::DateTime::from_timestamp_millis(entry.modified_ms)
            .map(|t| {
                t.with_timezone(&chrono::Local)
                    .format("%b %-d, %Y, %H:%M")
                    .to_string()
            })
            .unwrap_or_else(|| "Unknown date".into());
        let retained = if entry.omitted == 0 {
            String::new()
        } else {
            format!("{} of ", entry.messages)
        };
        format!(
            "{} · {}{time} · {retained}{total} {}",
            self.source,
            if entry.resumable { "" } else { "Read-only · " },
            if total == 1 { "message" } else { "messages" }
        )
    }
}

impl Dialog {
    pub fn key(&self, event: &KeyDownEvent, w: &mut Window, cx: &mut App) -> Option<Input> {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        if key == "tab" {
            if mods.shift {
                w.focus_prev(cx);
            } else {
                w.focus_next(cx);
            }
            if !self.focus.contains_focused(w, cx) {
                self.focus.focus(w, cx);
            }
        } else if matches!(key, "enter" | "space")
            && !mods.modified()
            && self.focus.contains_focused(w, cx)
            && !self.focus.is_focused(w)
        {
            // Native GPUI activation is a single click on key-up.
            return None;
        }
        cx.stop_propagation();
        w.prevent_default();
        (key == "escape" || (mods.platform || mods.control) && key == "w").then_some(Input::Close)
    }

    pub fn render<T: 'static>(
        &self,
        p: Palette,
        w: &Window,
        cx: &Context<T>,
        handle: impl Fn(&mut T, Input, &mut Window, &mut Context<T>) + Copy + 'static,
    ) -> AnyElement {
        let view = &self.review;
        let list = view.phase == Phase::List;
        let busy = self.busy();
        let error = if let Phase::Failed(error) = &view.phase {
            Some(error)
        } else {
            None
        };
        let selected = view.selected();
        let title = if list {
            "Import external sessions"
        } else {
            "Review import"
        };
        let warning = selected.map(|item| {
            if item.entry.resumable {
                "Close the original client before continuing a session here. Both clients use the same history."
            } else {
                "This copy is read-only. Continue in the original client."
            }
        });
        let description = if list {
            "Choose one conversation from the last 30 days in this project."
        } else {
            // The source warning must stay in view even when the review scrolls.
            warning.unwrap_or("Check the conversation and destination before importing.")
        };
        let mut content = column()
            .gap(px(14.))
            .id(if list {
                "import-sources"
            } else if error.is_some() {
                "import-failure"
            } else {
                "import-review"
            })
            .min_h_0()
            .overflow_y_scroll();
        if let Some(error) = error {
            content = content.child(note(error.clone(), p).text_color(p.warning).flex_shrink_0());
        }
        let mut notices = view.notices.clone();
        if let Some(source) = self.next_source() {
            notices.push(format!("Checking {}…", source.label));
        }
        if !notices.is_empty() {
            content = content.child(note(notices.join(" "), p).flex_shrink_0());
        }
        let profile = if list {
            self.sources
                .iter()
                .map(|s| s.label.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        } else {
            selected.map(|item| item.source.clone()).unwrap_or_default()
        };
        let remote = self.host.is_some();
        if let Some(label) = &self.host {
            content = content.child(note(format!("Computer · {label}"), p));
        }
        let narrow = w.viewport_size().width < px(640.);
        content = content.child(
            div()
                .flex()
                .when(narrow, |v| v.flex_col())
                .flex_shrink_0()
                .gap(px(12.))
                .bg(p.code)
                .rounded(px(10.))
                .p(px(12.))
                .child(
                    column()
                        .when(!narrow, |v| v.flex_1())
                        .child(note("Destination project", p))
                        .child(
                            row()
                                .items_start()
                                .child(icon("folder", p.muted))
                                .child(div().min_w_0().child(self.project.clone())),
                        ),
                )
                .child(
                    column()
                        .when(!narrow, |v| v.flex_1())
                        .child(note(
                            match (list, remote) {
                                (true, true) => "Host profiles",
                                (true, false) => "Local profiles",
                                (false, _) => "Source profile",
                            },
                            p,
                        ))
                        .child(profile),
                ),
        );
        if view.items.is_empty() {
            if self.next_source().is_some() {
                content = content.child(if remote {
                    "Reading host history…"
                } else {
                    "Reading local history…"
                });
            } else {
                let (symbol, headline, detail) = if view.readable {
                    (
                        "message-circle",
                        "No conversations available to import",
                        "Check that you selected the project folder where the conversation started. You can add profiles in Settings.",
                    )
                } else {
                    (
                        "triangle-alert",
                        if remote {
                            "Host history unavailable"
                        } else {
                            "Local history unavailable"
                        },
                        if remote {
                            "Check profile folders on the host, then refresh."
                        } else {
                            "Check profile folders in Settings, then refresh."
                        },
                    )
                };
                content = content.child(
                    row()
                        .items_start()
                        .flex_shrink_0()
                        .child(icon(symbol, p.muted))
                        .child(column().child(headline).child(note(detail, p))),
                );
            }
        } else {
            content = content.child(
                row()
                    .flex_shrink_0()
                    .justify_between()
                    .child(if list {
                        "Recent conversations"
                    } else {
                        "Selected conversations"
                    })
                    .when(list, |v| v.child(note("Last 30 days", p))),
            );
            let mut choices = column()
                .id("import-options")
                .gap(px(3.))
                .bg(p.code)
                .rounded(px(10.))
                .p(px(4.))
                .flex_shrink_0()
                .when(list, |v| {
                    v.role(Role::ListBox).aria_label("Recent conversations")
                });
            let mut omitted = false;
            for item in &view.items {
                let checked = view.selected.as_ref() == Some(&item.choice);
                if !list && !checked {
                    continue;
                }
                omitted |= item.entry.omitted != 0;
                let info = item.description();
                let title = item.entry.title.clone();
                let data = column()
                    .gap(px(3.))
                    .flex_1()
                    .child(title.clone())
                    .child(note(info.clone(), p));
                let line = row()
                    .items_start()
                    .flex_shrink_0()
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(7.));
                if !list {
                    choices =
                        choices.child(line.child(icon("message-circle", p.muted)).child(data));
                    continue;
                }
                let click = item.choice.clone();

                choices = choices.child(
                    line.id(format!(
                        "import-entry-{}-{}",
                        item.choice.instance, item.choice.revision
                    ))
                    .role(Role::ListBoxOption)
                    .aria_selected(checked)
                    .aria_label(title)
                    .aria_description(info)
                    .tab_index(0)
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.hover))
                    .focus_visible(move |s| s.border_1().border_color(p.accent))
                    .when(checked, |v| v.bg(p.selected))
                    .child(
                        div()
                            .mt(px(2.))
                            .size(px(16.))
                            .flex_shrink_0()
                            .rounded(px(4.))
                            .border_1()
                            .border_color(p.muted)
                            .when(checked, |v| {
                                v.bg(p.accent).child(icon("check", p.accent_text))
                            }),
                    )
                    .child(data)
                    .on_click(cx.listener(move |this, _, w, cx| {
                        handle(this, Input::Choose(click.clone()), w, cx)
                    })),
                );
            }
            content = content.child(choices);
            let mut details = column().flex_1().min_w_0().gap(px(4.));
            if omitted {
                details = details.child(note(
                    "Long conversations keep the first request and the latest 199 messages.",
                    p,
                ));
            }
            details = details.child(note(
                if remote {
                    "Import reads history on the host without changing it or running the provider."
                } else {
                    "Import reads local history without changing it or running the provider."
                },
                p,
            ));
            if list && let Some(warning) = warning {
                details = details.child(note(warning, p));
            }
            content = content.child(
                row()
                    .flex_shrink_0()
                    .items_start()
                    .child(icon("info", p.muted))
                    .child(details),
            );
        }
        let button = |label: &'static str, input: Input, enabled: bool, primary: bool| {
            let body = row()
                .h(px(30.))
                .px(px(10.))
                .rounded(px(7.))
                .flex_shrink_0()
                .child(label)
                .when(primary, |v| v.bg(p.accent).text_color(p.accent_text));
            if !enabled {
                return body.opacity(0.5).into_any_element();
            }
            body.id(label)
                .aria_label(label)
                .role(Role::Button)
                .tab_index(0)
                .cursor_pointer()
                .hover(move |s| {
                    if primary {
                        s.opacity(0.85)
                    } else {
                        s.bg(p.hover)
                    }
                })
                .focus_visible(move |s| s.border_1().border_color(p.foreground))
                .on_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
                    cx.stop_propagation();
                    if single_click(event) {
                        handle(this, input.clone(), w, cx)
                    }
                }))
                .into_any_element()
        };
        let mut footer = row().flex_wrap().flex_shrink_0().justify_end();
        if list {
            if !view.items.is_empty() {
                footer = footer.child(
                    note(
                        if selected.is_some() {
                            "1 selected"
                        } else {
                            "Select a conversation to continue."
                        },
                        p,
                    )
                    .flex_1(),
                );
            }
            footer = footer
                .child(button(
                    "Refresh",
                    Input::Refresh,
                    self.next_source().is_none(),
                    false,
                ))
                .child(button(
                    if view.items.is_empty() {
                        "Close"
                    } else {
                        "Cancel"
                    },
                    Input::Close,
                    true,
                    false,
                ));
            if !view.items.is_empty() {
                footer = footer.child(button(
                    "Preview import",
                    Input::Preview,
                    selected.is_some() && self.next_source().is_none(),
                    true,
                ));
            }
        } else if error.is_some() {
            footer = footer
                .child(button("Refresh history", Input::Refresh, true, false))
                .child(button("Close", Input::Close, true, false));
        } else {
            footer = footer
                .child(button("Back", Input::Back, !busy, false))
                .when_some(selected, |footer, item| {
                    footer.child(button(
                        if busy {
                            "Importing…"
                        } else {
                            "Import session"
                        },
                        Input::Confirm(item.choice.clone()),
                        !busy,
                        true,
                    ))
                });
        }
        let size = w.viewport_size();
        let body = column()
            .w(px((size.width.as_f32() - 32.).clamp(1., 540.)))
            .max_h(px((size.height.as_f32() - 32.).max(1.)))
            .gap(px(16.))
            .p(px(22.))
            .rounded(px(14.))
            .bg(p.popover)
            .border_1()
            .border_color(p.border)
            .shadow_lg()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                column()
                    .flex_shrink_0()
                    .child(
                        div()
                            .text_size(px(p.ui_size + 4.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(note(description, p)),
            )
            .child(content)
            .child(footer);
        div()
            .id("external-import")
            .absolute()
            .inset_0()
            .occlude()
            .bg(black().opacity(0.5))
            .flex()
            .items_center()
            .justify_center()
            .role(Role::Dialog)
            .aria_label(title)
            .aria_description(description)
            .track_focus(&self.focus)
            .tab_group()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, w, cx| {
                    cx.stop_propagation();
                    handle(this, Input::Close, w, cx)
                }),
            )
            .child(body)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{ClickEvent, MouseClickEvent, single_click};

    #[test]
    fn a_repaint_between_down_and_up_cannot_turn_a_double_click_into_confirmation() {
        let mut event = MouseClickEvent::default();
        event.down.click_count = 2;
        event.up.click_count = 1;
        assert!(!single_click(&ClickEvent::Mouse(event.clone())));
        event.down.click_count = 1;
        assert!(single_click(&ClickEvent::Mouse(event.clone())));
        event.up.click_count = 2;
        assert!(!single_click(&ClickEvent::Mouse(event)));
    }
}
