//! Evict from the front only when following live updates. Reading older
//! work keeps the front anchored. Never reinterpret an engine cursor.
use super::{BYTE_LIMIT, Boundary, ENTRY_LIMIT, History, HistoryItem, encoded};

// Leave room for fragments after a full recount, without lowering the
// admission limit for explicit reads.
const STREAM_TARGET: usize = BYTE_LIMIT - 512 * 1024;

/// What loaded pages hold, for a limit over several of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Weight {
    pub(super) entries: usize,
    pub(super) bytes: usize,
}

impl Weight {
    /// The most that one page may hold.
    pub const PAGE: Self = Self {
        entries: ENTRY_LIMIT,
        bytes: BYTE_LIMIT,
    };

    pub fn over(self, limit: Self) -> Self {
        Self {
            entries: self.entries.saturating_sub(limit.entries),
            bytes: self.bytes.saturating_sub(limit.bytes),
        }
    }

    pub fn bytes(self) -> usize {
        self.bytes
    }

    pub fn is_zero(self) -> bool {
        self == Self::default()
    }
}

impl std::iter::Sum for Weight {
    fn sum<I: Iterator<Item = Self>>(weights: I) -> Self {
        weights.fold(Self::default(), |a, b| Self {
            entries: a.entries + b.entries,
            bytes: a.bytes + b.bytes,
        })
    }
}

struct Budget {
    byte_limit: usize,
    entries: usize,
    bytes: usize,
}

impl Budget {
    fn full(&self) -> bool {
        self.entries > ENTRY_LIMIT || self.bytes > self.byte_limit
    }

    // Subtract only payload bytes. Remaining separators and map keys are a
    // conservative overestimate until the next reconciliation at the byte cap.
    fn release(&mut self, entries: usize, value: &impl serde::Serialize) {
        self.entries -= entries;
        self.bytes = self.bytes.saturating_sub(encoded(value));
    }
}

impl History {
    fn budget(&mut self, entries: usize, bytes: usize) -> Budget {
        if self.bytes + bytes > BYTE_LIMIT {
            self.recount();
        }
        Budget {
            byte_limit: BYTE_LIMIT,
            entries: self.entries() + entries,
            bytes: self.bytes + bytes,
        }
    }

    fn release_item(&self, budget: &mut Budget, item: &HistoryItem) {
        budget.release(1, item);
        if let Some(page) = self.files.get(&item.id) {
            budget.release(page.entries.len(), page);
        }
    }

    fn forget_item(&mut self, item: HistoryItem) {
        self.item_reads.remove(&item.id);
        self.files.remove(&item.id);
    }

    fn forget_turns(&mut self, range: std::ops::Range<usize>) {
        for turn in self.turns.drain(range).collect::<Vec<_>>() {
            self.fences.remove(&turn.id);
            self.item_before.remove(&turn.id);
            self.requests.remove(&turn.id);
            if self.truncated_items.as_ref() == Some(&turn.id) {
                self.truncated_items = None;
            }
            for item in self.items.remove(&turn.id).unwrap_or_default() {
                self.forget_item(item);
            }
        }
    }

    fn forget_prefix(&mut self, start: usize) {
        if start > 0 {
            self.forget_turns(0..start);
            self.origin += start as i64;
            let first = &self.turns[0];
            self.before = Some(Boundary::Anchor {
                id: first.id.clone(),
                position: first.position,
            });
        }
    }

    fn release_turn(&self, budget: &mut Budget, index: usize) {
        let turn = &self.turns[index];
        budget.release(1, turn);
        let requests = &self.requests[&turn.id];
        budget.release(requests.len(), requests);
        for item in &self.items[&turn.id] {
            self.release_item(budget, item);
        }
    }

    pub fn weight(&self) -> Weight {
        Weight {
            entries: self.entries(),
            bytes: self.bytes,
        }
    }

    /// Forget the oldest Turns of a page out of view, but none from index
    /// `keep` on. Paging back reads them again, and live updates still land
    /// at the end. Returns what is left of `excess`.
    pub fn release_older(&mut self, keep: usize, excess: Weight) -> Weight {
        let held = self.weight();
        let target = held.over(excess);
        let mut budget = Budget {
            byte_limit: target.bytes,
            entries: held.entries,
            bytes: held.bytes,
        };
        let keep = keep.min(self.turns.len().saturating_sub(1));
        let mut start = 0;
        while start < keep && (budget.entries > target.entries || budget.bytes > target.bytes) {
            self.release_turn(&mut budget, start);
            start += 1;
        }
        if start > 0 {
            self.forget_prefix(start);
            // A page read before this point may join a boundary that is gone.
            self.unseen = self.unseen.max(self.through);
        }
        if budget.entries > target.entries || budget.bytes > target.bytes {
            // A single Turn or a large last Turn must still be able to shed
            // older rows. The Turn stays so the live end and its anchor remain.
            self.trim_oldest_turn_items(&mut budget, target);
            self.unseen = self.unseen.max(self.through);
        }
        if start > 0 || budget.entries != held.entries || budget.bytes != held.bytes {
            self.bytes = budget.bytes;
        }
        let remaining = Weight {
            entries: budget.entries,
            bytes: budget.bytes,
        };
        let released = held.over(remaining);
        excess.over(released)
    }

