//! The chrome that the beta puts around an open file: one header of icons,
//! the quiet messages in place of a body, and the bar that moves it.
use super::{
    Inspector, Location,
    changes::change_counts,
    names,
    tabs::strip::{control, glyph},
};
use crate::theme::Palette;
use crate::tooltip::Tooltip;
use gpui::{
    Anchor, AnyElement, Context, Div, FontWeight, SharedString, Stateful, Window,
    accesskit::Toggled, div, prelude::*, px,
};
use gpui_component::{
    Icon,
    button::{Button, ButtonVariants},
    menu::{DropdownMenu, PopupMenuItem},
    scroll::{ScrollableElement, ScrollbarHandle},
};
use std::rc::Rc;

/// Fills its column with `body` and puts the bar over its right edge.
pub(super) fn scroll_area<H: ScrollbarHandle + Clone>(body: impl IntoElement, handle: &H) -> Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .w_full()
        .overflow_hidden()
        .child(body)
        .vertical_scrollbar(handle)
}

/// Choose the interaction colors before building a control. GPUI allows
/// only one hover style per element.
pub(super) fn without_highlight(p: Palette) -> Palette {
    Palette {
        hover: gpui::transparent_black(),
        pressed: gpui::transparent_black(),
        ..p
    }
}

/// A control with a tooltip that says what it does. `pressed` is given by one
/// that stays on.
fn tool_box(
    id: &'static str,
    label: impl Into<SharedString>,
    pressed: Option<bool>,
    p: Palette,
    cx: &Context<Inspector>,
    handler: impl Fn(&mut Inspector, &mut Window, &mut Context<Inspector>) + 'static,
) -> Stateful<Div> {
    let label = label.into();
    control(id, label.clone(), p, cx, move |_, this, w, cx| {
        handler(this, w, cx)
    })
    .when(!p.pressed.is_transparent(), |button| {
        button.active(move |tool| tool.bg(p.pressed))
    })
    .when(pressed == Some(true), |tool| tool.bg(p.hover))
    .when_some(pressed, |tool, on| {
        tool.aria_toggled(if on { Toggled::True } else { Toggled::False })
    })
    .tooltip(move |w, cx| Tooltip::new(label.clone()).build(w, cx))
}

/// A 24 px icon button.
pub(super) fn tool(
    id: &'static str,
    icon: &'static str,
    label: impl Into<SharedString>,
    pressed: Option<bool>,
    p: Palette,
    cx: &Context<Inspector>,
    handler: impl Fn(&mut Inspector, &mut Window, &mut Context<Inspector>) + 'static,
) -> Stateful<Div> {
    let color = if pressed == Some(true) {
        p.foreground
    } else {
        p.muted
    };
    tool_box(id, label, pressed, p, cx, handler)
        .size(px(24.))
        .child(glyph(icon, 14., color))
}

pub(super) fn message(p: Palette) -> Div {
    div()
        .flex()
        .flex_1()
        .min_h(px(160.))
        .items_center()
        .justify_center()
        .gap(px(8.))
        .px(px(24.))
        .text_center()
        .text_size(px(p.ui_size))
        .line_height(px(20.))
        .text_color(p.muted)
}

pub(super) fn pending(text: &'static str, p: Palette) -> Div {
    message(p).child(glyph("clock", 16., p.muted)).child(text)
}

impl Inspector {
    pub(super) fn failed(&self, error: String, p: Palette, cx: &Context<Self>) -> Div {
        message(p)
            .child(glyph("exclamation-mark-circle", 16., p.danger))
            .child(div().min_w_0().child(error))
            .child(self.retry(p, cx))
    }

    fn retry(&self, p: Palette, cx: &Context<Self>) -> Stateful<Div> {
        let generation = self.generation;
        control("refresh", "Retry", p, cx, move |_, this, w, cx| {
            if this.generation == generation && !this.loading {
                this.reload(w, cx);
            }
        })
        .h(px(28.))
        .px(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.foreground)
        .child("Retry")
    }

    /// The header of an open file: where it is, what changed in it and the one
    /// or two controls that its type needs. The rest is in the "···" menu.
    /// Everything that changes the body waits for a checked one.
    pub(super) fn file_header(&self, cx: &mut Context<Self>) -> Div {
        let p = Palette::current(cx);
        let page = &self.screen.page;
        let path = match &self.screen.location {
            _ if !page.title.is_empty() => page.title.clone(),
            Location::File { path, .. } => path.clone(),
            _ => String::new(),
        };
        let header = div()
            .flex()
            .flex_none()
            .items_center()
            .w_full()
            .h(px(36.))
            .gap(px(4.))
            .pl(px(16.))
            .pr(px(8.))
            .text_size(px(p.ui_size))
            .line_height(px(20.))
            .child(breadcrumb(&path, p));
        let ready = self.html_frame(cx).is_some_and(|frame| frame.ready);
        header
            .children(self.file_tools(p, cx))
            .children(self.expand_tool(ready, p, cx))
    }

