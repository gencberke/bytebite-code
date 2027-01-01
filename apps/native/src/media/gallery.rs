use super::viewer::{PictureView, Source};
use super::*;
use gpui::Role;
use gpui_base::FocusTrapElement;

pub(super) struct Selection {
    pub path: String,
    original: String,
    original_label: String,
    label: String,
    opener: gpui::WeakEntity<gpui::FocusHandle>,
    view: Entity<PictureView>,
}

impl Selection {
    pub fn new(
        path: String,
        label: String,
        opener: gpui::WeakEntity<gpui::FocusHandle>,
        cx: &mut Context<Media>,
    ) -> Self {
        let media = cx.weak_entity();
        let close = move |window: &mut Window, cx: &mut App| {
            let _ = media.update(cx, |media, cx| media.key("escape", window, cx));
        };
        Self {
            original: path.clone(),
            original_label: label.clone(),
            label,
            path,
            opener,
            view: cx.new(|_| PictureView::new(close)),
        }
    }

    // A pending decode may finish after opening. Keep the return target mounted.
    pub(super) fn keeps(&self, path: &str) -> bool {
        path == self.path || path == self.original
    }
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
                        selection.label = if path == selection.original {
                            selection.original_label.clone()
                        } else {
                            self.pictures[&path].label.clone()
                        };
                        selection.path = path;
                        selection.view.update(cx, |view, cx| view.turn(cx));
                    }
                }
            }
            _ => {
                let view = self.selection.as_ref().map(|s| s.view.clone());
                view.inspect(|view| {
                    view.update(cx, |view, cx| view.key(key, window, cx));
                });
                return;
            }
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

    /// Append last in the window, so the picture occludes what is behind it.
    pub fn gallery(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let selected = self.selection.as_ref()?;
        let picture = self.pictures.get(&selected.path)?;
        let file = selected.path.rsplit('/').next().unwrap_or(&selected.path);
        let title = if selected.label.is_empty() {
            file.to_owned()
        } else {
            selected.label.clone()
        };
        let mut detail = format!("{file} · {} × {}", picture.width, picture.height);
        if picture.animated {
            detail.push_str(" · Still frame");
        }
        let source = Source::Still(picture.data.clone());
        selected
            .view
            .update(cx, |view, _| view.show(source, title, detail));
        Some(
            div()
                .id("chat-gallery")
                .tab_group()
                .role(Role::Dialog)
                .aria_label("Image preview")
                .absolute()
                .inset_0()
                .child(selected.view.clone())
                .focus_trap("chat-gallery", &self.gallery_focus)
                .into_any_element(),
        )
    }
}
