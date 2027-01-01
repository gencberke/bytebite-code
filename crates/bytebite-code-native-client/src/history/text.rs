use super::{History, encoded};
use crate::workspace_access::LocalWorkspace;
use bytebite_code_contracts::{
    ContentField, HistoryItem, HistoryReadError, HistoryReadErrorCode, HistoryTextChunk,
    HistoryTextValue, ItemKind, TurnOverview,
};

pub(super) const OPEN_BUDGET: usize = 512 * 1024;
const MESSAGE_LIMIT: usize = 2 * 1024 * 1024;

pub(super) fn read(
    workspace: &LocalWorkspace,
    epoch: &str,
    session: &str,
    value: &HistoryTextValue,
    cancelled: impl Fn() -> bool,
) -> Result<HistoryTextValue, HistoryReadError> {
    let preview = read_span(epoch, session, value, None, MESSAGE_LIMIT, |start| {
        chunk(workspace, session, value, start, &cancelled)
    })?;
    Ok(HistoryTextValue {
        preview,
        complete: true,
        ..value.clone()
    })
}

const TOOL_PAGE: usize = 16 * 1024;

fn unavailable(session: &str, value: &HistoryTextValue) -> HistoryReadError {
    HistoryReadError {
        code: HistoryReadErrorCode::ReadUnavailable,
        message: "History text is too large or no longer matches its preview.".into(),
        session_id: session.into(),
        entity_id: Some(value.text_ref.id.clone()),
    }
}

fn chunk(
    workspace: &LocalWorkspace,
    session: &str,
    value: &HistoryTextValue,
    start: usize,
    cancelled: &impl Fn() -> bool,
) -> Result<HistoryTextChunk, HistoryReadError> {
    if cancelled() {
        return Err(unavailable(session, value));
    }
    workspace.read_history_text(session, value.text_ref.clone(), start)
}

// Page boundaries are absolute byte offsets rounded down to UTF-8 boundaries.
// The engine rounds a starting offset up. Request three bytes of overlap so
// the first complete scalar at or before the desired boundary is available.
fn read_span(
    epoch: &str,
    session: &str,
    value: &HistoryTextValue,
    page: Option<usize>,
    full_limit: usize,
    mut fetch: impl FnMut(usize) -> Result<HistoryTextChunk, HistoryReadError>,
) -> Result<String, HistoryReadError> {
    let invalid = || unavailable(session, value);
    let total: usize = value.byte_length.parse().map_err(|_| invalid())?;
    if total < value.preview.len() || (page.is_none() && total > full_limit) {
        return Err(invalid());
    }
    let (from, to) = if let Some(index) = page {
        let from = index
            .checked_mul(TOOL_PAGE)
            .filter(|&n| n < total)
            .ok_or_else(invalid)?;
        (from, from.saturating_add(TOOL_PAGE).min(total))
    } else {
        (0, total)
    };
    // Grow with validated chunks. An explicit copy may exceed the display
    // budget and an untrusted byte count must never size the allocation.
    let mut text = String::new();
    let mut offset = from.saturating_sub(3);
    while offset < to {
        let part = fetch(offset)?;
        let start = part.start_byte.parse::<usize>().map_err(|_| invalid())?;
        let end = start.checked_add(part.text.len()).ok_or_else(invalid)?;
        if part.epoch != epoch
            || part.session_id != session
            || part.text_ref != value.text_ref
            || part.total_bytes != value.byte_length
            || part.end_byte != end.to_string()
            || start < offset
            || start > offset.max(from)
            || end <= offset.max(from)
            || end > total
        {
            return Err(invalid());
        }
        let floor = |at: usize| {
            let mut n = at.saturating_sub(start);
            while !part.text.is_char_boundary(n) {
                n -= 1;
            }
            n
        };
        let fragment = &part.text[floor(from)..floor(to.min(end))];
        text.try_reserve(fragment.len()).map_err(|_| invalid())?;
        text.push_str(fragment);
        offset = end;
    }
    if from == 0 && !text.starts_with(&value.preview) {
        return Err(invalid());
    }
    Ok(text)
}

