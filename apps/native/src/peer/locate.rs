//! Find returns a message and occurrence, not a byte position. Locate the
//! displayed spelling in its versioned Markdown, retaining only a short
//! overlap between the host's 64 KiB text pages.
use super::{HistoryTextChunk, HistoryTextWindow, Peer, Remote};
use crate::remote::SearchHit;
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::ops::Range;

const INVALID: &str = "The search result changed. Search again.";

const OVERLAP: usize = 4096;

#[derive(Default)]
struct SearchWindow {
    markdown: String,
    // Parser context only. Never include it in Around or a highlight.
    prefix: usize,
}

impl SearchWindow {
    fn raw(&self) -> &str {
        &self.markdown[self.prefix..]
    }

    fn push(&mut self, page: &str, query: &str) -> Option<Range<usize>> {
        self.markdown.push_str(page);
        let text = &self.markdown;
        let mut cut = text.ceil_char_boundary(text.len().saturating_sub(OVERLAP));
        let mut opening = None;
        if let Some(hit) = locate(text, query, |block| {
            if block.start < cut && cut < block.end {
                opening = Some(block.start);
            }
        }) {
            return Some(hit.start.checked_sub(self.prefix)?..hit.end.checked_sub(self.prefix)?);
        }
        if cut <= self.prefix {
            return None;
        }

        let mut prefix = String::new();
        if let Some(marker) = opening {
            // Keep a complete line when possible, especially a split closer.
            let line = |at: usize| text[..at].rfind(['\r', '\n']).map_or(0, |i| i + 1);
            let start = line(marker);
            let boundary = line(cut);
            if boundary >= self.prefix && cut - boundary <= OVERLAP {
                cut = boundary;
            }
            if cut > start {
                let ch = text.as_bytes()[marker];
                let width = text[marker..].bytes().take_while(|b| *b == ch).count();
                // Replay only the delimiter and indentation, never a language
                // label or the body. Bound even a pathological delimiter.
                if marker - start + width <= OVERLAP {
                    prefix.push_str(&text[start..marker + width]);
                    if boundary == start {
                        // The overlap begins inside a long info string.
                        prefix.push(' ');
                    } else {
                        prefix.push('\n');
                        if cut != boundary {
                            // The suffix of a long code line cannot be a closer.
                            prefix.push_str("    ");
                        }
                    }
                }
            }
        }
        self.markdown.replace_range(..cut, &prefix);
        self.prefix = prefix.len();
        None
    }
}

fn locate(
    markdown: &str,
    query: &str,
    mut fence: impl FnMut(Range<usize>),
) -> Option<Range<usize>> {
    if query.is_empty() {
        return None;
    }
    let mut visible = String::new();
    let mut spans = Vec::new();
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH;
    let mut depth = 0;
    for (event, source) in Parser::new_ext(markdown, options).into_offset_iter() {
        // Start offsets cover the entire fenced block. Nested containers
        // cannot be resumed by replaying a standalone fence.
        match &event {
            Event::Start(tag) => {
                if depth == 0 && matches!(tag, Tag::CodeBlock(CodeBlockKind::Fenced(_))) {
                    fence(source.clone());
                }
                depth += 1;
            }
            Event::End(_) => depth -= 1,
            _ => {}
        }
        match event {
            Event::Text(text) | Event::Code(text) => {
                let offset = markdown
                    .get(source.clone())?
                    .find(text.as_ref())
                    .map(|at| source.start + at);
                for (index, ch) in text.char_indices() {
                    let ch = if ch.is_whitespace() { ' ' } else { ch };
                    if ch == ' ' && visible.ends_with(' ') {
                        continue;
                    }
                    let span = if let Some(base) = offset {
                        (base + index)..(base + index + ch.len_utf8())
                    } else {
                        source.clone()
                    };
                    spans.extend(std::iter::repeat_n(span, ch.len_utf8()));
                    visible.push(ch);
                }
            }
            Event::SoftBreak
            | Event::HardBreak
            | Event::Rule
            | Event::End(
                TagEnd::Paragraph
                | TagEnd::Heading(_)
                | TagEnd::Item
                | TagEnd::CodeBlock
                | TagEnd::TableCell,
            ) => {
                if !visible.ends_with(' ') {
                    visible.push(' ');
                    spans.push(source);
                }
            }
            _ => {}
        }
    }
    let start = visible.find(query)?;
    Some(spans.get(start)?.start..spans.get(start + query.len() - 1)?.end)
}

