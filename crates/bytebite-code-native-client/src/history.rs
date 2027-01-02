//! The connection owns event continuity and selection generations. Each engine
//! read fences only the collection it returned, never the whole conversation.
pub mod child_words;
mod children;
pub mod display;
mod live;
mod retention;
mod tasks;
pub use live::{Forward, control_event};
pub use retention::Weight;
pub use tasks::TaskRoster;
#[cfg(test)]
mod tests;
mod text;
pub(crate) use text::copy_delivery_text;
pub mod tools;

use crate::workspace_access::LocalWorkspace;
use bytebite_code_contracts::{
    HistoryItem, HistoryItemCollection, HistoryPage, HistoryRequest, HistoryTextRef, HistoryWindow,
    SessionControl, TurnOverview,
};
use std::collections::{HashMap, HashSet};

pub use bytebite_code_engine::find_count;

const ENTRY_LIMIT: usize = 1_000;
const BYTE_LIMIT: usize = 16 * 1024 * 1024;

/// Opaque engine cursor, or a retained row from which the engine can
/// issue a new cursor after the original page edge has been evicted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Boundary {
    Cursor(String),
    Anchor { id: String, position: u32 },
    Latest,
}

pub struct History {
    pub control: SessionControl,
    pub turns: Vec<TurnOverview>,
    // The origin moves only at the front. Engine positions may have gaps.
    origin: i64,
    pub tasks: TaskRoster,
    children: children::Children,
    pub items: HashMap<String, Vec<HistoryItem>>,
    pub requests: HashMap<String, Vec<HistoryRequest>>,
    pub before: Option<Boundary>,
    pub item_before: HashMap<String, Boundary>,
    /// A jump or an eviction can leave a gap to the live end.
    pub has_newer: bool,
    after: Option<String>,
    /// A bounded window may need a fresh anchored read to continue navigating.
    pub limited: bool,
    truncated_items: Option<String>,
    files: HashMap<String, HistoryPage<bytebite_code_contracts::HistoryFileChange>>,
    fences: HashMap<String, Fences>,
    item_reads: HashMap<String, u32>,
    turn_sequence: u32,
    through: u32,
    // Evictions fence every read. For unloaded rows, keep only the latest
    // sequence per ID so a live stream cannot starve unrelated older reads.
    unseen: u32,
    unseen_ids: HashMap<String, u32>,
    /// Items that were looked for and are not loaded. A subagent streams many
    /// fragments into one, and each would search every row again.
    absent: HashSet<String>,
    growing: Option<Growing>,
    bytes: usize,
}

/// The message text that grew last. It stands for its Item only as long as
/// the revision and the length still match, so other changes need not end it.
struct Growing {
    text: HistoryTextRef,
    length: usize,
    run: u64,
}

struct Fences {
    items: u32,
    requests: u32,
    request_floor: usize,
    turns: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PageError {
    Stale,
    Full,
}

impl std::fmt::Display for PageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Stale => "History changed while loading this page. Try again.",
            Self::Full => "This page exceeds the history size limit.",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Earlier,
    Later,
}

pub struct TurnPage {
    launches: children::Launches,
    size: std::sync::OnceLock<(usize, usize)>,
    cursor: Option<Boundary>,
    turns: HistoryPage<TurnOverview>,
    children: Vec<(HistoryPage<HistoryItem>, HistoryPage<HistoryRequest>)>,
}

pub struct OlderItems {
    cursor: Boundary,
    page: HistoryPage<HistoryItem>,
}

/// The Turn and row of a loaded Item, newest first.
fn place<'a>(
    turns: &'a [TurnOverview],
    items: &HashMap<String, Vec<HistoryItem>>,
    id: &str,
) -> Option<(&'a str, usize)> {
    turns.iter().rev().find_map(|turn| {
        let index = items.get(&turn.id)?.iter().rposition(|i| i.id == id)?;
        Some((turn.id.as_str(), index))
    })
}

fn previous<T>(page: &HistoryPage<T>) -> Option<Boundary> {
    page.before_cursor
        .clone()
        .filter(|_| page.has_older)
        .map(Boundary::Cursor)
}

