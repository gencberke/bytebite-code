use super::*;
use gpui::{MouseButton, ObjectFit, Pixels, Point, Role, StyledImage, img, px, relative};
use gpui_base::FocusTrapElement;
use gpui_component::{
    IconName, Sizable,
    button::{Button, ButtonVariants},
};

pub(super) struct Selection {
    pub path: String,
    original: String,
    opener: gpui::WeakEntity<gpui::FocusHandle>,
    zoom: f32,
    x: f32,
    y: f32,
    drag: Option<Point<Pixels>>,
}

impl Selection {
    pub fn new(path: String, opener: gpui::WeakEntity<gpui::FocusHandle>) -> Self {
        Self {
            original: path.clone(),
            path,
            opener,
            zoom: 1.,
            x: 0.,
            y: 0.,
            drag: None,
        }
    }

    // A pending decode may finish after opening. Keep the return target mounted.
    pub(super) fn keeps(&self, path: &str) -> bool {
        path == self.path || path == self.original
    }

    fn select(&mut self, path: String) {
        self.path = path;
        self.scale(0.);
        self.drag = None;
    }

    fn clamp(&mut self, window: &Window) {
        let bounds = window.viewport_size();
        let dx = (bounds.width.as_f32() - 40.).max(0.) * (self.zoom - 1.) / 2.;
        let dy = (bounds.height.as_f32() - 120.).max(0.) * (self.zoom - 1.) / 2.;
        self.x = self.x.clamp(-dx, dx);
        self.y = self.y.clamp(-dy, dy);
    }

    fn scale(&mut self, factor: f32) {
        let next = (self.zoom * factor).clamp(1., 8.);
        if next == 1. {
            self.x = 0.;
            self.y = 0.;
        } else {
            let ratio = (next - 1.) / (self.zoom - 1.).max(0.001);
            self.x *= ratio;
            self.y *= ratio;
        }
        self.zoom = next;
    }
}

fn action(
    id: &'static str,
    icon: IconName,
    tip: &'static str,
    key: &'static str,
    cx: &Context<Media>,
) -> Button {
    Button::new(id)
        .ghost()
        .small()
        .icon(icon)
        .tooltip(tip)
        .accessibility_label(tip)
        .on_click(cx.listener(move |view, _, window, cx| {
            cx.stop_propagation();
            view.key(key, window, cx);
        }))
}

impl Media {
    fn available(&self) -> Vec<&String> {
        self.order
            .iter()
            .filter(|path| self.pictures.contains_key(*path))
            .collect()
    }

