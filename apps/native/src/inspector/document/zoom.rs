//! Document scale is relative to the fitted page, independent of decoded image pixels.
use crate::inspector::Inspector;
use gpui::{Context, Div, Focusable, KeyDownEvent, Window, prelude::*};
use gpui_component::{
    Disableable, Icon, Sizable,
    button::{Button, ButtonVariants},
};

/// Quarter steps from Fit. Each screen retains its own scale when parked.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::inspector) struct Zoom(i8);

impl Zoom {
    fn step(self, delta: i8) -> Self {
        Self((self.0 + delta).clamp(-2, 8))
    }

    pub(in crate::inspector) fn percent(self) -> u16 {
        (4 + self.0) as u16 * 25
    }

    pub(super) fn scale(self) -> f32 {
        f32::from(self.percent()) / 100.
    }
}

impl Inspector {
    fn set_document_zoom(&mut self, zoom: Zoom, cx: &mut Context<Self>) {
        if !self.visible
            || self.loading
            || self.document_index().is_none()
            || self.screen.document_zoom == zoom
        {
            return;
        }
        self.screen.document_zoom = zoom;
        if let Some((reader, _)) = &self.screen.document_view {
            reader.update(cx, |v, cx| v.zoom(zoom, cx));
            cx.notify();
        } else {
            self.zoom_office(cx);
        }
    }

    pub(in crate::inspector) fn document_zoom_controls(
        &self,
        mut tools: Div,
        cx: &Context<Self>,
    ) -> Div {
        let zoom = self.screen.document_zoom;
        let generation = self.generation;
        for (id, icon, action, next) in [
            ("zoom-out", Some("minus"), "Zoom out", zoom.step(-1)),
            ("fit-page", None, "Fit page", Zoom::default()),
            ("zoom-in", Some("plus"), "Zoom in", zoom.step(1)),
        ] {
            tools = tools.child(
                Button::new(id)
                    .ghost()
                    .xsmall()
                    .map(|button| match icon {
                        Some(icon) => button.icon(Icon::empty().path(format!("icons/{icon}.svg"))),
                        None if zoom == Zoom::default() => button.label("Fit"),
                        None => button.label(format!("{}%", zoom.percent())),
                    })
                    .accessibility_label(action)
                    .tooltip(action)
                    .disabled(next == zoom && id != "fit-page")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.generation == generation {
                            this.set_document_zoom(next, cx);
                        }
                    })),
            );
        }
        tools
    }

    pub(in crate::inspector) fn document_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let modifiers = &event.keystroke.modifiers;
        if modifiers.platform
            || modifiers.control
            || modifiers.alt
            || self
                .document_number
                .as_ref()
                .is_some_and(|field| field.input.focus_handle(cx).is_focused(window))
            || window
                .context_stack()
                .iter()
                .any(|c| c.contains("PanelTabs"))
        {
            return;
        }
        let Some(index) = self.document_index() else {
            return;
        };
        let zoom = self.screen.document_zoom;
        match event.keystroke.key.as_str() {
            "+" | "=" => self.set_document_zoom(zoom.step(1), cx),
            "-" => self.set_document_zoom(zoom.step(-1), cx),
            "0" => self.set_document_zoom(Zoom::default(), cx),
            "pageup" | "left" if zoom.percent() <= 100 => {
                if let Some(prev) = index.checked_sub(1) {
                    self.document_part(prev, window, cx);
                }
            }
            "pagedown" | "right" if zoom.percent() <= 100 => {
                self.document_part(index + 1, window, cx);
            }
            _ => return,
        }
        window.prevent_default();
        cx.stop_propagation();
    }
}