impl TurnPage {
    /// Its entries and bytes in a history.
    fn size(&self) -> (usize, usize) {
        *self.size.get_or_init(|| {
            let children = self.children.iter();
            let entries = self.turns.entries.len()
                + children
                    .map(|(i, r)| i.entries.len() + r.entries.len())
                    .sum::<usize>();
            let bytes = encoded(&self.turns.entries) + encoded(&self.children);
            (entries, bytes)
        })
    }

    fn read(
        workspace: &LocalWorkspace,
        session: &str,
        window: HistoryWindow,
        item_id: Option<&str>,
    ) -> Result<Self, String> {
        let cursor = match &window {
            HistoryWindow::Before { cursor } => Some(Boundary::Cursor(cursor.clone())),
            _ => None,
        };
        let mut turns = workspace
            .read_session_history(session, window)
            .map_err(|e| e.message)?;
        let mut children = Vec::new();
        let mut launches = children::Launches::default();
        let mut budget = text::OPEN_BUDGET;
        for turn in turns.entries.iter_mut().rev() {
            let mut items = workspace
                .read_turn_items(
                    session,
                    &turn.id,
                    HistoryItemCollection::All,
                    item_id.map_or(HistoryWindow::Latest, |id| HistoryWindow::Around {
                        anchor_id: id.to_owned(),
                    }),
                )
                .map_err(|e| e.message)?;
            let requests = workspace
                .read_turn_requests(session, &turn.id, HistoryWindow::First)
                .map_err(|e| e.message)?;
            if items.epoch != turns.epoch
                || requests.epoch != turns.epoch
                || items.parent_id.as_deref() != Some(turn.id.as_str())
                || requests.parent_id.as_deref() != Some(turn.id.as_str())
                || turn.session_id != session
                || items
                    .entries
                    .iter()
                    .any(|i| i.session_id != session || i.turn_id != turn.id)
                || items.session_id != session
                || requests.session_id != session
                || requests.entries.iter().any(|r| r.turn_id != turn.id)
            {
                return Err("History page identity changed during loading.".into());
            }
            text::open_messages(
                workspace,
                &turns.epoch,
                turn,
                &mut items.entries,
                &mut budget,
            )?;
            launches.missing(workspace, turn, &items);
            children.push((items, requests));
        }
        children.reverse();
        let page = Self {
            launches,
            size: Default::default(),
            cursor,
            turns,
            children,
        };
        // Charge the page once, on the same worker that read it.
        page.size();
        Ok(page)
    }
}

impl History {
    pub fn load(workspace: &LocalWorkspace, session_id: &str) -> Result<Self, String> {
        Self::open(workspace, session_id, HistoryWindow::Latest, None)
    }

    pub fn jump(
        workspace: &LocalWorkspace,
        session_id: &str,
        position: u32,
    ) -> Result<Self, String> {
        let target = workspace
            .read_session_history(session_id, HistoryWindow::AtTurn { position })
            .map_err(|e| e.message)?
            .entries
            .into_iter()
            .next()
            .ok_or("Turn not found.")?;
        Self::open(
            workspace,
            session_id,
            HistoryWindow::Around {
                anchor_id: target.id,
            },
            None,
        )
    }

    /// Resolve a task origin without walking through newer Turns or Items.
    pub fn jump_item(
        workspace: &LocalWorkspace,
        session_id: &str,
        epoch: &str,
        turn_id: &str,
        item_id: &str,
    ) -> Result<Self, String> {
        let around = workspace
            .read_session_history(
                session_id,
                HistoryWindow::Around {
                    anchor_id: turn_id.into(),
                },
            )
            .map_err(|e| e.message)?;
        if around.epoch != epoch || around.session_id != session_id {
            return Err("The Session changed while locating this activity.".into());
        }
        // Around starts at most one Turn before the anchor. The byte cap
        // can leave only that predecessor, so one After read suffices.
        let window = if let Some(turn) = around
            .entries
            .iter()
            .find(|t| t.id == turn_id && t.session_id == session_id)
        {
            HistoryWindow::AtTurn {
                position: turn.position,
            }
        } else if around.has_newer && around.entries.len() == 1 {
            HistoryWindow::After {
                cursor: around.after_cursor.ok_or("Missing history cursor.")?,
            }
        } else {
            return Err("Turn not found.".into());
        };
        let history = Self::open(workspace, session_id, window, Some(item_id))?;
        if !history.contains_item(session_id, epoch, turn_id, item_id) {
            return Err("The original activity is unavailable.".into());
        }
        Ok(history)
    }