impl History {
    /// A disclosure must not feed a larger document to Markdown than we
    /// allow the entire initial conversation to load at once.
    pub fn needs_message_pages(value: &HistoryTextValue) -> bool {
        value
            .byte_length
            .parse::<usize>()
            .is_ok_and(|n| n > OPEN_BUDGET)
    }

    pub fn exceeds_read_limit(value: &HistoryTextValue) -> bool {
        value
            .byte_length
            .parse::<usize>()
            .is_ok_and(|n| n > MESSAGE_LIMIT)
    }

    pub fn text_pages(value: &HistoryTextValue) -> Option<usize> {
        let bytes = value.byte_length.parse::<usize>().ok()?;
        (bytes > 0).then(|| bytes.div_ceil(TOOL_PAGE))
    }

    /// Inline output and persisted pages use the same raw UTF-8 offsets.
    /// A growing line cannot move the reader when it crosses the size limit.
    pub fn inline_output(text: &str, index: usize) -> &str {
        let start = index.saturating_mul(TOOL_PAGE);
        &text[text.floor_char_boundary(start)
            ..text.floor_char_boundary(start.saturating_add(TOOL_PAGE))]
    }

    pub fn tool_pages(value: &HistoryTextValue) -> Option<usize> {
        let bytes = value.byte_length.parse::<usize>().ok()?;
        (!value.complete && bytes > 64 * 1024).then(|| bytes.div_ceil(TOOL_PAGE))
    }

    /// The page that shows one Find occurrence, and its bytes in that page.
    pub fn find_page(
        workspace: &LocalWorkspace,
        session: &str,
        item: &str,
        value: &HistoryTextValue,
        query: &str,
        occurrence: u32,
    ) -> Result<Option<(usize, std::ops::Range<usize>)>, String> {
        let text = &value.text_ref;
        workspace.find_page(session, item, text, query, occurrence, TOOL_PAGE)
    }

    /// A page ending exactly at the current byte length is already stable.
    pub fn full_tool_page(value: &HistoryTextValue, index: usize) -> bool {
        value
            .byte_length
            .parse::<usize>()
            .is_ok_and(|bytes| index < bytes / TOOL_PAGE)
    }

    /// Include the skill line in the same allowance as the full message.
    pub fn check_clipboard_bytes(bytes: usize) -> Result<(), String> {
        if bytes > super::BYTE_LIMIT {
            return Err("Text exceeds the 16 MiB clipboard limit.".into());
        }
        Ok(())
    }

    /// Only explicit clipboard requests assemble a whole large field. The
    /// returned text never enters the resident history or the layout cache.
    pub fn read_tool_text(
        workspace: &LocalWorkspace,
        epoch: &str,
        session: &str,
        value: &HistoryTextValue,
        page: Option<usize>,
        cancelled: impl Fn() -> bool,
    ) -> Result<String, String> {
        if page.is_none()
            && let Ok(bytes) = value.byte_length.parse()
        {
            Self::check_clipboard_bytes(bytes)?;
        }
        read_span(epoch, session, value, page, super::BYTE_LIMIT, |start| {
            chunk(workspace, session, value, start, &cancelled)
        })
        .map_err(|e| e.message)
    }
}

fn open(
    workspace: &LocalWorkspace,
    epoch: &str,
    item: &mut HistoryItem,
    budget: &mut usize,
) -> Result<(), String> {
    // A message that was sent while a Turn worked is saved as a notice.
    let message = match item.kind {
        ItemKind::AssistantMessage | ItemKind::UserMessage => true,
        ItemKind::Notice => item.text.preview.starts_with("Steering "),
        _ => false,
    };
    let value = &mut item.text;
    if !value.complete
        && message
        && let Ok(len) = value.byte_length.parse::<usize>()
        && len <= *budget
    {
        *budget -= len;
        match read(workspace, epoch, &item.session_id, value, || false) {
            Ok(full) => *value = full,
            // Buffered live events supply the replacement descriptor.
            Err(err) if err.code == HistoryReadErrorCode::StaleContent => (),
            Err(err) => return Err(err.message),
        }
    }
    Ok(())
}

