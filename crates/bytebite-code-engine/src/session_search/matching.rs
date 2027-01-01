//! The index and scorer see the same visible spelling. Map highlights back to
//! the original string only for the short excerpt or title sent to the client.
use bytebite_code_contracts::SearchRange;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use std::ops::Range;
use unicode_normalization::char::{decompose_canonical, is_combining_mark};

// A workspace thumbnail has no text node. Its temporary fallback cannot
// provide a stable Find target either. Remote and linked images show labels.
fn workspace_image(url: &str) -> bool {
    let url = url.trim_start();
    !url.is_empty()
        && !url.starts_with('#')
        && !matches!(url.as_bytes(), [b'/' | b'\\', b'/' | b'\\', ..])
        && !url.split_once(':').is_some_and(|(scheme, rest)| {
            // One letter before a separator is a Windows drive, as the chat reads it.
            fn slash(rest: &str) -> Option<&str> {
                rest.strip_prefix('/')
                    .or_else(|| rest.strip_prefix("%2f"))
                    .or_else(|| rest.strip_prefix("%2F"))
            }
            let drive = scheme.len() == 1
                && (rest.starts_with('\\')
                    || rest.starts_with("%5c")
                    || rest.starts_with("%5C")
                    || slash(rest).is_some_and(|tail| slash(tail).is_none()));
            !drive
                && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        })
}

pub(super) fn visible(markdown: &str) -> String {
    let text = raw(markdown, |_, _, _| {});
    let mut visible = String::with_capacity(text.len());
    collapsed(&text, |_, piece| visible.push_str(piece));
    visible
}

/// The text before whitespace collapses. `mark` learns where each piece of it
/// starts here, its text and the source it came from.
pub(super) fn raw(markdown: &str, mut mark: impl FnMut(usize, &str, Range<usize>)) -> String {
    let mut text = String::new();
    let mut linked = false;
    let mut hidden_images = 0;
    for (event, span) in Parser::new_ext(
        markdown,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS,
    )
    .into_offset_iter()
    {
        match event {
            Event::Start(Tag::Image { dest_url, .. })
                if hidden_images > 0 || (!linked && workspace_image(&dest_url)) =>
            {
                text.push('\n');
                hidden_images += 1;
            }
            Event::End(TagEnd::Image) if hidden_images > 0 => hidden_images -= 1,
            _ if hidden_images > 0 => {}
            Event::Start(Tag::Link { .. }) => linked = true,
            Event::End(TagEnd::Link) => linked = false,
            Event::Start(Tag::Item) => text.push('\n'),
            Event::Text(s) | Event::Code(s) => {
                mark(text.len(), &s, span);
                text.push_str(&s);
            }
            Event::SoftBreak => text.push(' '),
            Event::HardBreak | Event::Rule => text.push('\n'),
            Event::End(
                TagEnd::Paragraph
                | TagEnd::Heading(_)
                | TagEnd::Item
                | TagEnd::CodeBlock
                | TagEnd::TableCell,
            ) => text.push('\n'),
            _ => {}
        }
    }
    text
}

/// The pieces of the visible text, each with its place in the raw one.
pub(super) fn collapsed<'a>(text: &'a str, mut emit: impl FnMut(usize, &'a str)) {
    let mut started = false;
    for line in text.lines() {
        for (index, word) in line.split_whitespace().enumerate() {
            let at = word.as_ptr() as usize - text.as_ptr() as usize;
            if started {
                emit(at, if index == 0 { "\n" } else { " " });
            }
            emit(at, word);
            started = true;
        }
    }
}

fn fold_char(c: char, mut emit: impl FnMut(char)) {
    match c {
        '‘' | '’' => emit('\''),
        'ς' => emit('σ'),
        '\0' => emit(' '),
        c if c.is_ascii() => emit(c.to_ascii_lowercase()),
        c if is_combining_mark(c) => {}
        c if c.is_alphabetic() && (c as u32) < 0x2000 => {
            for lower in c.to_lowercase() {
                decompose_canonical(lower, |d| {
                    if !is_combining_mark(d) {
                        emit(d)
                    }
                });
            }
        }
        _ => c.to_lowercase().for_each(emit),
    }
}

pub(super) fn fold(text: &str) -> String {
    if text.is_ascii() && !text.contains('\0') {
        return text.to_ascii_lowercase();
    }
    let mut folded = String::with_capacity(text.len());
    for c in text.chars() {
        fold_char(c, |d| folded.push(d));
    }
    folded
}

/// Convert a folded byte boundary to the start of the corresponding original
/// scalar. Combining marks at the end of a highlighted word stay with it.
fn original_offset(text: &str, offset: usize) -> usize {
    if text.is_ascii() {
        return offset;
    }
    let mut at = 0;
    for (i, c) in text.char_indices() {
        fold_char(c, |d| at += d.len_utf8());
        if at > offset {
            return i;
        }
    }
    text.len()
}

