//! Read captured tool fields and provider changes from Session history. A
//! change cursor is scoped to one Item and one revision of its file list.
use super::{History, encoded, text};
use crate::workspace_access::LocalWorkspace;
use bytebite_code_contracts::{
    HistoryFileChange, HistoryItem, HistoryPage, HistoryTextValue, HistoryWindow, ItemKind,
    ToolActionKind,
};

pub fn command(item: &HistoryItem) -> bool {
    item.kind == ItemKind::CommandExecution
        || item
            .work
            .as_ref()
            .and_then(|w| w.action.as_ref())
            .is_some_and(|a| a.kind == ToolActionKind::Command)
}

/// The description and shortened action target are not the provider's input.
pub fn input(item: &HistoryItem) -> Option<&HistoryTextValue> {
    let work = item.work.as_ref()?;
    if !matches!(
        item.kind,
        ItemKind::CommandExecution | ItemKind::Tool | ItemKind::McpToolCall | ItemKind::WebSearch
    ) {
        return None;
    }
    let value = if command(item) {
        &work.title
    } else {
        &item.text
    };
    (value.byte_length != "0").then_some(value)
}

pub fn output(item: &HistoryItem) -> Option<&HistoryTextValue> {
    let work = item.work.as_ref()?;
    (work.output_deleted_at_ms.is_none()
        && (work.output.byte_length != "0" || work.output_dropped_bytes != 0))
        .then_some(&work.output)
}

pub fn output_prefix(dropped: u32) -> String {
    if dropped == 0 {
        return String::new();
    }
    let minimum = if dropped == u32::MAX { "at least " } else { "" };
    format!("[Output truncated: {minimum}{dropped} bytes dropped]\n")
}

#[derive(Clone)]
pub enum Target {
    Field(HistoryTextValue),
    Files(HistoryWindow),
}

#[derive(Clone)]
pub struct Request {
    epoch: String,
    session: String,
    turn: String,
    item: String,
    sequence: u32,
    target: Target,
    output_dropped: Option<u32>,
}

pub enum Loaded {
    Field(HistoryTextValue),
    Files(HistoryPage<HistoryFileChange>),
}

impl Request {
    pub fn read(
        &self,
        workspace: &LocalWorkspace,
        cancelled: impl Fn() -> bool,
    ) -> Result<Loaded, String> {
        if cancelled() {
            return Err("Read cancelled.".into());
        }
        match &self.target {
            Target::Field(value) => {
                text::read(workspace, &self.epoch, &self.session, value, cancelled)
                    .map(Loaded::Field)
                    .map_err(|e| e.message)
            }
            Target::Files(window) => workspace
                .read_item_changes(&self.session, &self.item, window.clone())
                .map(Loaded::Files)
                .map_err(|e| e.message),
        }
    }

    fn matches(&self, h: &History) -> bool {
        h.control.session_id == self.session
            && h.control.epoch == self.epoch
            && h.item_sequence(&self.turn, &self.item) == Some(self.sequence)
    }
}

impl History {
    pub fn item_sequence(&self, turn: &str, item: &str) -> Option<u32> {
        let fence = self.fences.get(turn)?;
        Some(self.item_reads.get(item).copied().unwrap_or(fence.items))
    }

    pub fn tool_request(&self, item: &HistoryItem, target: Target) -> Option<Request> {
        if self.control.session_id != item.session_id || item.work.is_none() {
            return None;
        }
        let read = Request {
            epoch: self.control.epoch.clone(),
            session: item.session_id.clone(),
            turn: item.turn_id.clone(),
            item: item.id.clone(),
            sequence: self.item_sequence(&item.turn_id, &item.id)?,
            output_dropped: match &target {
                Target::Field(value) if output(item) == Some(value) => {
                    Some(item.work.as_ref()?.output_dropped_bytes)
                }
                _ => None,
            },
            target,
        };
        self.current_tool(&read).then_some(read)
    }

    pub fn changes(&self, item: &str) -> Option<&HistoryPage<HistoryFileChange>> {
        self.files.get(item)
    }

    fn field_mut(&mut self, read: &Request) -> Option<&mut HistoryTextValue> {
        let Target::Field(expected) = &read.target else {
            return None;
        };
        let item = self.items.get_mut(&read.turn)?.iter_mut().find(|i| {
            i.id == read.item && i.session_id == read.session && i.turn_id == read.turn
        })?;
        let work = item.work.as_mut()?;
        if item.text == *expected {
            return Some(&mut item.text);
        }
        if work.title == *expected {
            return Some(&mut work.title);
        }
        if work.output_deleted_at_ms.is_none() && work.output == *expected {
            return Some(&mut work.output);
        }
        self.files
            .get_mut(&read.item)?
            .entries
            .iter_mut()
            .flat_map(|f| [&mut f.path, &mut f.change, &mut f.diff])
            .find(|value| **value == *expected)
    }

    fn current_item(&self, read: &Request) -> Option<&HistoryItem> {
        if !read.matches(self) {
            return None;
        }
        self.items
            .get(&read.turn)?
            .iter()
            .find(|i| i.id == read.item && i.session_id == read.session && i.turn_id == read.turn)
    }