    /// Match the sent-attachment dialog. Only a focused gallery control
    /// may receive activation keys. Other input must not reach the editor.
    pub fn gallery_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let mods = &event.keystroke.modifiers;
        if !mods.platform && !mods.control && !mods.alt {
            if matches!(key, "enter" | "space")
                && self.gallery_focus.contains_focused(window, cx)
                && !self.gallery_focus.is_focused(window)
            {
                return;
            }
            self.key(key, window, cx);
        }
        cx.stop_propagation();
        window.prevent_default();
    }

    fn key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.selection.is_none() {
            return;
        }
        match key {
            "escape" | "Escape" | "esc" => {
                if let Some(trigger) = self.selection.take().and_then(|s| s.opener.upgrade()) {
                    trigger.read(cx).clone().focus(window, cx);
                }
            }
            "left" | "right" | "ArrowLeft" | "ArrowRight" => {
                let available = self.available();
                if available.len() > 1
                    && let Some(selected) = &self.selection
                    && let Some(index) = available.iter().position(|p| **p == selected.path)
                {
                    let next = if matches!(key, "right" | "ArrowRight") {
                        (index + 1) % available.len()
                    } else {
                        (index + available.len() - 1) % available.len()
                    };
                    let path = available[next].clone();
                    if let Some(selection) = self.selection.as_mut() {
                        selection.select(path);
                    }
                }
            }
            "+" | "=" | "-" | "0" => {
                if let Some(selection) = self.selection.as_mut() {
                    selection.scale(match key {
                        "-" => 0.8,
                        "0" => 0.,
                        _ => 1.25,
                    });
                }
            }
            _ => return,
        }
        cx.notify();
    }

    #[cfg(feature = "driver")]
    pub fn driver_gallery_position(&self) -> (usize, Option<usize>) {
        let available = self.available();
        let selected = self
            .selection
            .as_ref()
            .and_then(|s| available.iter().position(|p| **p == s.path));
        (available.len(), selected)
    }

    #[cfg(feature = "driver")]
    pub fn driver_gallery_focused(&self, w: &Window, cx: &App) -> bool {
        self.gallery_open() && self.gallery_focus.contains_focused(w, cx)
    }

    pub fn gallery_open(&self) -> bool {
        self.selection
            .as_ref()
            .is_some_and(|s| self.pictures.contains_key(&s.path))
    }

    /// Append last in the same root as the timeline so the gallery occludes
    /// pointer events for controls behind it.
    pub fn gallery(&self, p: Palette, cx: &Context<Self>) -> Option<AnyElement> {
        let selected = self.selection.as_ref()?;
        let picture = self.pictures.get(&selected.path)?;
        let available = self.available();
        let index = available.iter().position(|path| **path == selected.path);
        let mut bar = div()
            .flex()
            .items_center()
            .flex_none()
            .gap_2()
            .min_w_0()
            .px_3()
            .py_2()
            .bg(p.panel);
        if available.len() > 1
            && let Some(index) = index
        {
            bar = bar
                .child(action(
                    "previous-image",
                    IconName::ChevronLeft,
                    "Previous image",
                    "left",
                    cx,
                ))
                .child(format!("{} / {}", index + 1, available.len()))
                .child(action(
                    "next-image",
                    IconName::ChevronRight,
                    "Next image",
                    "right",
                    cx,
                ));
        }
        bar = bar
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(selected.path.clone()),
            )
            .child(action("zoom-out", IconName::Minus, "Zoom out", "-", cx))
            .child(
                Button::new("fit-image")
                    .small()
                    .ghost()
                    .label(format!("{:.0}%", selected.zoom * 100.))
                    .tooltip("Fit image")
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.key("0", window, cx);
                    })),
            )
            .child(action("zoom-in", IconName::Plus, "Zoom in", "+", cx))
            .child(action(
                "close-gallery",
                IconName::Close,
                "Close gallery",
                "escape",
                cx,
            ));
        let image = div()
            .relative()
            .size_full()
            .left(px(selected.x))
            .top(px(selected.y))
            .child(
                img(picture.data.clone())
                    .absolute()
                    .left(relative((1. - selected.zoom) / 2.))
                    .top(relative((1. - selected.zoom) / 2.))
                    .w(relative(selected.zoom))
                    .h(relative(selected.zoom))
                    .object_fit(ObjectFit::Contain),
            );
        let viewer = div()
            .id("media-viewport")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, event: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if let Some(selection) = view.selection.as_mut() {
                        if event.click_count == 2 {
                            selection.scale(if selection.zoom > 1. { 0. } else { 2. });
                            cx.notify();
                        }
                        selection.drag = Some(event.position);
                    }
                }),
            )
            .on_mouse_move(
                cx.listener(|view, event: &gpui::MouseMoveEvent, window, cx| {
                    if event.dragging()
                        && let Some(selection) = view.selection.as_mut()
                        && let Some(last) = selection.drag.replace(event.position)
                        && selection.zoom > 1.
                    {
                        selection.x += (event.position.x - last.x).as_f32();
                        selection.y += (event.position.y - last.y).as_f32();
                        selection.clamp(window);
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|view, _, _, _| {
                    if let Some(selection) = view.selection.as_mut() {
                        selection.drag = None;
                    }
                }),
            )
            .on_pinch(cx.listener(|view, event: &gpui::PinchEvent, window, cx| {
                cx.stop_propagation();
                if let Some(selection) = view.selection.as_mut() {
                    selection.scale(1. + event.delta);
                    selection.clamp(window);
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(|view, event: &gpui::ScrollEvent, window, cx| {
                cx.stop_propagation();
                if let Some(selection) = view.selection.as_mut() {
                    let delta = event.delta.pixel_delta(px(18.));
                    if event.modifiers.control {
                        selection.scale((delta.y.as_f32() * 0.01).exp());
                    } else {
                        selection.x += delta.x.as_f32();
                        selection.y += delta.y.as_f32();
                    }
                    selection.clamp(window);
                    cx.notify();
                }
            }))
            .child(image);
        let detail = format!(
            "{} × {}{}",
            picture.width,
            picture.height,
            if picture.animated {
                " · Still frame"
            } else {
                ""
            }
        );
        Some(
            div()
                .id("chat-gallery")
                .tab_group()
                .role(Role::Dialog)
                .aria_label("Image gallery")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .flex_col()
                .gap_2()
                .bg(p.background.opacity(0.98))
                .text_color(p.foreground)
                .text_size(px(p.ui_size))
                .child(bar)
                .child(viewer)
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .justify_center()
                        .items_center()
                        .gap_3()
                        .py_2()
                        .px_3()
                        .child(div().text_color(p.muted).child(detail))
                        .child(self.link(&selected.path, "Open file", p, cx)),
                )
                .focus_trap("chat-gallery", &self.gallery_focus)
                .into_any_element(),
        )
    }
}