fn offsets(chunk: &HistoryTextChunk) -> Option<Range<usize>> {
    let start = chunk.start_byte.parse::<usize>().ok()?;
    let end = chunk.end_byte.parse::<usize>().ok()?;
    let total = chunk.total_bytes.parse::<usize>().ok()?;
    (start < end && end <= total && end - start == chunk.text.len()).then_some(start..end)
}

pub(super) async fn message(
    remote: &Remote,
    peer: &Peer,
    epoch: &str,
    mut target: SearchHit,
) -> Result<(HistoryTextChunk, Range<usize>), String> {
    let query = target.confirm(remote, peer, epoch).await?;
    let hit = target.hit();
    let id = &hit.session_id;
    let mut window = HistoryTextWindow::Head;
    let mut expected = 0;
    let mut scan = SearchWindow::default();
    // Stop even if a broken host advertises an unbounded cursor chain.
    for _ in 0..128 {
        let mut page = remote.text(peer, id, hit.text_ref.clone(), window).await?;
        let bytes = offsets(&page).ok_or(INVALID)?;
        if page.epoch != epoch || bytes.start != expected {
            return Err(INVALID.into());
        }
        let base = bytes.start - scan.raw().len();
        if let Some(found) = scan.push(&page.text, &query) {
            let carry = scan.raw();
            let first = base + found.start;
            let end = base + found.end;
            // Around starts at the supplied offset. Keep a little context
            // while putting the match above the fold, even near a page edge.
            if first < bytes.start || first - bytes.start > 96 || end > bytes.end {
                let context = carry[..found.start]
                    .char_indices()
                    .rev()
                    .nth(47)
                    .map_or(0, |(i, _)| i);
                page = remote
                    .text(
                        peer,
                        id,
                        hit.text_ref.clone(),
                        HistoryTextWindow::Around {
                            byte_offset: (base + context).to_string(),
                        },
                    )
                    .await?;
            }
            let range = offsets(&page).ok_or(INVALID)?;
            if page.epoch != epoch || first < range.start || end > range.end || first >= end {
                return Err(INVALID.into());
            }
            let highlight = first - range.start..end - range.start;
            let Some(raw) = carry.get(found) else {
                return Err(INVALID.into());
            };
            if page.text.get(highlight.clone()) != Some(raw) {
                return Err(INVALID.into());
            }
            return Ok((page, highlight));
        }
        let Some(cursor) = page.after_cursor else {
            return Err(INVALID.into());
        };
        window = HistoryTextWindow::After { cursor };
        expected = bytes.end;
    }
    Err("The match is too far into this message to open automatically.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maps_visible_spelling_to_source_bytes_across_markup_and_non_ascii_text() {
        let text = "🦀 [a](https://example.org/target) then **İstanbul**   target";
        let range = paged(text, "İstanbul target").unwrap();
        assert_eq!(&text[range], "İstanbul**   target");
        assert_eq!(
            paged(text, "target").unwrap().start,
            text.rfind("target").unwrap()
        );
        assert!(paged(text, "example.org").is_none());
    }

    fn paged(text: &str, query: &str) -> Option<Range<usize>> {
        let mut scan = SearchWindow::default();
        let mut offset = 0;
        while offset < text.len() {
            let end = text.floor_char_boundary(text.len().min(offset + 64 * 1024));
            let base = offset - scan.raw().len();
            if let Some(hit) = scan.push(&text[offset..end], query) {
                return Some(base + hit.start..base + hit.end);
            }
            offset = end;
        }
        None
    }

    #[test]
    fn literal_code_match_crosses_a_page_after_the_opener_has_scrolled_out() {
        for fence in ["~~~~", "````"] {
            let mut text = format!("{fence}md\n");
            // The first retained suffix starts on an apparent closer in
            // the middle of a long line. A shorter marker follows it.
            text.push_str(&"x".repeat(65536 - OVERLAP - text.len()));
            text.push_str(&format!("{fence}\n{}\n", &fence[..3]));
            text.push_str(&"y".repeat(2 * 65536 - text.len() - 4));
            text.push('\n');
            let start = text.len();
            let query = "**café**";
            text.push_str(query);
            text.push_str(&format!("\n{fence}\n"));
            assert_eq!(paged(&text, query), Some(start..start + query.len()));
        }
    }

    #[test]
    fn a_real_closer_restores_prose_and_hides_the_link_destination() {
        let mut text = String::from("~~~md\n");
        text.push_str(&"row\n".repeat(17000));
        text.push_str("~~~\n[link](https://example.org/needle) then **needle**");
        let start = text.rfind("needle").unwrap();
        assert_eq!(paged(&text, "needle"), Some(start..start + 6));
    }
}
