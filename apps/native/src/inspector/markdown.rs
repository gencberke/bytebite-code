//! A Markdown file as the document that it is: real heading steps and a width
//! to read at. Its source is one press away.
use super::{
    Inspector,
    tabs::strip::{control, glyph},
};
use crate::{theme::Palette, tooltip::Tooltip};
use gpui::{
    AnyElement, App, Context, FontWeight, HighlightStyle, Overflow, StyleRefinement, WhiteSpace,
    Window, div, prelude::*, px, relative, rems, transparent_black,
};
use gpui_base::text::{CodeBlock, MarkdownExtensions, TextView, TextViewStyle};
use std::sync::{Arc, OnceLock};

/// The chat's reading line.
const LINE: f32 = 1.6;
const MEASURE: f32 = 640.;

type Runs = Vec<(std::ops::Range<usize>, HighlightStyle)>;
type Highlighter = Arc<dyn Fn(&CodeBlock) -> Runs + Send + Sync>;

/// The colors of the source view. The reader keeps a block's colors only while
/// it gets the same highlighter.
fn highlighter(dark: bool) -> Highlighter {
    static LIGHT: OnceLock<Highlighter> = OnceLock::new();
    static DARK: OnceLock<Highlighter> = OnceLock::new();
    let slot = if dark { &DARK } else { &LIGHT };
    slot.get_or_init(|| {
        Arc::new(move |block| {
            let Some(lang) = block.lang() else {
                return Vec::new();
            };
            let tokens =
                crate::message::syntax::file_tokens(&format!("code.{lang}"), &block.code());
            let style = |token: crate::message::syntax::Token| HighlightStyle {
                color: Some(token.color(dark)),
                ..Default::default()
            };
            (tokens.into_iter())
                .map(|(range, token)| (range, style(token)))
                .collect()
        })
    })
    .clone()
}

