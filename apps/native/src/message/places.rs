//! What a message writes inside a line that is more than text: a place in a
//! file such as `src/a.rs:12`, which opens, and an image, which is not loaded
//! there and shows its words.
use super::FileLinks;
use crate::theme::Palette;
use gpui::{
    App, InteractiveElement, ParentElement, Role, SharedString, StatefulInteractiveElement, Styled,
    Window, div, px,
};
use gpui_base::text::{
    InlineElement, InlineRenderContext, MarkdownNode, MarkdownParseContext, MarkdownPlugin,
    markdown_ast::Node,
};
use std::sync::Arc;

/// An inline object is one piece, so it wraps inside itself beyond this.
const WIDEST: f32 = 560.;
const NAME: &str = "message-place";

pub(super) struct Places {
    pub(super) files: Option<Arc<FileLinks>>,
    pub(super) palette: Palette,
    pub(super) mono: SharedString,
}

enum Piece {
    /// The place as a link destination.
    Place(String),
    Image,
}

impl MarkdownPlugin for Places {
    fn name(&self) -> &str {
        NAME
    }

    fn parse(&self, node: &Node, _: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let (piece, text) = match node {
            Node::InlineCode(code) => (Piece::Place(place(&code.value)?), code.value.clone()),
            Node::Image(image) => (Piece::Image, image_words(&image.alt, &image.url)),
            Node::ImageReference(image) => (Piece::Image, image_words(&image.alt, "")),
            _ => return None,
        };
        Some(MarkdownNode::new(NAME, piece).text(text))
    }

    fn render_inline(
        &self,
        node: &MarkdownNode,
        around: &InlineRenderContext,
        window: &mut Window,
        _: &mut App,
    ) -> Option<InlineElement> {
        let text = SharedString::from(node.as_text().to_owned());
        let words = div().max_w(px(WIDEST)).child(text.clone());
        let Piece::Place(href) = node.data::<Piece>()? else {
            return Some(InlineElement::new(words));
        };
        let p = self.palette;
        let size = px(p.code_size);
        let line = (size * super::CODE_LINE_HEIGHT).round();
        let font = window
            .text_system()
            .resolve_font(&gpui::font(self.mono.clone()));
        let baseline = px(1.) + window.text_system().baseline_offset(font, size, line);
        let code = words
            .px(px(4.))
            .py(px(1.))
            .rounded(px(4.))
            .bg(super::inline_code_surface(p))
            .font_family(self.mono.clone())
            .text_size(size)
            .line_height(line)
            .text_color(super::code_text(p));
        // Code inside a link belongs to that link.
        let open = self
            .files
            .clone()
            .filter(|_| around.text_style().underline.is_none())
            .and_then(|files| {
                let reference = crate::links::reference(href, &files.workspace)?;
                Some((files, reference))
            });
        let Some((files, reference)) = open else {
            return Some(InlineElement::new(code).with_baseline(baseline));
        };
        let label = SharedString::from(format!("Open {text}"));
        let tip = label.clone();
        let ring = p.focus_ring();
        let start = node.source_range().map_or(0, |range| range.start);
        let link = code
            .id((NAME, start))
            .role(Role::Link)
            .aria_label(label)
            .tab_index(0)
            .cursor_pointer()
            .underline()
            .text_decoration_color(p.chat_link().opacity(0.4))
            .hover(move |s| s.underline().text_decoration_color(p.chat_link()))
            .focus_visible(move |s| s.shadow(ring.clone()))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                (files.open)(reference.clone(), window, cx);
            })
            .tooltip(move |w, cx| crate::tooltip::Tooltip::new(tip.clone()).build(w, cx));
        Some(InlineElement::new(link).with_baseline(baseline))
    }
}

fn image_words(alt: &str, url: &str) -> String {
    let name = url.rsplit(['/', '\\']).next().unwrap_or_default();
    [alt.trim(), name]
        .into_iter()
        .find(|words| !words.is_empty())
        .unwrap_or("Image")
        .to_owned()
}

/// Inline code must look like a file name with a position, "a.rs:12" or
/// "a.rs:12:4". Its text is literal, so the destination escapes what a link
/// would read.
fn place(text: &str) -> Option<String> {
    let number = |text: &str| {
        (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
            .then(|| text.parse::<u32>().ok())
            .flatten()
            .filter(|n| *n > 0)
    };
    let file = |path: &str| {
        path.rsplit_once('.').is_some_and(|(name, end)| {
            !name.is_empty()
                && !end.is_empty()
                && end.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
    };
    if text.starts_with(char::is_whitespace)
        || text.contains(['\r', '\n'])
        || text.contains("://")
        || text.starts_with("//")
        || text.starts_with("\\\\")
    {
        return None;
    }
    let (before, last) = text.rsplit_once(':')?;
    number(last)?;
    let path = if file(before) {
        before
    } else {
        let (path, line) = before.rsplit_once(':')?;
        number(line)?;
        file(path).then_some(path)?
    };
    let literal = path.replace('%', "%25").replace('#', "%23");
    Some(literal + &text[path.len()..])
}

#[cfg(test)]
mod tests {
    use super::place;
    use crate::links::reference;

    #[test]
    fn inline_code_opens_only_a_file_with_a_position() {
        let opened = |text: &str| {
            let found = reference(&place(text)?, "/work/app")?;
            Some((found.path, found.line, found.column))
        };
        let at = |path: &str, line, column| Some((path.to_owned(), Some(line), column));
        assert_eq!(opened("src/a.rs:12"), at("src/a.rs", 12, None));
        assert_eq!(opened("README.md:3:4"), at("README.md", 3, Some(4)));
        assert_eq!(opened("/work/app/a b.rs:7"), at("a b.rs", 7, None));
        // The text is literal: nothing in it is an escape or an anchor.
        assert_eq!(opened("docs/100%25.md:1"), at("docs/100%25.md", 1, None));
        assert_eq!(opened("docs/a#L2.md:5"), at("docs/a#L2.md", 5, None));
        for text in [
            "src/a.rs",
            "cargo:12",
            "a.rs:0",
            "a.rs:x:3",
            ".:1",
            " a.rs:1",
            "a.rs:1\n",
            "https://example.com/a.js:80",
            "//host/a.rs:1",
            "localhost:3000",
        ] {
            assert_eq!(place(text), None, "{text}");
        }
    }
}