    /// Opens the page around a message that search found. The page shows the
    /// end of each Turn, so a message from earlier in a long Turn opens with
    /// the Items around it instead.
    pub fn jump_message(
        workspace: &LocalWorkspace,
        session_id: &str,
        epoch: &str,
        turn_id: &str,
        item_id: &str,
    ) -> Result<Self, String> {
        let page = Self::open(
            workspace,
            session_id,
            HistoryWindow::Around {
                anchor_id: turn_id.into(),
            },
            None,
        )?;
        if page.control.epoch != epoch {
            return Err("The Session changed while locating this message.".into());
        }
        if page.message(turn_id, item_id).is_some_and(Self::opened) {
            return Ok(page);
        }
        Self::jump_item(workspace, session_id, epoch, turn_id, item_id)
    }

    /// A loaded Item of this Turn, or the message its header carries.
    pub fn message(&self, turn_id: &str, item_id: &str) -> Option<&HistoryItem> {
        let turn = self.turns.iter().find(|turn| turn.id == turn_id)?;
        self.items
            .get(turn_id)
            .into_iter()
            .flatten()
            .chain(&turn.user_message)
            .chain(&turn.final_assistant_message)
            .find(|item| item.id == item_id)
    }

    /// Whether another read could not show more of this message.
    pub fn opened(item: &HistoryItem) -> bool {
        item.text.complete || Self::needs_message_pages(&item.text)
    }

    /// Recheck the target after replay, before replacing the resident view.
    pub fn contains_item(
        &self,
        session_id: &str,
        epoch: &str,
        turn_id: &str,
        item_id: &str,
    ) -> bool {
        self.control.session_id == session_id
            && self.control.summary.id == session_id
            && self.control.epoch == epoch
            && self
                .turns
                .iter()
                .any(|t| t.id == turn_id && t.session_id == session_id)
            && self.items.get(turn_id).is_some_and(|rows| {
                rows.iter()
                    .any(|i| i.id == item_id && i.turn_id == turn_id && i.session_id == session_id)
            })
    }

    fn open(
        workspace: &LocalWorkspace,
        session_id: &str,
        window: HistoryWindow,
        item_id: Option<&str>,
    ) -> Result<Self, String> {
        let page = TurnPage::read(workspace, session_id, window, item_id)?;
        let control = workspace
            .read_session_control(session_id)
            .map_err(|e| e.message)?;
        if control.epoch != page.turns.epoch
            || control.session_id != session_id
            || page.turns.session_id != session_id
            || (control.latest_turn.is_none() && control.summary.fork.is_none())
        {
            return Err("The Session changed while loading history.".into());
        }
        let children = children::Children::read(workspace, session_id, &control.epoch);
        let mut history = Self::from_open(control, page, children);
        let snapshot = workspace
            .read_background_tasks(session_id)
            .ok()
            .filter(|s| s.epoch == history.control.epoch && s.session_id == session_id);
        history.tasks.accept(snapshot);
        Ok(history)
    }

    #[cfg(feature = "test-support")]
    fn page_fixture<T>(
        control: &SessionControl,
        parent: Option<&str>,
        entries: Vec<T>,
    ) -> HistoryPage<T> {
        HistoryPage {
            epoch: control.epoch.clone(),
            sequence: control.sequence,
            session_id: control.session_id.clone(),
            parent_id: parent.map(str::to_owned),
            collection_revision: None,
            entries,
            before_cursor: None,
            after_cursor: None,
            has_older: false,
            has_newer: false,
        }
    }