pub(super) fn open_items(
    workspace: &LocalWorkspace,
    epoch: &str,
    items: &mut [HistoryItem],
    budget: &mut usize,
) -> Result<(), String> {
    for item in items.iter_mut().rev() {
        open(workspace, epoch, item, budget)?;
    }
    Ok(())
}

pub(super) fn open_messages(
    workspace: &LocalWorkspace,
    epoch: &str,
    turn: &mut TurnOverview,
    items: &mut [HistoryItem],
    budget: &mut usize,
) -> Result<(), String> {
    for header in [&mut turn.final_assistant_message, &mut turn.user_message]
        .into_iter()
        .flatten()
    {
        open(workspace, epoch, header, budget)?;
        if let Some(item) = items.iter_mut().find(|i| i.id == header.id) {
            preserve(&mut item.text, &header.text);
        }
    }
    open_items(workspace, epoch, items, budget)
}

pub(super) fn preserve(next: &mut HistoryTextValue, old: &HistoryTextValue) {
    if !next.complete
        && old.complete
        && next.text_ref == old.text_ref
        && next.byte_length == old.byte_length
        && old.preview.starts_with(&next.preview)
    {
        next.preview.clone_from(&old.preview);
        next.complete = true;
    }
}

// Report the encoded bytes displaced and added, and whether a complete text
// only got longer. For a growing complete body, only the metadata, trimmed
// prefix and new fragment can change the budget. Anything else replaces the
// previous value outright.
pub(super) fn append(
    old: &mut HistoryTextValue,
    previous: &str,
    value: &HistoryTextValue,
    fragment: &str,
    trim: usize,
    field: ContentField,
) -> (usize, usize, bool) {
    if old.complete
        && (field != ContentField::Output || History::tool_pages(value).is_none())
        && old.text_ref.id == value.text_ref.id
        && old.text_ref.revision == previous
        && old.byte_length == old.preview.len().to_string()
        && let Some(end) = (old.preview.len() + fragment.len()).checked_sub(trim)
        // Keep a growing reply subject to the same layout budget as a
        // restored one. The durable field remains readable in full by page.
        && end <= OPEN_BUDGET
        && value.byte_length == end.to_string()
        && (!value.complete || value.preview.len() == end)
    {
        let original = old.preview.len();
        old.preview.push_str(fragment);
        if old.preview.is_char_boundary(trim) && old.preview[trim..].starts_with(&value.preview) {
            // The same envelope cancels out, including JSON string delimiters.
            let removed = encoded(&(&old.text_ref, &old.byte_length, &old.preview[..trim]));
            let added = encoded(&(&value.text_ref, &value.byte_length, fragment));
            old.preview.drain(..trim);
            old.text_ref.clone_from(&value.text_ref);
            old.byte_length.clone_from(&value.byte_length);
            return (removed, added, trim == 0);
        }
        old.preview.truncate(original);
    }
    let removed = encoded(old);
    let grew = old.complete
        && value.complete
        && old.text_ref.id == value.text_ref.id
        && value.preview.starts_with(&old.preview);
    *old = value.clone();
    (removed, encoded(value), grew)
}

/// Only an explicitly requested, verified original may bypass the
/// presentation and clipboard budgets. Keep normal disclosures paged.
pub(crate) fn copy_delivery_text(
    workspace: &LocalWorkspace,
    epoch: &str,
    session: &str,
    value: &HistoryTextValue,
    cancelled: &impl Fn() -> bool,
) -> Result<String, String> {
    const UNREADABLE: &str = "The original message could not be read in full.";
    let total: usize = value.byte_length.parse().map_err(|_| UNREADABLE)?;
    if value.complete {
        return (value.preview.len() == total)
            .then(|| value.preview.clone())
            .ok_or_else(|| UNREADABLE.to_owned());
    }
    read_span(epoch, session, value, None, isize::MAX as usize, |start| {
        chunk(workspace, session, value, start, cancelled)
    })
    .map_err(|e| e.message)
}