    /// LivePrefix reads the exact earlier snapshot. Only page display and
    /// explicit copy may consume it after growth. Replacement advances the
    /// sequence, and trimming advances the dropped count until saturation.
    pub fn current_output_prefix(&self, read: &Request) -> bool {
        let (Target::Field(old), Some(dropped)) = (&read.target, read.output_dropped) else {
            return false;
        };
        let Some(item) = self.current_item(read) else {
            return false;
        };
        let Some(next) = output(item) else {
            return false;
        };
        let (Ok(before), Ok(after)) = (
            old.byte_length.parse::<usize>(),
            next.byte_length.parse::<usize>(),
        ) else {
            return false;
        };
        dropped < u32::MAX
            && item
                .work
                .as_ref()
                .is_some_and(|w| w.output_dropped_bytes == dropped)
            && next.text_ref.id == old.text_ref.id
            && next.preview.starts_with(&old.preview)
            && !next.complete
            && after > before
    }

    pub fn current_tool(&self, read: &Request) -> bool {
        let Some(item) = self.current_item(read) else {
            return false;
        };
        let Some(work) = &item.work else {
            return false;
        };
        if let Some(dropped) = read.output_dropped {
            return work.output_dropped_bytes == dropped
                && matches!(&read.target, Target::Field(value)
                    if !value.complete && output(item) == Some(value));
        }
        let page = self.files.get(&read.item);
        match &read.target {
            Target::Field(value) => {
                !value.complete
                    && (input(item) == Some(value)
                        || output(item) == Some(value)
                        || &work.title == value
                        || page.is_some_and(|p| {
                            p.entries
                                .iter()
                                .any(|f| [&f.path, &f.change, &f.diff].contains(&value))
                        }))
            }
            Target::Files(window) if work.change_count > 0 => match window {
                HistoryWindow::First => page.is_none(),
                HistoryWindow::Before { cursor } => {
                    page.is_some_and(|p| p.has_older && p.before_cursor.as_ref() == Some(cursor))
                }
                HistoryWindow::After { cursor } => {
                    page.is_some_and(|p| p.has_newer && p.after_cursor.as_ref() == Some(cursor))
                }
                _ => false,
            },
            _ => false,
        }
    }

    /// Admit only the field or page requested by the still-mounted row. Next
    /// and previous replace a page, so navigating files cannot grow a cache
    /// proportional to the size of a repository.
    pub fn install_tool(&mut self, read: &Request, loaded: Loaded) -> Result<(), String> {
        const STALE: &str = "This activity changed. Reopen the call.";
        const FULL: &str = "History size limit reached. Reopen the session to load this detail.";
        if !self.current_tool(read) {
            return Err(STALE.into());
        }
        match (&read.target, loaded) {
            (Target::Field(old), Loaded::Field(full)) => {
                if !full.complete
                    || full.byte_length != full.preview.len().to_string()
                    || full.text_ref != old.text_ref
                    || full.byte_length != old.byte_length
                    || !full.preview.starts_with(&old.preview)
                {
                    return Err(STALE.into());
                }
                if !self.admit(0, encoded(&full).saturating_sub(encoded(old))) {
                    return Err(FULL.into());
                }
                *self.field_mut(read).ok_or(STALE)? = full;
            }
            (Target::Files(window), Loaded::Files(page)) => {
                let previous = self.files.get(&read.item);
                if !valid_page(read, window, previous, &page) {
                    return Err(STALE.into());
                }
                let rows = page
                    .entries
                    .len()
                    .saturating_sub(previous.map_or(0, |p| p.entries.len()));
                let bytes = encoded(&page).saturating_sub(previous.map_or(0, encoded))
                    + if previous.is_none() {
                        encoded(&read.item) + 2
                    } else {
                        0
                    };
                if !self.admit(rows, bytes) {
                    return Err(FULL.into());
                }
                self.files.insert(read.item.clone(), page);
                self.recount();
            }
            _ => return Err(STALE.into()),
        }
        Ok(())
    }
}

fn valid_page(
    read: &Request,
    window: &HistoryWindow,
    old: Option<&HistoryPage<HistoryFileChange>>,
    page: &HistoryPage<HistoryFileChange>,
) -> bool {
    if page.epoch != read.epoch
        || page.session_id != read.session
        || page.parent_id.as_ref() != Some(&read.item)
        || page.sequence < read.sequence
        || (page.has_newer && page.after_cursor.is_none())
        || (page.has_older && page.before_cursor.is_none())
        || page.entries.is_empty()
        || page
            .entries
            .windows(2)
            .any(|pair| pair[0].position >= pair[1].position)
    {
        return false;
    }
    let Some(old) = old else {
        return matches!(window, HistoryWindow::First) && !page.has_older;
    };
    if old.collection_revision != page.collection_revision || page.sequence < old.sequence {
        return false;
    }
    match window {
        HistoryWindow::After { cursor } => {
            old.after_cursor.as_ref() == Some(cursor)
                && old
                    .entries
                    .last()
                    .zip(page.entries.first())
                    .is_some_and(|(a, b)| a.position < b.position)
        }
        HistoryWindow::Before { cursor } => {
            old.before_cursor.as_ref() == Some(cursor)
                && page
                    .entries
                    .last()
                    .zip(old.entries.first())
                    .is_some_and(|(a, b)| a.position < b.position)
        }
        _ => false,
    }
}
