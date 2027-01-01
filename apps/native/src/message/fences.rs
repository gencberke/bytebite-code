//! Keep visual replies in the original Markdown tree so nested blocks retain
//! their list numbering, quote styling and surrounding source positions.
use super::{
    Mode, figure,
    illustration::{self, Preview},
    markdown, markdown_extensions, visual,
};
use crate::theme::Palette;
use gpui::{FontWeight, Role, SharedString, div, prelude::*, px};
use gpui_base::text::{MarkdownExtensions, MarkdownNode, markdown_ast::Node};
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::{ops::Range, sync::OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Visual,
    Diagram,
    Formula,
}

impl Kind {
    fn identify(code: &str) -> Option<Self> {
        match code.trim().to_ascii_lowercase().as_str() {
            "visual" => Some(Self::Visual),
            "mermaid" => Some(Self::Diagram),
            "math" | "latex" => Some(Self::Formula),
            _ => None,
        }
    }

    pub fn limit(self) -> usize {
        match self {
            Self::Visual => 16_384,
            Self::Diagram => 12_000,
            Self::Formula => 4096,
        }
    }
}

struct Fence {
    kind: Kind,
    span: Range<usize>,
    source: String,
}

pub(super) fn extensions(id: &str, text: SharedString, palette: Palette) -> MarkdownExtensions {
    let id = id.to_owned();
    let eligible = OnceLock::new();
    markdown_extensions()
        .block_parser(move |node, context| {
            let Node::Code(code) = node else {
                return None;
            };
            let kind = Kind::identify(code.lang.as_deref()?)?;
            if code.meta.is_some() {
                return None;
            }
            let raw = context.node_source(node)?;
            let indent = raw.len() - raw.trim_start_matches([' ', '\t']).len();
            let start = context.offset() + node.position()?.start.offset + indent;
            // The AST also accepts unterminated fences. Require a real closing
            // delimiter and share the per-reply budget across all containers.
            let fence = eligible
                .get_or_init(|| visuals(&text))
                .iter()
                .find(|f| f.span.start == start && f.kind == kind)?;
            Some(
                MarkdownNode::new("reply-visual", (start, kind))
                    .text(fence.source.clone())
                    .markdown(raw.to_owned()),
            )
        })
        .block_renderer("reply-visual", move |node, window, cx| {
            let &(start, kind) = node.data::<(usize, Kind)>().expect("reply visual");
            let key = format!("{id}-visual-{start}");
            let source = node.as_text();
            let language = node
                .as_markdown()
                .trim_start()
                .lines()
                .next()
                .unwrap_or_default();
            let language = language.trim_start_matches(['~', '`', ' ']).trim();
            let unavailable = match kind {
                Kind::Visual => {
                    if let Some(element) = visual::render(&key, source, palette, window, cx) {
                        return element;
                    }
                    false
                }
                Kind::Diagram | Kind::Formula => {
                    match illustration::render(&key, kind, language, source, palette, window, cx) {
                        Preview::Ready(element) => return element,
                        Preview::Pending => false,
                        Preview::Unavailable => true,
                    }
                }
            };
            // Keep the status outside the literal so Copy always returns the source.
            let literal = literal_code(language, source);
            let code = markdown(
                &key,
                (&literal).into(),
                Mode::Plain,
                palette,
                Default::default(),
                window,
                cx,
            );
            if !unavailable {
                return code;
            }
            let notice = "Preview unavailable";
            // It follows the language in the header of the block.
            let header = figure::heading(palette)
                .absolute()
                .top_0()
                .left_0()
                .gap(px(8.))
                .child(div().opacity(0.).child(language.to_owned()))
                .child(
                    div()
                        .id(format!("{key}-unavailable"))
                        .role(Role::Status)
                        .aria_label(notice)
                        .font_weight(FontWeight::NORMAL)
                        .child(notice),
                );
            div()
                .relative()
                .w_full()
                .min_w_0()
                .child(code)
                .child(header)
                .into_any_element()
        })
}