    fn trim_oldest_turn_items(&mut self, budget: &mut Budget, target: Weight) {
        let Some(id) = self.turns.first().map(|turn| turn.id.clone()) else {
            return;
        };
        let over = |budget: &Budget| budget.entries > target.entries || budget.bytes > target.bytes;
        let rows = &self.items[&id];
        let mut count = 0;
        while over(budget) && count < rows.len() {
            self.release_item(budget, &rows[count]);
            count += 1;
        }
        let edge = rows
            .get(count)
            .map_or(Boundary::Latest, |item| Boundary::Anchor {
                id: item.id.clone(),
                position: item.position,
            });
        if over(budget) {
            let requests = self.requests.get_mut(&id).unwrap();
            let mut dropped = 0;
            while over(budget) && dropped < requests.len() {
                budget.release(1, &requests[dropped]);
                dropped += 1;
            }
            requests.drain(..dropped);
        }
        if count > 0 {
            self.item_before.insert(id.clone(), edge);
            let removed = self
                .items
                .get_mut(&id)
                .unwrap()
                .drain(..count)
                .collect::<Vec<_>>();
            for item in removed {
                self.forget_item(item);
            }
        }
    }

    pub(super) fn trim(&mut self, following: bool) {
        let reconcile = self.bytes > BYTE_LIMIT;
        let mut budget = self.budget(0, 0);
        if reconcile {
            budget.byte_limit = STREAM_TARGET;
        }
        if !budget.full() || self.turns.is_empty() {
            return;
        }
        if !following {
            let first = self.turns[0].id.clone();
            self.reserve_back(budget, Some(&first));
            return;
        }
        self.limited = true;
        self.unseen = self.unseen.max(self.through);
        let mut start = 0;
        while budget.full() && start + 1 < self.turns.len() {
            self.release_turn(&mut budget, start);
            start += 1;
        }
        self.forget_prefix(start);
        if budget.full() {
            let id = self.turns[0].id.clone();
            let rows = &self.items[&id];
            let mut count = 0;
            while budget.full() && count + 1 < rows.len() {
                let end = (count + 32).min(rows.len() - 1);
                for item in &rows[count..end] {
                    self.release_item(&mut budget, item);
                }
                count = end;
            }
            let requests = self.requests.get_mut(&id).unwrap();
            let mut dropped = 0;
            while budget.full() && dropped < requests.len() {
                budget.release(1, &requests[dropped]);
                dropped += 1;
            }
            requests.drain(..dropped);
            // Headroom alone must not remove the last activity.
            budget.byte_limit = BYTE_LIMIT;
            if budget.full() && count < rows.len() {
                self.release_item(&mut budget, &rows[count]);
                count += 1;
            }
            if count > 0 {
                let edge = rows
                    .get(count)
                    .map_or(Boundary::Latest, |item| Boundary::Anchor {
                        id: item.id.clone(),
                        position: item.position,
                    });
                self.item_before.insert(id.clone(), edge);
                let removed = self
                    .items
                    .get_mut(&id)
                    .unwrap()
                    .drain(..count)
                    .collect::<Vec<_>>();
                for item in removed {
                    self.forget_item(item);
                }
            }
        }
        self.bytes = budget.bytes;
    }

    // Plan before mutating: a rejected page must not discard visible work.
    pub(super) fn reserve_page(
        &mut self,
        entries: usize,
        bytes: usize,
        target: Option<&str>,
    ) -> bool {
        let budget = self.budget(entries, bytes);
        self.reserve_back(budget, target)
    }

    fn reserve_back(&mut self, mut budget: Budget, target: Option<&str>) -> bool {
        if !budget.full() {
            self.bytes = budget.bytes;
            return true;
        }
        self.limited = true;
        let mut end = self.turns.len();
        while budget.full() && end > 0 && Some(self.turns[end - 1].id.as_str()) != target {
            end -= 1;
            self.release_turn(&mut budget, end);
        }
        let mut start = 0;
        let mut cut = None;
        let mut drop_requests = 0;
        if budget.full()
            && let Some(id) = target
        {
            let items = &self.items[id];
            let mut keep = items.len();
            while budget.full() && keep > 1 {
                keep -= 1;
                self.release_item(&mut budget, &items[keep]);
            }
            // Preserve the first visible activity as a scroll anchor when
            // space can be reclaimed from other turns instead.
            while budget.full() && start + 1 < end {
                self.release_turn(&mut budget, start);
                start += 1;
            }
            let requests = &self.requests[id];
            while budget.full() && drop_requests < requests.len() {
                budget.release(1, &requests[drop_requests]);
                drop_requests += 1;
            }
            budget.byte_limit = BYTE_LIMIT;
            if budget.full() && keep > 0 {
                self.release_item(&mut budget, &items[0]);
                keep = 0;
            }
            if keep < items.len() {
                cut = Some((id, keep));
            }
        }
        if budget.full() {
            return false;
        }
        let removed_newer = end < self.turns.len() || cut.is_some();
        self.forget_turns(end..self.turns.len());
        self.forget_prefix(start);
        if let Some(id) = target {
            self.requests.get_mut(id).unwrap().drain(..drop_requests);
        }
        if let Some((id, keep)) = cut {
            self.truncated_items = Some(id.to_owned());
            for item in self.items.get_mut(id).unwrap().split_off(keep) {
                self.forget_item(item);
            }
        }
        self.has_newer |= removed_newer;
        self.unseen = self.unseen.max(self.through);
        self.bytes = budget.bytes;
        true
    }
}