    /// An older page of this history with one Turn and no items.
    #[cfg(feature = "test-support")]
    pub fn older_fixture(&self, turn: TurnOverview) -> TurnPage {
        let id = turn.id.clone();
        let children = vec![(
            Self::page_fixture(&self.control, Some(&id), Vec::new()),
            Self::page_fixture(&self.control, Some(&id), Vec::new()),
        )];
        TurnPage {
            launches: Default::default(),
            size: Default::default(),
            cursor: self.before.clone(),
            turns: Self::page_fixture(&self.control, None, vec![turn]),
            children,
        }
    }

    /// A Session with one Turn and one item, for tests of what draws it.
    #[cfg(feature = "test-support")]
    pub fn fixture(control: SessionControl, turn: TurnOverview, item: HistoryItem) -> Self {
        let children = vec![(
            Self::page_fixture(&control, Some(&turn.id), vec![item]),
            Self::page_fixture(&control, Some(&turn.id), Vec::new()),
        )];
        let turns = Self::page_fixture(&control, None, vec![turn]);
        Self::from_page(
            control,
            TurnPage {
                launches: Default::default(),
                size: Default::default(),
                cursor: None,
                turns,
                children,
            },
        )
    }

    #[cfg(any(test, feature = "test-support"))]
    fn from_page(control: SessionControl, page: TurnPage) -> Self {
        Self::from_open(control, page, children::Children::default())
    }

    fn from_open(control: SessionControl, page: TurnPage, children: children::Children) -> Self {
        // An anchored Item read returns a single Turn. Keep the same detached
        // edge as a back eviction so live events cannot append across the gap.
        let truncated_items = page
            .children
            .last()
            .filter(|(items, _)| items.has_newer)
            .and_then(|(items, _)| items.parent_id.clone());
        let mut history = Self {
            control,
            turns: Vec::new(),
            tasks: TaskRoster::default(),
            children,
            origin: 0,
            items: HashMap::new(),
            requests: HashMap::new(),
            before: None,
            item_before: HashMap::new(),
            has_newer: page.turns.has_newer || truncated_items.is_some(),
            after: page
                .turns
                .after_cursor
                .clone()
                .filter(|_| page.turns.has_newer),
            limited: false,
            truncated_items,
            files: HashMap::new(),
            fences: HashMap::new(),
            item_reads: HashMap::new(),
            turn_sequence: page.turns.sequence,
            through: 0,
            unseen: 0,
            unseen_ids: HashMap::new(),
            absent: HashSet::new(),
            growing: None,
            bytes: 0,
        };
        history.install(page, 0);
        history
    }

    /// A loaded Item. New text belongs to the last Turn, so that one is
    /// searched first.
    pub fn item(&self, id: &str) -> Option<&HistoryItem> {
        if self.absent.contains(id) {
            return None;
        }
        let (turn, index) = place(&self.turns, &self.items, id)?;
        Some(&self.items[turn][index])
    }

    /// Names a run of appends to a message. The text read in one run begins
    /// with every text read earlier in the same run, without comparing them.
    pub fn text_run(&self, item: &HistoryItem) -> Option<u64> {
        self.growing
            .as_ref()
            .filter(|growing| {
                growing.text == item.text.text_ref && growing.length == item.text.preview.len()
            })
            .map(|growing| growing.run)
    }

    /// A control read can see a newer turn than the transcript. While online,
    /// the buffered event can still append it. Do not mark the page as detached.
    pub fn needs_latest_read(&self, online: bool) -> bool {
        self.has_newer || (!online && self.latest_outside_page())
    }

    pub fn latest_outside_page(&self) -> bool {
        self.control
            .latest_turn
            .as_ref()
            .is_some_and(|latest| self.turns.last().is_none_or(|turn| turn.id != latest.id))
    }

    /// Stable logical indices within this load, including while an insertion
    /// at one edge evicts an equal number of rows at the other edge.
    pub fn window(&self) -> std::ops::Range<i64> {
        self.origin..self.origin + self.turns.len() as i64
    }

