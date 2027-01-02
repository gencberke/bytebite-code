use super::Scene;
use gpui::{
    AnyElement, App, Div, FontWeight, ObjectFit, Pixels, Size, div, img, prelude::*, px, relative,
    rgb,
};

impl Scene {
    // Attach only after the document generation and viewport have been
    // checked. Evicting the page or parking its tab releases the atlas slots.
    pub(in crate::inspector) fn mount(&mut self, cx: &mut App) {
        if self.images.is_empty() {
            return;
        }
        let images = self.images.clone();
        self.cleanup = Some(cx.new(move |cx| {
            cx.on_release(move |_, cx| {
                for image in images {
                    cx.drop_image(image, None);
                }
            })
            .detach();
        }));
    }

    pub(in crate::inspector) fn paper(
        &self,
        index: usize,
        viewport: Size<Pixels>,
        zoom: f32,
    ) -> AnyElement {
        let [w, h] = self.canvas.map(|n| n as f32);
        let width = (f32::from(viewport.width) - 24.).max(1.);
        let height = (f32::from(viewport.height) - 8.).max(1.);
        let scale = (width.min(1920.) / w).min(height / h) * zoom;
        div()
            .id(("slide-paper", index))
            .flex()
            .w_full()
            .overflow_x_scroll()
            .when(w * scale < width, |el| el.justify_center())
            .child(self.sheet(scale, true))
            .into_any_element()
    }

    /// The whole slide within this room, as a picture of itself.
    pub(in crate::inspector) fn small(&self, width: f32, height: f32) -> Div {
        let [w, h] = self.canvas.map(|n| n as f32);
        self.sheet((width / w).min(height / h), false)
    }

    fn sheet(&self, scale: f32, selects: bool) -> Div {
        let [w, h] = self.canvas.map(|n| n as f32);
        let mut paper = div()
            .relative()
            .flex_none()
            .overflow_hidden()
            .bg(rgb(0xffffff))
            .w(px(w * scale))
            .h(px(h * scale));
        for (i, layer) in self.layers.iter().enumerate() {
            let [x, y, cx, cy] = layer.rect.map(|n| px(n as f32 * scale));
            let frame = div()
                .absolute()
                .left(x)
                .top(y)
                .w(cx)
                .h(cy)
                .overflow_hidden();
            let shape = &layer.shape;
            paper = paper.child(if let Some(picture) = layer.picture {
                frame.child(
                    img(self.images[picture].clone())
                        .size_full()
                        .object_fit(ObjectFit::Fill),
                )
            } else {
                // One typographic point is 12,700 English Metric Units.
                let size = (shape.points.unwrap_or(18.) * 12_700. * scale).clamp(1., 512.);
                frame
                    .flex()
                    .flex_col()
                    .text_size(px(size))
                    .line_height(relative(1.15))
                    .text_color(rgb(shape.color.unwrap_or(0)))
                    .when(shape.bold == Some(true), |el| {
                        el.font_weight(FontWeight::BOLD)
                    })
                    .when(shape.centered == Some(true), |el| el.text_center())
                    .when(shape.middle == Some(true), |el| el.justify_center())
                    .map(|text| {
                        if selects {
                            let id = ("slide-text", i);
                            let words = gpui_base::SelectableText::new(id, shape.text.clone());
                            text.child(words.in_paint_order())
                        } else {
                            text.child(shape.text.clone())
                        }
                    })
            });
        }
        paper
    }
}
