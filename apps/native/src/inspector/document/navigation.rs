//! Use the same reading line and one-based number field in the panel and
//! expanded document. List offsets always identify the top, not the reading line.
use crate::inspector::{Inspector, Location};
use gpui::{Context, Entity, ListState, Window, prelude::*};
use gpui_component::input::{InputEvent, InputState};
use std::ops::Range;

pub(in crate::inspector) struct Number {
    pub(in crate::inspector) input: Entity<InputState>,
    index: usize,
}

fn target(text: &str, count: usize) -> Option<usize> {
    let text = text.trim();
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse::<usize>()
        .ok()?
        .checked_sub(1)
        .filter(|i| *i < count)
}

fn reading_index(index: usize, count: usize, height: f32, offset: f32, viewport: f32) -> usize {
    let line = (viewport / 3.).min(height / 2.);
    (index + usize::from(height > 0. && offset + line >= height)).min(count.saturating_sub(1))
}

pub(super) fn current(list: &ListState) -> usize {
    let top = list.logical_scroll_top();
    let count = list.item_count();
    let Some(bounds) = list.bounds_for_item(top.item_ix) else {
        return top.item_ix.min(count.saturating_sub(1));
    };
    reading_index(
        top.item_ix,
        count,
        bounds.size.height.into(),
        top.offset_in_item.into(),
        list.viewport_bounds().size.height.into(),
    )
}

pub(super) fn nearby(list: &ListState) -> Range<usize> {
    let count = list.item_count();
    let start = list
        .logical_scroll_top()
        .item_ix
        .min(count.saturating_sub(1));
    let bottom = list.viewport_bounds().bottom();
    let mut end = start + 1;
    while end < count
        && list
            .bounds_for_item(end)
            .is_some_and(|bounds| bounds.top() < bottom)
    {
        end += 1;
    }
    start.saturating_sub(1)..(end + 1).min(count)
}

impl Inspector {
    #[cfg(feature = "driver")]
    pub fn driver_document_edit(&self, window: &Window, cx: &gpui::App) -> Option<String> {
        use gpui::Focusable;
        let input = &self.document_number.as_ref()?.input;
        (self.visible && input.focus_handle(cx).is_focused(window))
            .then(|| input.read(cx).value().to_string())
    }

    pub(in crate::inspector) fn can_expand_file(&self) -> bool {
        let page = &self.screen.page;
        self.visible
            && self.session.is_some()
            && matches!(self.screen.location, Location::File { .. })
            && self.shows_body()
            && self.error.is_none()
            && self.html.is_none()
            && page.checked
            && !page.audio
            && (page.document.is_some() || page.code || page.image.is_some())
    }

    pub fn expanded_file(&self) -> bool {
        // A PDF gives back its pages while it is read again. Keep its place.
        self.document_expanded && (self.rereading || self.can_expand_file())
    }

    pub(in crate::inspector) fn toggle_document_size(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_expand_file() {
            return;
        }
        self.document_expanded = !self.document_expanded;
        if self.document_expanded {
            self.preview_focus.focus(window, cx);
        } else {
            self.expand_button.focus(window, cx);
        }
        if let Some((_, list)) = &self.screen.document_view {
            list.remeasure();
        } else if let Some(anchor) = &self.screen.office {
            anchor.list.remeasure();
        } else if let Some(list) = &self.screen.wrapped {
            list.remeasure();
        }
        cx.notify();
    }

    pub(in crate::inspector) fn document_index(&self) -> Option<usize> {
        self.screen
            .document_view
            .as_ref()
            .map(|(_, list)| current(list))
            .or_else(|| self.office_index())
    }

    pub(in crate::inspector) fn document_escape(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use gpui::Focusable;
        if event.keystroke.key != "escape" || event.is_held || event.keystroke.modifiers.modified()
        {
            return;
        }
        if let Some(field) = &self.document_number
            && field.input.focus_handle(cx).is_focused(window)
        {
            if field.input.read(cx).is_composing() {
                return;
            }
            let Some(index) = self.document_index() else {
                return;
            };
            // Blur commits the input, so restore the reading position before moving focus.
            field.input.update(cx, |input, cx| {
                input.set_value((index + 1).to_string(), window, cx)
            });
            self.preview_focus.focus(window, cx);
            window.prevent_default();
        } else if self.expanded_file() {
            self.toggle_document_size(window, cx);
        } else {
            return;
        }
        cx.stop_propagation();
    }

    pub(in crate::inspector) fn sync_document_number(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.document_index() else {
            self.document_number = None;
            return;
        };
        if let Some(field) = &mut self.document_number {
            if field.index != index {
                field.index = index;
                field.input.update(cx, |input, cx| {
                    input.set_value((index + 1).to_string(), window, cx)
                });
            }
            return;
        }
        let input = cx.new(|cx| InputState::new(window, cx).default_value((index + 1).to_string()));
        cx.subscribe_in(
            &input,
            window,
            |this, input, event: &InputEvent, window, cx| {
                if !this.visible
                    || this.loading
                    || this
                        .document_number
                        .as_ref()
                        .is_none_or(|field| &field.input != input)
                {
                    return;
                }
                match event {
                    InputEvent::Focus => {
                        input.update(cx, |input, cx| input.select_all(window, cx));
                        return;
                    }
                    InputEvent::Blur | InputEvent::PressEnter { .. } => {}
                    _ => return,
                }
                let Some(doc) = &this.screen.page.document else {
                    return;
                };
                let Some(current) = this.document_index() else {
                    return;
                };
                let next = target(input.read(cx).value().as_str(), doc.count).unwrap_or(current);
                input.update(cx, |input, cx| {
                    input.set_value((next + 1).to_string(), window, cx)
                });
                if current != next {
                    this.document_part(next, window, cx);
                }
            },
        )
        .detach();
        self.document_number = Some(Number { input, index });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jumps_to_unmeasured_pages_do_not_request_intervening_pages() {
        use gpui::{ListAlignment, ListOffset, px};
        let list = ListState::new(500, ListAlignment::Top, px(80.));
        for (index, expected) in [(0, 0..2), (46, 45..48), (499, 498..500)] {
            list.scroll_to(ListOffset {
                item_ix: index,
                offset_in_item: px(0.),
            });
            assert_eq!(current(&list), index);
            assert_eq!(nearby(&list), expected);
        }
    }
    #[test]
    fn page_numbers_are_one_based_and_never_wrap() {
        assert_eq!(target(" 3 ", 3), Some(2));
        for invalid in ["0", "4", "-1", "1.2", "", "18446744073709551616"] {
            assert_eq!(target(invalid, 3), None);
        }
    }
    #[test]
    fn reading_line_moves_before_the_top_edge_and_stops_at_the_last_page() {
        assert_eq!(reading_index(1, 5, 600., 399., 600.), 1);
        assert_eq!(reading_index(1, 5, 600., 400., 600.), 2);
        assert_eq!(reading_index(1, 5, 200., 99., 900.), 1);
        assert_eq!(reading_index(1, 5, 200., 100., 900.), 2);
        assert_eq!(reading_index(4, 5, 200., 100., 900.), 4);
    }
}