    /// Do not bridge an Item gap within a Turn by appending a different Turn.
    pub fn newer_boundary(&self) -> Option<Boundary> {
        if !self.has_newer || self.truncated_items.is_some() {
            return None;
        }
        if let Some(cursor) = &self.after {
            return Some(Boundary::Cursor(cursor.clone()));
        }
        let last = self.turns.last()?;
        (self.control.latest_turn.as_ref()?.position > last.position).then(|| Boundary::Anchor {
            id: last.id.clone(),
            position: last.position,
        })
    }

    pub fn adjacent(
        workspace: &LocalWorkspace,
        session_id: &str,
        cursor: Boundary,
        direction: Edge,
    ) -> Result<TurnPage, String> {
        let token = match &cursor {
            Boundary::Cursor(token) => token.clone(),
            Boundary::Anchor { id, position } => {
                let edge = workspace
                    .read_session_history(
                        session_id,
                        HistoryWindow::AtTurn {
                            position: *position,
                        },
                    )
                    .map_err(|e| e.message)?;
                if edge.session_id != session_id
                    || !edge.entries.first().is_some_and(|turn| {
                        turn.id == *id
                            && turn.position == *position
                            && turn.session_id == session_id
                    })
                {
                    return Err("History boundary changed.".into());
                }
                match direction {
                    Edge::Earlier => edge.before_cursor,
                    Edge::Later => edge.after_cursor,
                }
                .ok_or("Missing history cursor.")?
            }
            Boundary::Latest => return Err("Missing turn boundary.".into()),
        };
        let window = match direction {
            Edge::Earlier => HistoryWindow::Before { cursor: token },
            Edge::Later => HistoryWindow::After { cursor: token },
        };
        let mut page = TurnPage::read(workspace, session_id, window, None)?;
        page.cursor = Some(cursor);
        Ok(page)
    }

    fn mark_unseen(&mut self, id: &str, sequence: u32) {
        if let Some(last) = self.unseen_ids.get_mut(id) {
            *last = sequence;
            return;
        }
        // Fall back to a shared fence before losing any ID-specific evidence.
        if self.unseen_ids.len() == 128 {
            self.unseen_ids.clear();
            self.unseen = sequence;
        } else {
            self.unseen_ids.insert(id.to_owned(), sequence);
        }
    }

    fn current(&self, id: &str, sequence: u32) -> bool {
        self.unseen_ids.get(id).is_none_or(|last| *last <= sequence)
    }

    pub fn request_sequence(&self, turn: &str) -> Option<u32> {
        self.fences.get(turn).map(|f| f.requests)
    }

    // Request headers can be newer than the Turn overview. Preserve the
    // next-page hint and the highest observed position even after eviction.
    pub fn request_count(&self, turn: &TurnOverview) -> usize {
        let minimum = self.fences.get(&turn.id).map_or(0, |f| f.request_floor);
        minimum.max(turn.request_count as usize)
    }

    fn accepts_items(&self, page: &HistoryPage<HistoryItem>) -> bool {
        self.accepts(page)
            && page
                .entries
                .iter()
                .all(|item| self.current(&item.id, page.sequence))
    }

    fn accepts<T>(&self, page: &HistoryPage<T>) -> bool {
        page.epoch == self.control.epoch
            && page.session_id == self.control.session_id
            && page.sequence >= self.unseen
    }

    #[cfg(test)]
    fn prepend(&mut self, page: TurnPage) -> usize {
        self.try_prepend(page, 0).unwrap_or(0)
    }

    fn accepts_turns(&self, page: &TurnPage, forward: Option<&Forward>) -> bool {
        // The buffer can bridge a changed ID only if it covered the entire
        // read. It never overrides the epoch, Session or eviction fence.
        let covered = |id: &str, sequence| {
            self.unseen_ids.get(id).is_none_or(|&last| {
                last <= sequence || forward.is_some_and(|f| f.covers(sequence, last))
            })
        };
        !page.turns.entries.is_empty()
            && self.accepts(&page.turns)
            && page.turns.entries.iter().all(|turn| {
                covered(&turn.id, page.turns.sequence)
                    && turn
                        .user_message
                        .iter()
                        .chain(&turn.final_assistant_message)
                        .chain(&turn.opening_notice)
                        .all(|item| covered(&item.id, page.turns.sequence))
            })
            && page.children.iter().all(|(items, requests)| {
                self.accepts(items)
                    && self.accepts(requests)
                    && items
                        .entries
                        .iter()
                        .all(|item| covered(&item.id, items.sequence))
            })
    }

