//! What a control is called, over it (`ui/tooltip.tsx`).
//!
//! The same calls as the toolkit's tooltip, in the desktop's inverted colors
//! and without its margin: the window already leaves the gap.
use gpui::{
    AnyElement, AnyView, App, AppContext, Context, IntoElement, ParentElement, Pixels, Render,
    SharedString, Styled, Window, div, prelude::FluentBuilder, px,
};
use gpui_component::{ActiveTheme, kbd::Kbd};

type Draw = Box<dyn Fn(&mut Window, &mut App) -> AnyElement>;

enum Content {
    Text(SharedString),
    Element(Draw),
}

pub struct Tooltip {
    content: Content,
    keys: Option<Kbd>,
    widest: Pixels,
}

impl Tooltip {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            content: Content::Text(text.into()),
            keys: None,
            widest: px(420.),
        }
    }

    /// More than a name, read anew on every frame.
    pub fn element<E: IntoElement>(build: impl Fn(&mut Window, &mut App) -> E + 'static) -> Self {
        Self {
            content: Content::Element(Box::new(move |w, cx| build(w, cx).into_any_element())),
            keys: None,
            widest: px(420.),
        }
    }

    /// For a path, which reads better on one line.
    pub fn max_w(mut self, widest: Pixels) -> Self {
        self.widest = widest;
        self
    }

    pub fn key_binding(mut self, keys: Option<Kbd>) -> Self {
        self.keys = keys;
        self
    }

    pub fn build(self, _: &mut Window, cx: &mut App) -> AnyView {
        cx.new(|_| self).into()
    }
}

impl Render for Tooltip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme();
        let (surface, text) = (t.foreground, t.background);
        div()
            .flex()
            .font_family(t.font_family.clone())
            .text_size(px(12.))
            .line_height(px(16.))
            .max_w(self.widest)
            .px_2()
            .py_1()
            .rounded(px(6.))
            .shadow_md()
            .bg(surface)
            .text_color(text)
            .child(div().min_w_0().child(match &self.content {
                Content::Text(text) => text.clone().into_any_element(),
                Content::Element(build) => build(window, cx),
            }))
            .when_some(self.keys.clone(), |d, keys| {
                d.child(
                    div()
                        .flex_none()
                        .ml_2()
                        .text_color(text.opacity(0.5))
                        .child(keys.appearance(false)),
                )
            })
    }
}