    /// What can be done with the open file, for its header at either size.
    pub(super) fn file_tools(&self, p: Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let page = &self.screen.page;
        let generation = self.generation;
        let path = match &self.screen.location {
            _ if !page.title.is_empty() => page.title.clone(),
            Location::File { path, .. } => path.clone(),
            _ => String::new(),
        };
        let ready = page.checked && self.shows_body() && self.error.is_none();
        let frame = self.html_frame(cx);
        let counts = page.change.as_ref().filter(|_| ready && frame.is_none());
        let changes = counts.map(|change| {
            let on = self.shows_changes();
            let label = if on { "Hide changes" } else { "Show changes" };
            let button = tool_box(
                "show-changes",
                label,
                Some(on),
                p,
                cx,
                move |this, _, cx| {
                    if this.generation == generation {
                        this.toggle_changes_shown(cx);
                    }
                },
            )
            .aria_label(format!(
                "{label}, {} added, {} removed",
                change.additions, change.deletions
            ))
            .h(px(24.))
            .px(px(8.))
            .child(change_counts(
                change.additions.into(),
                change.deletions.into(),
                p,
            ));
            #[cfg(feature = "driver")]
            let button = button.key_context("DriverShowChanges");
            button
        });
        let preview = self
            .html_offer()
            .filter(|_| ready && !self.document_expanded)
            // Over the window a video is its player and nothing else.
            .filter(|target| !self.over || !target.is_video())
            .map(|target| self.html_toggle(target, frame.is_some(), p, cx));
        let text = ready && frame.is_none() && !page.deleted;
        let copied = self.copied.as_ref().filter(|(id, ..)| id == COPY_FILE);
        let (icon, label) = match copied {
            Some((_, true, _)) => ("check-lg", "Copied"),
            Some(_) => ("copy", "Copy failed"),
            None => ("copy", "Copy file"),
        };
        // A part of a large file must not pass for the whole of it.
        let whole = page.source.as_ref().filter(|source| text && !source.part);
        let copy = whole.map(|source| {
            let text = source.text.clone();
            control("copy-file", label, p, cx, move |_, this, _, cx| {
                this.copy_confirmed(COPY_FILE.into(), text.to_string(), cx);
            })
            .size(px(24.))
            .child(glyph(
                icon,
                14.,
                if icon == "check-lg" {
                    p.success
                } else {
                    p.muted
                },
            ))
            .tooltip(move |w, cx| Tooltip::new(label).build(w, cx))
        });
        let mut tools = Vec::new();
        tools.extend(changes.map(IntoElement::into_any_element));
        tools.extend(preview.map(IntoElement::into_any_element));
        tools.extend(
            self.table_toggle(ready, p, cx)
                .map(IntoElement::into_any_element),
        );
        if text && page.markdown.is_some() {
            tools.push(self.markdown_toggle(p, cx).into_any_element());
        }
        tools.extend(copy.map(IntoElement::into_any_element));
        tools.push(self.file_menu(path, ready, frame.is_some(), p, cx));
        tools
    }

    /// A CSV file is a table and a text.
    fn table_toggle(&self, ready: bool, p: Palette, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let page = &self.screen.page;
        let table = page.table.is_some();
        let csv = page.title.rsplit_once('.').is_some_and(|(_, ext)| {
            ext.eq_ignore_ascii_case("csv") || ext.eq_ignore_ascii_case("tsv")
        });
        let generation = self.generation;
        (ready && csv && (table || self.screen.table_source)).then(|| {
            tool(
                "table-source",
                "grid",
                "Preview table",
                Some(table),
                p,
                cx,
                move |this, w, cx| {
                    if this.generation == generation {
                        this.file_window(table.then_some(1), table, w, cx);
                    }
                },
            )
        })
    }