    /// Automatic reads may evict newer Turns only beyond the visible range.
    /// A request to move to earlier history explicitly can pass zero.
    pub fn try_prepend(&mut self, page: TurnPage, keep_through: usize) -> Result<usize, PageError> {
        if self.before.is_none()
            || page.cursor != self.before
            || !self.accepts_turns(&page, None)
            || page
                .turns
                .entries
                .last()
                .zip(self.turns.first())
                .is_some_and(|(a, b)| a.position >= b.position)
        {
            return Err(PageError::Stale);
        }
        match self.install(page, keep_through) {
            0 => Err(PageError::Full),
            added => Ok(added),
        }
    }

    fn install(&mut self, page: TurnPage, keep_through: usize) -> usize {
        let count = page.turns.entries.len();
        let (added, bytes) = page.size();
        if !self.reserve_page(added, bytes, None, keep_through) {
            return 0;
        }
        self.before = previous(&page.turns);
        self.origin -= count as i64;
        let turns = self.install_children(page);
        self.turns.splice(0..0, turns);
        count
    }

    /// Append one adjacent read, keeping the current viewport and any newer
    /// live control. A concurrent new Turn can extend the gap after this page.
    pub fn try_append(
        &mut self,
        page: TurnPage,
        keep_from: usize,
        forward: Option<Forward>,
    ) -> Result<usize, PageError> {
        if page.cursor.is_none()
            || page.cursor != self.newer_boundary()
            || !self.accepts_turns(&page, forward.as_ref())
            || !self
                .turns
                .last()
                .zip(page.turns.entries.first())
                .is_some_and(|(last, next)| last.position < next.position)
        {
            return Err(PageError::Stale);
        }
        let count = page.turns.entries.len();
        let (added, bytes) = page.size();
        let reading = self.turns.get(keep_from).map(|t| t.position);
        let from = page.turns.entries[0].position;
        if !self.reserve_front(added, bytes, keep_from) {
            return Err(PageError::Full);
        }
        self.has_newer = page.turns.has_newer
            || self.control.latest_turn.as_ref().is_some_and(|latest| {
                latest.position > page.turns.entries.last().unwrap().position
            });
        self.after = page.turns.after_cursor.clone().filter(|_| self.has_newer);
        let turns = self.install_children(page);
        self.turns.extend(turns);
        if let Some(forward) = forward {
            self.replay_forward(forward, from, reading);
        }
        Ok(count)
    }

    fn install_children(&mut self, mut page: TurnPage) -> Vec<TurnOverview> {
        for (turn, (items, requests)) in page.turns.entries.iter().zip(page.children) {
            self.fences.insert(
                turn.id.clone(),
                Fences {
                    items: items.sequence,
                    requests: requests.sequence,
                    request_floor: requests.entries.len() + usize::from(requests.has_newer),
                    turns: page.turns.sequence,
                },
            );
            if let Some(cursor) = previous(&items) {
                self.item_before.insert(turn.id.clone(), cursor);
            }
            page.launches.include(&items);
            self.items.insert(turn.id.clone(), items.entries);
            self.requests.insert(turn.id.clone(), requests.entries);
        }
        self.children.include(page.launches);
        self.absent.clear();
        page.turns.entries
    }