impl History {
    pub fn expand(
        workspace: &LocalWorkspace,
        epoch: &str,
        session_id: &str,
        value: &HistoryTextValue,
    ) -> Result<HistoryTextValue, String> {
        Self::expand_cancellable(workspace, epoch, session_id, value, || false)
    }

    pub fn expand_cancellable(
        workspace: &LocalWorkspace,
        epoch: &str,
        session_id: &str,
        value: &HistoryTextValue,
        cancelled: impl Fn() -> bool,
    ) -> Result<HistoryTextValue, String> {
        read(workspace, epoch, session_id, value, cancelled).map_err(|e| e.message)
    }

    /// Accept a completed read only while the exact field revision is mounted.
    pub fn install_text(&mut self, full: &HistoryTextValue) -> Result<(), String> {
        const STALE: &str = "This message changed while loading. Try again.";
        if !full.complete || full.preview.len().to_string() != full.byte_length {
            return Err(STALE.into());
        }
        // A message can be mounted in both the Turn header and the Item
        // collection. Count only exact matches before reserving their growth.
        let size = encoded(full);
        if self.bytes + 2 * size > super::BYTE_LIMIT {
            self.recount();
        }
        let headers = self.turns.iter_mut().flat_map(|turn| {
            [
                &mut turn.user_message,
                &mut turn.final_assistant_message,
                &mut turn.opening_notice,
            ]
            .into_iter()
            .flatten()
            .map(|item| &mut item.text)
        });
        let fields = self.items.values_mut().flatten().flat_map(|item| {
            std::iter::once(&mut item.text).chain(
                item.work
                    .iter_mut()
                    .flat_map(|work| [&mut work.title, &mut work.output]),
            )
        });
        let fields: Vec<_> = headers
            .chain(fields)
            .filter(|value| {
                !value.complete
                    && value.text_ref == full.text_ref
                    && value.byte_length == full.byte_length
                    && full.preview.starts_with(&value.preview)
            })
            .collect();
        if fields.is_empty() {
            return Err(STALE.into());
        }
        let growth = fields
            .iter()
            .map(|field| size.saturating_sub(encoded(field)))
            .sum::<usize>();
        if self.bytes + growth > super::BYTE_LIMIT {
            return Err(
                "History size limit reached. Reopen the session to load this message.".into(),
            );
        }
        for field in fields {
            preserve(field, full);
        }
        self.bytes += growth;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::HistoryTextRef;

    fn descriptor(text: &str) -> HistoryTextValue {
        HistoryTextValue {
            preview: text.chars().take(40).collect(),
            complete: false,
            byte_length: text.len().to_string(),
            text_ref: HistoryTextRef {
                id: "output".into(),
                revision: "saved".into(),
            },
        }
    }

    fn part(value: &HistoryTextValue, text: &str, offset: usize) -> HistoryTextChunk {
        let mut start = offset;
        let mut end = (offset + 64 * 1024).min(text.len());
        while !text.is_char_boundary(start) {
            start += 1;
        }
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        HistoryTextChunk {
            epoch: "epoch".into(),
            sequence: 1,
            session_id: "session".into(),
            text_ref: value.text_ref.clone(),
            start_byte: start.to_string(),
            end_byte: end.to_string(),
            total_bytes: text.len().to_string(),
            text: text[start..end].to_owned(),
            before_cursor: None,
            after_cursor: None,
            has_earlier: start > 0,
            has_later: end < text.len(),
        }
    }

    #[test]
    fn a_short_text_grows_in_place_and_keeps_its_exact_size() {
        let whole = |text: &str, revision: usize| HistoryTextValue {
            preview: text.into(),
            complete: true,
            byte_length: text.len().to_string(),
            text_ref: HistoryTextRef {
                id: "reply".into(),
                revision: revision.to_string(),
            },
        };
        let mut old = whole("A \"reply\"", 9);
        old.preview.reserve(512);
        let (held, mut bytes) = (old.preview.as_ptr(), encoded(&old));
        let mut text = old.preview.clone();
        for (step, fragment) in ["\n🦈", "\t\\ é", "", " \u{1}end"].into_iter().enumerate() {
            text.push_str(fragment);
            let (from, to) = ((step + 9).to_string(), whole(&text, step + 10));
            let (removed, added, grew) =
                append(&mut old, &from, &to, fragment, 0, ContentField::Text);
            bytes = bytes + added - removed;
            assert!(grew && old == to);
            assert_eq!(bytes, encoded(&to));
            assert_eq!(old.preview.as_ptr(), held, "the text was copied");
        }
        // Another text of the same length is no append.
        let other = whole(&text.replace("end", "END?"), 14);
        let (removed, added, grew) = append(&mut old, "13", &other, "?", 0, ContentField::Text);
        assert!(!grew && old == other);
        assert_eq!(bytes + added - removed, encoded(&other));
    }

    #[test]
    fn a_message_crossing_the_install_limit_keeps_its_final_scalar_readable() {
        let mut text = "x".repeat(OPEN_BUDGET);
        assert!(!History::needs_message_pages(&descriptor(&text)));
        text.push('a');
        assert!(History::needs_message_pages(&descriptor(&text)));
        let mut text = "x".repeat(MESSAGE_LIMIT);
        assert!(!History::exceeds_read_limit(&descriptor(&text)));
        text.pop();
        text.push('🦈');
        let value = descriptor(&text);
        assert!(History::exceeds_read_limit(&value));
        assert!(History::needs_message_pages(&value));
        let last = History::text_pages(&value).unwrap() - 1;
        let tail = read_span(
            "epoch",
            "session",
            &value,
            Some(last),
            MESSAGE_LIMIT,
            |start| Ok(part(&value, &text, start)),
        )
        .unwrap();
        assert_eq!(tail, "🦈");
    }

    #[test]
    fn large_tool_pages_and_copy_preserve_utf8_across_boundaries() {
        let text = format!("{}🦈{}", "x".repeat(TOOL_PAGE - 1), "é🦈a".repeat(450_000));
        let value = descriptor(&text);
        let mut combined = String::new();
        for index in 0..History::tool_pages(&value).unwrap() {
            let mut reads = 0;
            let page = read_span(
                "epoch",
                "session",
                &value,
                Some(index),
                MESSAGE_LIMIT,
                |start| {
                    reads += 1;
                    Ok(part(&value, &text, start))
                },
            )
            .unwrap();
            assert_eq!(reads, 1);
            assert_eq!(History::inline_output(&text, index), page);
            assert!(page.len() <= TOOL_PAGE + 3);
            combined.push_str(&page);
        }
        assert_eq!(combined, text);
        let copy = read_span(
            "epoch",
            "session",
            &value,
            None,
            super::super::BYTE_LIMIT,
            |start| Ok(part(&value, &text, start)),
        )
        .unwrap();
        assert_eq!(copy, text);
        assert!(
            read_span("epoch", "session", &value, None, MESSAGE_LIMIT, |_| panic!(
                "ordinary expansion must stay bounded"
            ))
            .is_err()
        );
    }

    #[test]
    fn copy_aborts_when_another_revision_replaces_the_next_chunk() {
        let text = "🦈".repeat(800_000);
        let value = descriptor(&text);
        let mut reads = 0;
        let copy = read_span(
            "epoch",
            "session",
            &value,
            None,
            super::super::BYTE_LIMIT,
            |start| {
                reads += 1;
                let mut chunk = part(&value, &text, start);
                if start != 0 {
                    chunk.text_ref.revision = "replacement".into();
                }
                Ok(chunk)
            },
        );
        assert!(copy.is_err());
        assert_eq!(reads, 2);
    }
}