    fn file_menu(
        &self,
        path: String,
        ready: bool,
        framed: bool,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let page = &self.screen.page;
        let generation = self.generation;
        let weak = cx.weak_entity();
        let editor = (ready && !page.deleted).then(|| self.shared.open_label());
        let patch = page.change.as_ref().filter(|_| ready).is_some();
        let next = self.next_changed_file().is_some();
        let expand = self.can_expand_file() && !self.covers_window();
        let wrap = (ready && !framed && self.screen.can_wrap() && !self.screen.reads_markdown())
            .then_some(self.screen.wrap);
        let button = Button::new("file-actions")
            .ghost()
            .size(px(24.))
            .px_0()
            .icon(
                Icon::empty()
                    .path("icons/dots-horizontal.svg")
                    .text_color(p.muted),
            )
            .accessibility_label("File actions")
            .tooltip("File actions")
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                let item = |label: gpui::SharedString, run: Run| {
                    let weak = weak.clone();
                    PopupMenuItem::new(label).on_click(move |_, window, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            // The menu can outlive the page that it was opened on.
                            if this.generation == generation {
                                run(this, window, cx);
                            }
                        });
                    })
                };
                let copy = path.clone();
                let menu = match &editor {
                    Some(label) => menu.item(item(
                        gpui::SharedString::from(*label),
                        Rc::new(|this, _, cx| this.open_editor(cx)),
                    )),
                    None => menu,
                };
                menu.item(item(
                    "Copy path".into(),
                    Rc::new(move |_, _, cx| crate::clipboard::write(copy.clone(), cx)),
                ))
                .when(patch, |menu| {
                    menu.item(item(
                        "Copy diff".into(),
                        Rc::new(|this, _, cx| {
                            if let Some(change) = &this.screen.page.change {
                                crate::clipboard::write(change.patch.clone(), cx);
                            }
                        }),
                    ))
                })
                .when(next, |menu| {
                    menu.item(item(
                        "Next changed file".into(),
                        Rc::new(|this, window, cx| {
                            if let Some(next) = this.next_changed_file() {
                                this.open_changed(next, window, cx);
                            }
                        }),
                    ))
                })
                .when(expand, |menu| {
                    menu.item(item(
                        "Expand".into(),
                        Rc::new(|this, window, cx| this.toggle_document_size(window, cx)),
                    ))
                })
                .when_some(wrap, |menu, on| {
                    menu.separator().item(
                        item(
                            "Wrap lines".into(),
                            Rc::new(|this, _, cx| {
                                this.screen.wrap = !this.screen.wrap;
                                cx.notify();
                            }),
                        )
                        .checked(on),
                    )
                })
            });
        let menu = div().flex_none().child(button);
        #[cfg(feature = "driver")]
        let menu = menu.key_context("DriverFileActions");
        menu.into_any_element()
    }

    /// The way into an expanded page. Other files have it in their menu.
    fn expand_tool(&self, page_ready: bool, p: Palette, cx: &Context<Self>) -> Option<AnyElement> {
        page_ready.then(|| self.expand_html(p, cx))?
    }

    /// What pages and pictures lie on, a step darker than the panel.
    pub(super) fn desk(&self, p: Palette, _: &Context<Self>) -> Div {
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            // Over the window they lie on its scrim.
            .when(!self.covers_window(), |desk| desk.bg(p.code))
    }

    /// The page number and the zoom, over the pages that they are about.
    pub(super) fn page_pill(&self, p: Palette, cx: &mut Context<Self>) -> Option<Div> {
        let index = self.document_index()?;
        // Its field and zoom buttons take the theme's colors, over the scrim too.
        let p = if self.covers_window() {
            Palette::current(cx)
        } else {
            p
        };
        let doc = self.screen.page.document.as_ref()?;
        let (count, unit) = (doc.count, doc.unit);
        let generation = self.generation;
        let step = |id, icon, label: String, to: Option<usize>| {
            let p = if to.is_some() {
                p
            } else {
                without_highlight(p)
            };
            let button = tool(id, icon, label, None, p, cx, move |this, w, cx| {
                if let Some(to) = to.filter(|_| this.generation == generation) {
                    this.document_part(to, w, cx);
                }
            })
            .rounded_full()
            .when(to.is_none(), |step| step.opacity(0.5).tab_stop(false));
            #[cfg(feature = "driver")]
            let button = button.when(id == "doc-next", |step| step.key_context("DriverNextPage"));
            button
        };
        let name = unit.to_lowercase();
        let next = (index + 1 < count).then_some(index + 1);
        let digits = count.to_string().len() as f32;
        let pill = div()
            .occlude()
            .flex()
            .items_center()
            .gap(px(2.))
            .px(px(6.))
            .py(px(4.))
            .rounded_full()
            .bg(p.popover)
            .text_color(p.foreground)
            .border_1()
            .border_color(p.border)
            .shadow(p.floating_shadow())
            .text_size(px((p.ui_size - 2.).max(10.)))
            .line_height(px(16.))
            .child(step(
                "doc-prev",
                "chevron-left-md",
                format!("Previous {name}"),
                index.checked_sub(1),
            ))
            .children(self.document_number.as_ref().map(|field| {
                gpui_component::input::Input::new(&field.input)
                    .appearance(false)
                    .bordered(false)
                    .focus_bordered(false)
                    .p_0()
                    .h(px(20.))
                    .w(px(digits * 8. + 8.))
                    .text_right()
                    .text_size(px((p.ui_size - 2.).max(10.)))
                    .aria_label(unit)
            }))
            .child(
                div()
                    .px(px(4.))
                    .text_color(p.muted)
                    .child(format!("of {count}")),
            )
            .child(step(
                "doc-next",
                "chevron-right-md",
                format!("Next {name}"),
                next,
            ))
            .child(div().mx(px(4.)).w(px(1.)).h(px(12.)).bg(p.border));
        Some(
            div()
                .absolute()
                .bottom(px(16.))
                .left_0()
                .w_full()
                .flex()
                .justify_center()
                .child(self.document_zoom_controls(pill, cx)),
        )
    }

    /// Where a document or a part of a large file stands, and the ways through
    /// it. None for a file that shows whole.
    pub(super) fn position_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
        let p = Palette::current(cx);
        let page = &self.screen.page;
        let generation = self.generation;
        let mut bar = div()
            .flex()
            .flex_none()
            .items_center()
            .w_full()
            .min_h(px(32.))
            .gap(px(4.))
            .pl(px(12.))
            .pr(px(6.))
            .text_size(px((p.ui_size - 2.).max(10.)))
            .line_height(px(16.))
            .text_color(p.muted);
        if page.source.is_none() || (page.previous.is_none() && page.next.is_none()) {
            return None;
        }
        bar = bar.child(format!("{} of a large file", page.subtitle));
        bar = bar.child(div().flex_1().min_w_0());
        for (id, icon, label, to) in [
            (
                "previous-lines",
                "chevron-up-md",
                "Previous lines",
                page.previous,
            ),
            ("next-lines", "chevron-down-md", "Next lines", page.next),
        ] {
            let Some(line) = to else { continue };
            bar = bar.child(tool(id, icon, label, None, p, cx, move |this, w, cx| {
                if this.generation == generation {
                    this.file_window(Some(line), this.screen.table_source, w, cx);
                }
            }));
        }
        Some(bar)
    }
}