    pub fn older_items(
        workspace: &LocalWorkspace,
        session_id: &str,
        turn_id: &str,
        cursor: Boundary,
    ) -> Result<OlderItems, String> {
        let window = match &cursor {
            Boundary::Cursor(token) => HistoryWindow::Before {
                cursor: token.clone(),
            },
            Boundary::Latest => HistoryWindow::Latest,
            Boundary::Anchor { id, position } => {
                let edge = workspace
                    .read_turn_items(
                        session_id,
                        turn_id,
                        HistoryItemCollection::All,
                        HistoryWindow::Around {
                            anchor_id: id.clone(),
                        },
                    )
                    .map_err(|e| e.message)?;
                if edge.session_id != session_id
                    || edge.parent_id.as_deref() != Some(turn_id)
                    || !edge.entries.first().is_some_and(|item| {
                        item.id == *id
                            && item.position == *position
                            && item.turn_id == turn_id
                            && item.session_id == session_id
                    })
                {
                    return Err("Activity boundary changed.".into());
                }
                HistoryWindow::Before {
                    cursor: edge.before_cursor.ok_or("Missing activity cursor.")?,
                }
            }
        };
        let mut page = workspace
            .read_turn_items(session_id, turn_id, HistoryItemCollection::All, window)
            .map_err(|e| e.message)?;
        if page.session_id != session_id
            || page.parent_id.as_deref() != Some(turn_id)
            || page
                .entries
                .iter()
                .any(|i| i.session_id != session_id || i.turn_id != turn_id)
        {
            return Err("History page identity changed during loading.".into());
        }
        let mut budget = text::OPEN_BUDGET;
        text::open_items(workspace, &page.epoch, &mut page.entries, &mut budget)?;
        Ok(OlderItems { cursor, page })
    }

    #[cfg(test)]
    fn prepend_items(&mut self, older: OlderItems) -> usize {
        self.try_prepend_items(older).unwrap_or(0)
    }

    pub fn try_prepend_items(&mut self, older: OlderItems) -> Result<usize, PageError> {
        let page = older.page;
        let Some(turn) = page.parent_id.as_deref() else {
            return Err(PageError::Stale);
        };
        if !self.accepts_items(&page)
            || self.item_before.get(turn) != Some(&older.cursor)
            || page
                .entries
                .iter()
                .any(|i| i.session_id != page.session_id || i.turn_id != turn)
        {
            return Err(PageError::Stale);
        }
        let Some(items) = self.items.get(turn) else {
            return Err(PageError::Stale);
        };
        if page
            .entries
            .last()
            .zip(items.first())
            .is_some_and(|(a, b)| a.position >= b.position)
        {
            return Err(PageError::Stale);
        }
        let count = page.entries.len();
        if count == 0 {
            return Err(PageError::Stale);
        }
        if !self.reserve_page(count, encoded(&page.entries), Some(turn), 0) {
            return Err(PageError::Full);
        }
        for item in &page.entries {
            self.item_reads.insert(item.id.clone(), page.sequence);
        }
        let mut launches = children::Launches::default();
        launches.include(&page);
        self.children.include(launches);
        self.item_before.remove(turn);
        if let Some(cursor) = previous(&page) {
            self.item_before.insert(turn.to_owned(), cursor);
        }
        self.items
            .entry(turn.to_owned())
            .or_default()
            .splice(0..0, page.entries);
        self.absent.clear();
        Ok(count)
    }

    fn entries(&self) -> usize {
        self.turns.len()
            + self.items.values().map(Vec::len).sum::<usize>()
            + self.requests.values().map(Vec::len).sum::<usize>()
            + self.files.values().map(|p| p.entries.len()).sum::<usize>()
    }

    fn recount(&mut self) {
        self.bytes = encoded(&self.turns)
            + encoded(&self.items)
            + encoded(&self.requests)
            + encoded(&self.files);
    }

    fn admit(&mut self, entries: usize, bytes: usize) -> bool {
        if self.bytes + bytes > BYTE_LIMIT {
            self.recount()
        }
        if self.entries() + entries > ENTRY_LIMIT || self.bytes + bytes > BYTE_LIMIT {
            self.limited = true;
            return false;
        }
        self.bytes += bytes;
        true
    }
}

fn encoded(value: &impl serde::Serialize) -> usize {
    struct Count(usize);
    impl std::io::Write for Count {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0 += b.len();
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut bytes = Count(0);
    serde_json::to_writer(&mut bytes, value).map_or(BYTE_LIMIT + 1, |()| bytes.0)
}
