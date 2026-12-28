//! Only completed top-level assistant fences can be enhanced. Keep the exact
//! Markdown on either side so an invalid fragment remains readable as code.
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::ops::Range;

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

pub(super) struct Fence {
    pub kind: Kind,
    pub span: Range<usize>,
    pub source: String,
}

pub(super) fn visuals(text: &str) -> Vec<Fence> {
    if !text.contains(['~', '`']) {
        return Vec::new();
    }
    let mut depth = 0;
    let mut fence: Option<Fence> = None;
    let mut found = Vec::new();
    let options = Options::ENABLE_GFM | Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    for (event, span) in Parser::new_ext(text, options).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                if depth == 0
                    && let Tag::CodeBlock(CodeBlockKind::Fenced(language)) = tag
                    && let Some(kind) = Kind::identify(&language)
                    && closed(&text[span.clone()])
                {
                    fence = Some(Fence {
                        kind,
                        span,
                        source: String::new(),
                    });
                }
                depth += 1;
            }
            Event::End(tag) => {
                depth -= 1;
                if depth == 0
                    && tag == TagEnd::CodeBlock
                    && let Some(mut f) = fence.take()
                {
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
            }
            Event::Text(value) if fence.is_some() => {
                if let Some(current) = &mut fence {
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

fn closed(raw: &str) -> bool {
    let Some((head, body)) = raw.trim_end().split_once('\n') else {
        return false;
    };
    let head = head.trim_start();
    let Some(mark) = head.chars().next() else {
        return false;
    };
    let count = head.chars().take_while(|&c| c == mark).count();
    let closing = body.rsplit('\n').next().unwrap_or_default().trim();
    count >= 3 && closing.len() >= count && closing.chars().all(|c| c == mark)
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
    fn only_complete_top_level_visual_fences_are_enhanced() {
        let text = "Before\n\n~~~visual\n<p>Safe</p>\n~~~\n\nAfter";
        let all = visuals(text);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].source, "<p>Safe</p>");
        assert_eq!(text[..all[0].span.start].trim(), "Before");
        assert_eq!(text[all[0].span.end..].trim(), "After");
        for source in [
            "~~~visual\nplain",
            "~~~html\nvisual\n~~~",
            "> ~~~visual\n> body\n> ~~~",
            "~~~~markdown\n~~~visual\ntext\n~~~\n~~~~",
        ] {
            assert!(visuals(source).is_empty());
        }
    }
}