/// What a menu item does with the panel.
type Run = Rc<dyn Fn(&mut Inspector, &mut Window, &mut Context<Inspector>)>;

const COPY_FILE: &str = "copy-file";

/// "apps / desktop / src / **side-panels.ts**". The folders give way first.
fn breadcrumb(path: &str, p: Palette) -> Stateful<Div> {
    let (folder, name) = names::split_path(path);
    let folders: Vec<_> = folder
        .split(['/', '\\'])
        .filter(|f| !f.is_empty())
        .collect();
    let before = match folders.is_empty() {
        true => String::new(),
        false => format!("{} /\u{a0}", folders.join(" / ")),
    };
    let full = SharedString::from(path.to_owned());
    div()
        .id("inspector-title")
        .flex()
        .flex_1()
        .min_w_0()
        .child(div().min_w_0().truncate().text_color(p.muted).child(before))
        .child(
            div()
                .max_w_full()
                .flex_none()
                .truncate()
                .text_color(p.foreground)
                .child(name.to_owned()),
        )
        .tooltip(move |w, cx| Tooltip::new(full.clone()).build(w, cx))
}

/// 1,204
pub(super) fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut result = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            result.push(',');
        }
        result.push(digit);
    }
    result
}

/// A 24 px button with words, for views of their own inside the panel.
pub(super) fn text_button(
    id: &'static str,
    label: &'static str,
    primary: bool,
    enabled: bool,
    p: Palette,
    press: impl Fn(&mut Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    let (fill, text) = if primary {
        (p.accent, p.accent_text)
    } else {
        (gpui::transparent_black(), p.foreground)
    };
    div()
        .id(id)
        .role(gpui::Role::Button)
        .aria_label(label)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(24.))
        .px(px(8.))
        .rounded(px(6.))
        .bg(fill)
        .text_color(text)
        .text_size(px((p.ui_size - 2.).max(10.)))
        .line_height(px(16.))
        .font_weight(FontWeight::MEDIUM)
        .focus_visible(move |style| style.shadow(p.focus_ring()))
        .child(label)
        .map(|button| {
            if !enabled {
                return button.opacity(0.5).cursor_default();
            }
            button
                .tab_index(0)
                .cursor_default()
                .hover(move |style| {
                    if primary {
                        style.opacity(0.9)
                    } else {
                        style.bg(p.hover)
                    }
                })
                .active(move |style| {
                    if primary {
                        style.opacity(0.8)
                    } else {
                        style.bg(p.pressed)
                    }
                })
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    press(window, cx);
                })
        })
}