fn style(p: Palette, cx: &App) -> TextViewStyle {
    let mono = crate::scene::mono_font_family(cx);
    let base = StyleRefinement::default;
    let mut block = base()
        .font_family(mono.clone())
        .text_size(px(p.code_size))
        .line_height(relative(1.5))
        .text_color(p.code_text())
        .bg(p.code)
        .border_0()
        .rounded(px(12.))
        .px(px(12.))
        .py(px(8.));
    block.overflow.x = Some(Overflow::Scroll);
    block.text.white_space = Some(WhiteSpace::Nowrap);
    let mut table = base()
        // The first column stands on the edge of the text, as in a reply.
        .w_auto()
        .mx(px(-8.))
        .text_size(px(p.chat_size))
        .line_height(relative(LINE))
        .bg(transparent_black())
        .border_0()
        .rounded(px(0.));
    table.overflow.x = Some(Overflow::Scroll);
    let mut cell = base()
        .px(px(8.))
        .py(px(8.))
        .border_color(transparent_black());
    cell.text.white_space = Some(WhiteSpace::Nowrap);
    let reading = p.foreground.opacity(0.94);
    TextViewStyle::default()
        .with_foreground(reading)
        .with_muted_foreground(p.muted)
        .with_link(p.chat_link())
        .with_web_flow(true)
        .with_code_label(
            base()
                .text_size(px((p.ui_size - 2.).max(10.)))
                .line_height(relative(1.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.chat_faint()),
        )
        .with_selection(p.diff_selection())
        .with_code_background(p.code)
        .with_border(p.border)
        .with_paragraph_gap(rems(1.))
        .with_strong(HighlightStyle {
            color: Some(p.foreground),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..Default::default()
        })
        .with_heading(move |level| {
            let heading = StyleRefinement::default()
                .text_color(p.foreground)
                .font_weight(FontWeight::MEDIUM)
                .p_0();
            match level {
                1 => heading
                    .text_size(px(p.chat_size + 4.))
                    .line_height(relative(1.4)),
                2 => heading
                    .text_size(px(p.chat_size))
                    .line_height(relative(LINE))
                    .mt(px(16.))
                    .pb(px(6.))
                    .border_b_1()
                    .border_color(p.border),
                _ => heading
                    .text_size(px(p.ui_size))
                    .line_height(relative(LINE))
                    .mt(px(8.)),
            }
        })
        .with_inline_code(HighlightStyle {
            color: Some(p.code_text()),
            background_color: Some(p.code),
            ..Default::default()
        })
        .with_inline_code_style(
            base()
                .font_family(mono)
                .text_size(px(p.code_size))
                .text_color(p.code_text())
                .bg(p.code)
                .px(px(4.))
                .py(px(1.))
                .rounded(px(4.)),
        )
        .with_list_style(base().text_color(reading))
        .with_blockquote_style(
            base()
                .text_color(p.chat_faint())
                .border_color(p.border)
                .pl(px(12.)),
        )
        .with_code_block(block)
        .with_table(table)
        .with_table_head(
            base()
                .bg(transparent_black())
                .text_color(p.foreground)
                .font_weight(FontWeight::MEDIUM),
        )
        .with_table_cell(cell)
        .with_dark(p.dark)
}

impl Inspector {
    pub(super) fn markdown_view(&self, cx: &Context<Self>) -> Option<AnyElement> {
        static EXTENSIONS: OnceLock<MarkdownExtensions> = OnceLock::new();
        if !self.screen.reads_markdown() {
            return None;
        }
        let page = &self.screen.page;
        let source = page.markdown.as_ref()?;
        let p = Palette::current(cx);
        // No task-toggle handler, links, raw HTML or image resolution. All
        // content is confined to the same verified source snapshot.
        // The key outlives a reread, so new text keeps the reading position.
        let session = &self.session.as_ref()?.id;
        let weak = cx.weak_entity();
        let key = gpui::SharedString::from(format!("file-markdown-{session}-{}", page.title));
        let view = TextView::markdown(key, source.clone())
            .markdown_extensions(
                EXTENSIONS
                    .get_or_init(|| MarkdownExtensions::default().raw_html(false))
                    .clone(),
            )
            .style(style(p, cx))
            .shared_code_block_highlighter(highlighter(p.dark))
            .code_block_actions(move |block, _, cx| {
                let code = block.code();
                let id = block.span.as_ref().map_or(0, |span| span.start);
                let id = format!("copy-code-{id}");
                weak.update(cx, |this, cx| this.copy_code(id, code, p, cx))
                    .unwrap_or_else(|_| div().into_any_element())
            })
            .link(|_, _| None)
            .image_source(|_| gpui::ImageSource::from(|_: &mut Window, _: &mut App| None))
            .scrollable(true)
            .size_full();
        Some(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .w_full()
                .justify_center()
                .overflow_hidden()
                .text_size(px(p.chat_size))
                .line_height(relative(LINE))
                .child(
                    div()
                        .h_full()
                        .w_full()
                        .max_w(px(MEASURE))
                        .px(px(32.))
                        .pt(px(16.))
                        .child(view),
                )
                .into_any_element(),
        )
    }

    fn copy_code(
        &self,
        id: String,
        code: gpui::SharedString,
        p: Palette,
        cx: &Context<Self>,
    ) -> AnyElement {
        let (icon, color, label) = match self.copied.as_ref().filter(|(copied, ..)| *copied == id) {
            Some((_, true, _)) => ("check-lg", p.success, "Copied"),
            Some(_) => ("copy", p.danger, "Copy failed"),
            None => ("copy", p.chat_faint(), "Copy code"),
        };
        control("copy-code", label, p, cx, move |_, this, _, cx| {
            this.copy_confirmed(id.clone(), code.to_string(), cx);
        })
        .size(px(24.))
        .child(glyph(icon, 14., color))
        .tooltip(move |w, cx| Tooltip::new(label).build(w, cx))
        .into_any_element()
    }

    /// Read and Source, for a file that is both.
    pub(super) fn markdown_toggle(&self, p: Palette, cx: &Context<Self>) -> gpui::Div {
        let read = self.screen.reads_markdown();
        let item = |id: &'static str, label: &'static str, on: bool, reads: bool| {
            super::tabs::strip::control(id, label, p, cx, move |_, this, _, cx| {
                this.screen.read_markdown = reads;
                cx.notify();
            })
            .role(gpui::Role::RadioButton)
            .aria_toggled(if on {
                gpui::accesskit::Toggled::True
            } else {
                gpui::accesskit::Toggled::False
            })
            .h(px(20.))
            .px(px(8.))
            .rounded(px(6.))
            .text_size(px((p.ui_size - 2.).max(10.)))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if on { p.foreground } else { p.muted })
            .when(on, |item| {
                item.bg(if p.dark { p.pressed } else { p.background })
                    .shadow(vec![
                        gpui::BoxShadow::new(px(0.), px(0.), p.border).spread_radius(px(1.)),
                    ])
            })
            .child(label)
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .p(px(2.))
            .gap(px(2.))
            .rounded(px(8.))
            .bg(p.code)
            .child(item("read-markdown", "Read", read, true))
            .child(item("markdown-source", "Source", !read, false))
    }
}
