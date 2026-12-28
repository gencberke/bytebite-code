use super::{History, encoded};
use bytebite_code_contracts::{
    HistoryItem, HistoryReadError, HistoryReadErrorCode, HistoryTextValue, HistoryTextWindow,
    ItemKind, TurnOverview,
};
use bytebite_code_engine::Engine;

pub(super) const OPEN_BUDGET: usize = 512 * 1024;
const MESSAGE_LIMIT: usize = 2 * 1024 * 1024;

pub(super) fn read(
    engine: &Engine,
    epoch: &str,
    session: &str,
    value: &HistoryTextValue,
    cancelled: impl Fn() -> bool,
) -> Result<HistoryTextValue, HistoryReadError> {
    let invalid = || HistoryReadError {
        code: HistoryReadErrorCode::ReadUnavailable,
        message: "History text is too large or no longer matches its preview.".into(),
        session_id: session.into(),
        entity_id: Some(value.text_ref.id.clone()),
    };
    let total: usize = value.byte_length.parse().map_err(|_| invalid())?;
    if total > MESSAGE_LIMIT || total < value.preview.len() {
        return Err(invalid());
    }
    let mut full = value.clone();
    full.preview.clear();
    while full.preview.len() < total {
        // This window authenticates the requested prefix even while a reply
        // is growing. No offsets are rounded or inferred from character counts.
        if cancelled() {
            return Err(invalid());
        }
        let start = full.preview.len();
        let chunk = engine.read_history_text(
            session,
            value.text_ref.clone(),
            HistoryTextWindow::LivePrefix {
                byte_offset: start.to_string(),
            },
        )?;
        let end = start + chunk.text.len();
        if chunk.epoch != epoch
            || chunk.session_id != session
            || chunk.text_ref != value.text_ref
            || chunk.total_bytes != value.byte_length
            || chunk.start_byte != start.to_string()
            || chunk.end_byte != end.to_string()
            || end == start
            || end > total
        {
            return Err(invalid());
        }
        full.preview.push_str(&chunk.text);
    }
    if !full.preview.starts_with(&value.preview) {
        return Err(invalid());
    }
    full.complete = true;
    Ok(full)
}

fn open(
    engine: &Engine,
    epoch: &str,
    item: &mut HistoryItem,
    budget: &mut usize,
) -> Result<(), String> {
    let value = &mut item.text;
    if !value.complete
        && matches!(
            item.kind,
            ItemKind::AssistantMessage | ItemKind::UserMessage
        )
        && let Ok(len) = value.byte_length.parse::<usize>()
        && len <= *budget
    {
        *budget -= len;
        match read(engine, epoch, &item.session_id, value, || false) {
            Ok(full) => *value = full,
            // Buffered live events supply the replacement descriptor.
            Err(err) if err.code == HistoryReadErrorCode::StaleContent => (),
            Err(err) => return Err(err.message),
        }
    }
    Ok(())
}

pub(super) fn open_items(
    engine: &Engine,
    epoch: &str,
    items: &mut [HistoryItem],
    budget: &mut usize,
) -> Result<(), String> {
    for item in items.iter_mut().rev() {
        open(engine, epoch, item, budget)?;
    }
    Ok(())
}

pub(super) fn open_messages(
    engine: &Engine,
    epoch: &str,
    turn: &mut TurnOverview,
    items: &mut [HistoryItem],
    budget: &mut usize,
) -> Result<(), String> {
    for header in [&mut turn.final_assistant_message, &mut turn.user_message]
        .into_iter()
        .flatten()
    {
        open(engine, epoch, header, budget)?;
        if let Some(item) = items.iter_mut().find(|i| i.id == header.id) {
            preserve(&mut item.text, &header.text);
        }
    }
    open_items(engine, epoch, items, budget)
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

pub(super) fn append(
    old: &mut HistoryTextValue,
    previous: &str,
    value: &HistoryTextValue,
    fragment: &str,
    trim: usize,
) {
    if !value.complete
        && old.complete
        && old.text_ref.id == value.text_ref.id
        && old.text_ref.revision == previous
        && old.byte_length == old.preview.len().to_string()
        && let Some(end) = (old.preview.len() + fragment.len()).checked_sub(trim)
        && end <= MESSAGE_LIMIT
        && value.byte_length == end.to_string()
    {
        old.preview.push_str(fragment);
        if old.preview.is_char_boundary(trim) && old.preview[trim..].starts_with(&value.preview) {
            old.preview.drain(..trim);
            old.text_ref.clone_from(&value.text_ref);
            old.byte_length.clone_from(&value.byte_length);
            return;
        }
    }
    // A replacement or a missing base cannot be joined to the old text.
    *old = value.clone();
}

impl History {
    pub fn expand(
        engine: &Engine,
        epoch: &str,
        session_id: &str,
        value: &HistoryTextValue,
    ) -> Result<HistoryTextValue, String> {
        read(engine, epoch, session_id, value, || false).map_err(|e| e.message)
    }

    /// Accept a completed read only while the exact field revision is mounted.
    pub fn install_text(&mut self, full: &HistoryTextValue) -> bool {
        if !full.complete || full.preview.len().to_string() != full.byte_length {
            return false;
        }
        let charge = encoded(full);
        // Both the Turn's summary and the Item page can carry this message.
        if !self.admit(0, charge * 2) {
            return false;
        }
        let mut changed = false;
        let mut update = |value: &mut HistoryTextValue| {
            if !value.complete && value.text_ref == full.text_ref {
                preserve(value, full);
                changed |= value.complete;
            }
        };
        for turn in &mut self.turns {
            for item in [
                &mut turn.user_message,
                &mut turn.final_assistant_message,
                &mut turn.opening_notice,
            ]
            .into_iter()
            .flatten()
            {
                update(&mut item.text);
            }
        }
        for item in self.items.values_mut().flatten() {
            update(&mut item.text);
            if let Some(work) = &mut item.work {
                update(&mut work.title);
                update(&mut work.output);
            }
        }
        self.recount();
        changed
    }
}