fn literal_code(language: &str, source: &str) -> String {
    let longest = source
        .lines()
        .map(|line| line.trim_start().bytes().take_while(|b| *b == b'~').count())
        .max()
        .unwrap_or_default();
    let marker = "~".repeat((longest + 1).max(3));
    format!("{marker}{language}\n{source}\n{marker}")
}

fn visuals(text: &str) -> Vec<Fence> {
    let mut fence: Option<Fence> = None;
    let mut content_end = 0;
    let mut found = Vec::new();
    let options = Options::ENABLE_GFM | Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    for (event, span) in Parser::new_ext(text, options).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(language))) => {
                content_end = span.start;
                fence = Kind::identify(&language).map(|kind| Fence {
                    kind,
                    span,
                    source: String::new(),
                });
            }
            Event::End(TagEnd::CodeBlock) => {
                let Some(mut f) = fence.take() else {
                    continue;
                };
                // Container prefixes belong to Markdown, not to the code.
                // An indented marker that is part of the body is not a closer.
                let tail = &text[content_end..f.span.end];
                if !tail.trim_end().ends_with(['~', '`']) {
                    continue;
                }
                if f.source.ends_with('\n') {
                    f.source.pop();
                }
                if f.source.encode_utf16().count() <= f.kind.limit() {
                    found.push(f);
                }
                if found.len() == 16 {
                    break;
                }
            }
            Event::Text(value) => {
                if let Some(current) = &mut fence {
                    content_end = span.end;
                    if current.source.len() + value.len() > 3 * current.kind.limit() + 1 {
                        fence = None;
                    } else {
                        current.source.push_str(&value);
                    }
                }
            }
            _ => {}
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{Kind, visuals};

    #[test]
    fn mixed_fences_keep_source_positions_and_do_not_consume_prose() {
        let body =
            "$x$\n\n~~~Math\nx^2\n~~~\n\n~~~mermaid\ngraph LR\nA --> B\n~~~\n\n~~~latex\nx\n~~~";
        let rows = visuals(body);
        assert_eq!(
            rows.iter().map(|f| f.kind).collect::<Vec<_>>(),
            [Kind::Formula, Kind::Diagram, Kind::Formula]
        );
        assert_eq!(rows[0].source, "x^2");
        assert_eq!(rows[1].source, "graph LR\nA --> B");
        assert!(visuals(&format!("~~~math\n{}\n~~~", "x".repeat(4097))).is_empty());
        assert!(visuals("~~~latex\nx").is_empty());
    }

    #[test]
    fn only_complete_visual_fences_are_enhanced() {
        let text = "Before\n\n~~~visual\n<p>Safe</p>\n~~~\n\nAfter";
        let all = visuals(text);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].source, "<p>Safe</p>");
        assert_eq!(text[..all[0].span.start].trim(), "Before");
        assert_eq!(text[all[0].span.end..].trim(), "After");
        for source in [
            "~~~visual\nplain",
            "~~~html\nvisual\n~~~",
            "> ~~~visual\n> body\n>     ~~~",
            "~~~~markdown\n~~~visual\ntext\n~~~\n~~~~",
        ] {
            assert!(visuals(source).is_empty());
        }
    }

    #[test]
    fn nested_fences_keep_only_their_body_and_share_the_reply_budget() {
        let source = "> 1. ~~~mermaid\n>    graph LR\n>    A --> B\n>    ~~~\n\n- ~~~math\n  x\n  ~~~\n\n> ~~~visual\n> <p>Safe</p>\n> ~~~\n\n";
        let rows = visuals(source);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].source, "graph LR\nA --> B");
        assert_eq!(rows[1].source, "x");
        assert_eq!(rows[2].source, "<p>Safe</p>");
        assert_eq!(visuals(&source.repeat(6)).len(), 16);
    }
}
