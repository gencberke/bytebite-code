//! Find returns a message and occurrence, not a byte position. Locate the
//! displayed spelling in its versioned Markdown, retaining only a short
//! overlap between the host's 64 KiB text pages.
use super::{Call, HistoryTextChunk, HistoryTextWindow, Peer, Remote, Reply};
use bytebite_code_contracts::{SessionFindPosition, SessionFindQuery, SessionMessageMatch};
use pulldown_cmark::{Event, Options, Parser, TagEnd};
use std::ops::Range;

const INVALID: &str = "The search result changed. Search again.";

fn locate(markdown: &str, query: &str) -> Option<Range<usize>> {
    if query.is_empty() {
        return None;
    }
    let mut visible = String::new();
    let mut spans = Vec::new();
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH;
    for (event, source) in Parser::new_ext(markdown, options).into_offset_iter() {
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
    hit: SessionMessageMatch,
) -> Result<(HistoryTextChunk, Range<usize>), String> {
    let id = &hit.session_id;
    let query = hit
        .find_query
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if query.is_empty() || query.chars().count() > 200 {
        return Err(INVALID.into());
    }
    let start = SessionFindPosition {
        item_id: hit.message_id.clone(),
        occurrence: 0,
    };
    let Reply::Find { results } = remote
        .peer_request(
            peer,
            Call::Find {
                query: SessionFindQuery {
                    session_id: id.clone(),
                    query: query.clone(),
                    start: Some(start.clone()),
                    expected_text: Some(hit.text_ref.clone()),
                    offset: 0,
                },
            },
        )
        .await?
    else {
        return Err(INVALID.into());
    };
    if results.epoch != epoch
        || results.query != query
        || results.session_id != *id
        || results.target.is_none_or(|target| {
            target.turn_id != hit.turn_id
                || target.text_ref != hit.text_ref
                || target.position != start
        })
    {
        return Err(INVALID.into());
    }
    let mut window = HistoryTextWindow::Head;
    let mut expected = 0;
    let mut carry = String::new();
    // Stop even if a broken host advertises an unbounded cursor chain.
    for _ in 0..128 {
        let mut page = remote.text(peer, id, hit.text_ref.clone(), window).await?;
        let bytes = offsets(&page).ok_or(INVALID)?;
        if page.epoch != epoch || bytes.start != expected {
            return Err(INVALID.into());
        }
        let base = bytes.start - carry.len();
        carry.push_str(&page.text);
        if let Some(found) = locate(&carry, &query) {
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
                        hit.text_ref,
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
        let keep = carry.ceil_char_boundary(carry.len().saturating_sub(4096));
        carry.drain(..keep);
    }
    Err("The match is too far into this message to open automatically.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maps_visible_spelling_to_source_bytes_across_markup_and_non_ascii_text() {
        let text = "🦀 [a](https://example.org/target) then **İstanbul**   target";
        let range = locate(text, "İstanbul target").unwrap();
        assert_eq!(&text[range], "İstanbul**   target");
        assert_eq!(
            locate(text, "target").unwrap().start,
            text.rfind("target").unwrap()
        );
        assert!(locate(text, "example.org").is_none());
    }
}