fn cjk(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' |
        '\u{ac00}'..='\u{d7af}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{323af}')
}

struct Word {
    text: String,
    len: usize,
    cjk: bool,
}

impl Word {
    fn searchable(&self) -> bool {
        self.len >= 3 || (self.len == 2 && self.cjk)
    }

    fn occurrences<'a>(&'a self, text: &'a str) -> impl Iterator<Item = (usize, u8)> + 'a {
        text.match_indices(&self.text)
            .filter_map(move |(at, term)| {
                let start = self.cjk
                    || !term.starts_with(char::is_alphanumeric)
                    || !text[..at].ends_with(char::is_alphanumeric);
                let end = !text[at + term.len()..].starts_with(char::is_alphanumeric);
                if start {
                    Some((at, if end { 100 } else { 80 }))
                } else if self.len >= 4 {
                    Some((at, 30))
                } else {
                    None
                }
            })
    }
}

pub(super) struct Terms {
    phrase: String,
    words: Vec<Word>,
}

pub(super) struct Hit {
    pub quality: u8,
    at: usize,
    length: usize,
}

impl Terms {
    pub fn new(query: &str) -> Self {
        let phrase = fold(query.trim_matches(['"', '\'', '`', '“', '”', '‘', '’']))
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let words = phrase
            .split_whitespace()
            .map(|word| Word {
                len: word.chars().count(),
                cjk: word.chars().any(cjk),
                text: word.into(),
            })
            .collect();
        Self { phrase, words }
    }

    pub fn searches_messages(&self) -> bool {
        self.words.iter().any(Word::searchable)
    }

    pub fn trigrams(&self) -> String {
        // A literal phrase per term. Quotes and FTS operators are user text.
        self.words
            .iter()
            .filter(|word| word.len >= 3)
            .map(|word| format!("\"{}\"", word.text.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(" AND ")
    }

    pub fn score(&self, text: &str, title: bool) -> Option<Hit> {
        if self.words.is_empty() {
            return None;
        }
        let mut longest = 0;
        let mut best = Hit {
            quality: 100,
            at: 0,
            length: 0,
        };
        let mut first = usize::MAX;
        let mut last = 0;
        for word in &self.words {
            let mut positions = word.occurrences(text);
            let (mut at, mut quality) = positions.next()?;
            for (next, weight) in positions {
                if quality == 100 {
                    break;
                }
                if weight > quality {
                    (at, quality) = (next, weight);
                }
            }
            if title || word.searchable() {
                best.quality = best.quality.min(quality);
                if word.len > longest {
                    longest = word.len;
                    best.at = at;
                    best.length = word.text.len();
                }
            }
            first = first.min(at);
            last = last.max(at + word.text.len());
        }
        if title && text == self.phrase {
            best.quality = 160;
        } else if self.words.len() > 1 {
            if let Some((at, _)) = text.match_indices(&self.phrase).find(|(at, phrase)| {
                !text[..*at].ends_with(char::is_alphanumeric)
                    && !text[*at + phrase.len()..].starts_with(char::is_alphanumeric)
            }) {
                best.at = at;
                best.length = self.phrase.len();
                best.quality += 25;
            } else if text[first..last].chars().take(61).count() <= 60 {
                best.quality += 10;
            }
        }
        Some(best)
    }

    pub fn highlights(&self, text: &str, title: bool) -> Vec<SearchRange> {
        let folded = fold(text);
        let mut spans: Vec<Range<usize>> = self
            .words
            .iter()
            .filter(|w| title || w.searchable())
            .flat_map(|word| {
                word.occurrences(&folded)
                    .map(|(i, _)| i..i + word.text.len())
            })
            .collect();
        spans.sort_unstable_by_key(|r| r.start);
        let mut ranges: Vec<SearchRange> = Vec::new();
        let units = |n| text[..original_offset(text, n)].encode_utf16().count() as u32;
        for span in spans {
            let start = units(span.start);
            let end = units(span.end);
            if let Some(previous) = ranges.last_mut()
                && start <= previous.end
            {
                previous.end = previous.end.max(end);
            } else {
                ranges.push(SearchRange { start, end });
            }
        }
        ranges
    }
}

impl Hit {
    pub fn excerpt(&self, text: &str) -> (String, String) {
        let at = original_offset(text, self.at);
        let end = original_offset(text, self.at + self.length);
        let literal = &text[at..end];
        let start = text[..at]
            .char_indices()
            .rev()
            .nth(23)
            .map_or(0, |(i, _)| i);
        let mut snippet = String::new();
        if start != 0 {
            snippet.push('…');
        }
        let room = 240 - usize::from(start != 0);
        let mut chars = text[start..].chars();
        snippet.extend(chars.by_ref().take(room));
        if chars.next().is_some() {
            snippet.pop();
            snippet.push('…');
        }
        (snippet.replace('\n', " "), literal.into())
    }
}
