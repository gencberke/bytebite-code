//! One physical read per tab. Replacing a destination invalidates its result,
//! but the running blocking task still owns the slot until it returns.
use super::*;
use bytebite_code_contracts::SessionFindTarget;
use std::collections::VecDeque;

const REPLAY_LIMIT: usize = 256;
/// Fragments of a command's output can hold 64 KiB each.
const REPLAY_BYTES: usize = 2 * 1024 * 1024;

pub(in crate::desktop) enum Destination {
    Latest,
    Turn(navigator::Destination),
    Task(background::Origin),
}

/// The search result a jump is for. The search can move on before the read ends.
pub(in crate::desktop) struct Reveal {
    search: WeakEntity<SearchView>,
    find: std::rc::Weak<message::Find>,
    target: SessionFindTarget,
}

impl Reveal {
    pub(in crate::desktop) fn of(search: &Entity<SearchView>, cx: &App) -> Option<Self> {
        let view = search.read(cx);
        let find = view.reveal()?;
        Some(Self {
            search: search.downgrade(),
            find: std::rc::Rc::downgrade(find),
            target: view.target()?.clone(),
        })
    }

    fn live(&self, tab: &Conversation, cx: &App) -> bool {
        let state = tab.state(cx);
        state.active == tab.key
            && !state.conversation_replaced()
            && tab.visible_conversation(cx)
            && self.search.upgrade().is_some_and(|search| {
                let search = search.read(cx);
                search.is_find()
                    && search
                        .reveal()
                        .is_some_and(|live| self.find.as_ptr() == std::rc::Rc::as_ptr(live))
            })
    }
}

struct Intent {
    generation: u64,
    session: String,
    epoch: String,
    archive: Option<f64>,
    position: Option<u32>,
    destination: Option<Destination>,
    reveal: Option<Reveal>,
    refresh: bool,
}

#[derive(Default)]
pub(in crate::desktop) struct Loading {
    pending: Option<Intent>,
    replay: Option<Replay>,
    pub(super) forward: Option<crate::history::Forward>,
    wake: Option<Task<()>>,
    pub(in crate::desktop) behind: bool,
}

#[derive(Default)]
struct Replay {
    retry_on_error: bool,
    incomplete: bool,
    dropped_control: u32,
    /// The text of the fragments in `events`.
    bytes: usize,
    events: VecDeque<EngineEvent>,
}

impl Replay {
    fn transcript(&self) -> Option<&VecDeque<EngineEvent>> {
        (!self.incomplete).then_some(&self.events)
    }
}

impl Loading {
    fn finish(&mut self) -> Option<Replay> {
        let replay = self.replay.take().expect("a running history read");
        self.pending.is_none().then_some(replay)
    }

    fn start(&mut self) -> Option<Intent> {
        if self.replay.is_some() {
            return None;
        }
        let intent = self.pending.take()?;
        self.replay = Some(Replay::default());
        Some(intent)
    }

    fn cancel(&mut self) {
        self.pending = None;
        self.forward = None;
        self.wake = None;
    }

    pub(in crate::desktop) fn record(&mut self, event: &EngineEvent) {
        if let Some(forward) = &mut self.forward {
            forward.record(event);
        }
        let Some(replay) = &mut self.replay else {
            return;
        };
        // Once text replay is incomplete we must re-read the transcript.
        // Free its fragments immediately so they cannot evict Stop or an
        // answered request, and avoid cloning more until the next read.
        let control = |event: &EngineEvent| {
            !matches!(
                event.update,
                EngineUpdate::ContentAppended { .. } | EngineUpdate::ItemChanged { .. }
            )
        };
        if let EngineUpdate::ContentAppended { fragment, .. } = &event.update {
            replay.bytes += fragment.len();
        }
        if !replay.incomplete
            && (replay.events.len() == REPLAY_LIMIT || replay.bytes > REPLAY_BYTES)
        {
            replay.incomplete = true;
            replay.events.retain(control);
        }
        if replay.incomplete && !control(event) {
            return;
        }
        if replay.events.len() == REPLAY_LIMIT {
            replay.dropped_control = replay.events.pop_front().unwrap().sequence;
        }
        replay.events.push_back(event.clone());
    }

    pub(in crate::desktop) fn events(
        &self,
        after: u32,
    ) -> Option<impl Iterator<Item = &EngineEvent>> {
        if self
            .replay
            .as_ref()
            .is_some_and(|r| r.dropped_control > after)
        {
            return None;
        }
        Some(
            self.replay
                .iter()
                .flat_map(|r| &r.events)
                .filter(move |e| e.sequence > after),
        )
    }
}

impl Conversation {
    pub(in crate::desktop) fn cancel_loading(&mut self) {
        self.generation += 1;
        self.opening = None;
        self.paging = None;
        self.loading.cancel();
        self.conversation.navigator.begin(None);
    }

    fn history_failed(&mut self, latest: bool, message: String) {
        if self.loading.behind
            && let Some(history) = self.history.as_mut()
        {
            history.has_newer = true;
        }
        if latest {
            self.conversation.newer_failed = Some(paging::NewerFailure::Latest(message));
        } else {
            self.fault = Some(message);
        }
    }

    pub(in crate::desktop) fn reader_anchor(&self) -> Option<(u32, Pixels)> {
        let h = self.history.as_ref()?;
        if !h.has_newer && self.list.is_following_tail() {
            return None;
        }
        let top = self.list.logical_scroll_top();
        h.turns
            .get(top.item_ix)
            .map(|t| (t.position, top.offset_in_item))
    }

    fn enqueue(
        &mut self,
        position: Option<u32>,
        destination: Option<Destination>,
        reveal: Option<Reveal>,
        refresh: bool,
        cx: &App,
    ) {
        let Some(session) = self.session.clone() else {
            return;
        };
        self.loading.pending = Some(Intent {
            generation: self.generation,
            session,
            epoch: self.services.model.read(cx).snapshot.epoch.clone(),
            archive: self.archive.as_ref().map(|row| row.details.archived_at_ms),
            position,
            destination,
            reveal,
            refresh,
        });
    }

    pub(in crate::desktop) fn load(&mut self, window: &Window, cx: &mut ViewCx) {
        self.read_history(None, None, None, window, cx);
    }

    /// Shows a search result, from the loaded page when that holds it.
    pub(in crate::desktop) fn load_found(
        &mut self,
        reveal: Reveal,
        window: &Window,
        cx: &mut ViewCx,
    ) {
        if !self.reveal_loaded(&reveal, cx) {
            self.read_history(None, None, Some(reveal), window, cx);
        }
    }

    fn reveal_loaded(&mut self, reveal: &Reveal, cx: &mut ViewCx) -> bool {
        let target = &reveal.target;
        let epoch = &self.services.model.read(cx).snapshot.epoch;
        let Some(hit) = reveal.find.upgrade() else {
            return false;
        };
        let Some(index) = self
            .history
            .as_ref()
            .filter(|history| {
                !self.loading.behind
                    && Some(&history.control.session_id) == self.session.as_ref()
                    && &history.control.epoch == epoch
                    && history
                        .message(&target.turn_id, &target.position.item_id)
                        .is_some_and(|item| hit.read(item) && History::opened(item))
            })
            .and_then(|history| history.turns.iter().position(|t| t.id == target.turn_id))
        else {
            return false;
        };
        // A new generation drops what the page has decoded. Only a read that
        // still runs has to be superseded.
        if self.opening.is_some() {
            self.cancel_loading();
        }
        self.conversation.navigator.begin(None);
        if let Some(history) = self.history.take() {
            self.disclose_find(&history, &history.turns[index], &hit);
            self.history = Some(history);
        }
        self.list.set_follow_mode(FollowMode::Normal);
        // The message itself scrolls to its match once its Turn is laid out.
        let viewport = self.list.viewport_bounds();
        if !self
            .list
            .bounds_for_item(index)
            .is_some_and(|turn| turn.intersects(&viewport))
        {
            self.list.scroll_to(ListOffset {
                item_ix: index,
                offset_in_item: px(0.),
            });
        }
        self.changed(cx);
        true
    }

    pub(in crate::desktop) fn load_destination(
        &mut self,
        destination: Destination,
        window: &Window,
        cx: &mut ViewCx,
    ) {
        let position = match &destination {
            Destination::Turn(turn) => Some(turn.position),
            Destination::Task(_) | Destination::Latest => None,
        };
        self.read_history(position, Some(destination), None, window, cx);
    }

    fn read_history(
        &mut self,
        position: Option<u32>,
        destination: Option<Destination>,
        reveal: Option<Reveal>,
        window: &Window,
        cx: &mut ViewCx,
    ) {
        if self.session.is_none() {
            return;
        }
        self.loading.cancel();
        self.conversation.scroll.moved.set(false);
        self.conversation
            .navigator
            .begin(destination.as_ref().map(|target| (self.generation, target)));
        self.conversation.newer_failed = None;
        self.generation += 1;
        self.opening = Some(self.generation);
        self.paging = None;
        self.conversation.older_failed = None;
        self.conversation.older_asks = false;
        if self.history.is_none() {
            self.loading.behind = false;
        }
        self.enqueue(position, destination, reveal, false, cx);
        self.start_history(window, cx);
        self.changed(cx);
    }

    fn start_history(&mut self, window: &Window, cx: &mut ViewCx) {
        let Some(intent) = self.loading.start() else {
            return;
        };
        if self.history.is_none() {
            self.read_fallback_control(window, cx);
        }
        let engine = self.workspace.clone();
        let session = intent.session.clone();
        let position = intent.position;
        let origin = match &intent.destination {
            Some(Destination::Task(target)) => Some(target.address.clone()),
            _ => None,
        };
        let found = intent.reveal.as_ref().map(|r| r.target.clone());
        let epoch = intent.epoch.clone();
        #[cfg(feature = "driver")]
        let fail_history = if self.is_side(cx) {
            acceptance::side_history_fault()
        } else {
            acceptance::main_history_fault()
        };
        let task = tokio::task::spawn_blocking(move || {
            #[cfg(feature = "driver")]
            if fail_history {
                return Err("The transcript could not be read.".to_owned());
            }
            if let Some(origin) = origin {
                return History::jump_item(
                    &engine,
                    &session,
                    &origin.epoch,
                    &origin.turn,
                    &origin.item,
                );
            }
            if let Some(found) = found {
                return History::jump_message(
                    &engine,
                    &session,
                    &epoch,
                    &found.turn_id,
                    &found.position.item_id,
                );
            }
            match position {
                None => History::load(&engine, &session),
                Some(at) => History::jump(&engine, &session, at),
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await.map_err(|e| e.to_string()).and_then(|x| x);
            // Exercise delayed reads without blocking the engine or the window.
            #[cfg(feature = "driver")]
            drop(
                acceptance::HISTORY
                    .acquire()
                    .await
                    .expect("driver history gate"),
            );
            let _ = this.update_in(cx, |this, window, cx| {
                this.finish_history(intent, result, window, cx);
                cx.emit(Event::HistoryRead);
            });
        })
        .detach();
    }

    fn finish_history(
        &mut self,
        intent: Intent,
        result: Result<History, String>,
        window: &mut Window,
        cx: &mut ViewCx,
    ) {
        // An event subscription failure does not invalidate a bounded read
        // from this same local engine. Admission and answers remain offline.
        let valid = self.services.model.read(cx).snapshot.epoch == intent.epoch;
        let can_retry = self.services.submissions.read(cx).online && !self.closing(cx);
        let abandoned = intent
            .reveal
            .as_ref()
            .is_some_and(|reveal| !reveal.live(self, cx));
        let destination_valid = intent.destination.as_ref().is_none_or(|d| match d {
            Destination::Latest => true,
            Destination::Turn(turn) => turn.valid(self, intent.generation, cx),
            Destination::Task(task) => task.valid(self, window, cx),
        });
        // The engine can answer between a thumb move and the next paint.
        // Even then the still-visible page belongs to the reader.
        if self.conversation.scroll.moved.get() {
            self.cancel_turn_jump();
        }
        let Some(replay) = self.loading.finish() else {
            self.start_history(window, cx);
            return;
        };
        if self.opening == Some(intent.generation) {
            self.opening = None;
            self.conversation.navigator.begin(None);
        }
        if !valid
            || self.session.as_ref() != Some(&intent.session)
            || self.archive.as_ref().map(|row| row.details.archived_at_ms) != intent.archive
        {
            self.changed(cx);
            return;
        }
        let current = self.generation == intent.generation;
        let task = matches!(intent.destination, Some(Destination::Task(_)));
        // A Turn-only refresh can evict an older command from a long Turn.
        // Keep the live page instead of focusing an incomplete task result.
        let missed_task = task && replay.incomplete;
        if current && (abandoned || !destination_valid || missed_task) {
            if missed_task && destination_valid {
                self.services.notices.show(
                    "Activity changed while opening this task. Select it again.".into(),
                    cx,
                );
            }
            // Both search and task navigation can supersede the first read.
            // A newer edit cancels the jump, not the Session's transcript.
            if self.history.is_none() {
                self.load(window, cx);
            } else {
                self.schedule_catch_up(window, cx);
                self.changed(cx);
            }
            return;
        }
        if current {
            if replay.retry_on_error && result.is_err() && can_retry {
                // This read began before reconnect. A valid result is usable,
                // but one failure must not strand the tab on that old read.
                if intent.refresh {
                    self.schedule_catch_up(window, cx);
                } else {
                    self.read_history(
                        intent.position,
                        intent.destination,
                        intent.reveal,
                        window,
                        cx,
                    );
                }
                return;
            }
            let latest = matches!(intent.destination, Some(Destination::Latest));
            match result {
                Ok(history) => {
                    if let Err(message) = self.publish_history(intent, history, replay) {
                        self.history_failed(latest, message);
                        if self.history.is_none() {
                            self.read_fallback_control(window, cx);
                        }
                        self.changed(cx);
                        return;
                    }
                }
                Err(error) => {
                    self.history_failed(latest, error);
                    self.changed(cx);
                    return;
                }
            }
        }
        self.changed(cx);
        self.schedule_catch_up(window, cx);
    }

    // An overflow can complete offline, or its scheduled wake can expire
    // before we reconnect. An unchanged summary cannot fill either gap.
    pub(in crate::desktop) fn resume_incomplete_history(
        &mut self,
        window: &Window,
        cx: &mut ViewCx,
    ) {
        if self.session.is_none() || (self.history.is_some() && !self.loading.behind) {
            return;
        }
        if let Some(read) = self.loading.replay.as_mut() {
            // Superseding a read discards its replay, including this flag.
            read.retry_on_error = true;
        } else if self.history.is_none() {
            self.load(window, cx);
        } else {
            self.schedule_catch_up(window, cx);
        }
    }

    /// An explicit retry, without moving a reader to the end or superseding
    /// an in-flight navigation. A second failure never starts a retry loop.
    pub(super) fn retry_children(&mut self, window: &Window, cx: &mut ViewCx) {
        if self.history.is_some()
            && self.opening.is_none()
            && self.paging.is_none()
            && self.loading.replay.is_none()
            && self.loading.pending.is_none()
            && self.services.submissions.read(cx).online
            && !self.closing(cx)
        {
            let anchor = self.reader_anchor().map(|(position, _)| position);
            self.enqueue(anchor, None, None, true, cx);
            self.start_history(window, cx);
        }
    }

    fn schedule_catch_up(&mut self, window: &Window, cx: &mut ViewCx) {
        if !self.loading.behind
            || !self.services.submissions.read(cx).online
            || self.history.is_none()
        {
            return;
        }
        // Catch up at most once per delay, even under continuous overflow.
        // Re-read the current scroll anchor, not the original destination.
        let generation = self.generation;
        let session = self.session.clone();
        let epoch = self.services.model.read(cx).snapshot.epoch.clone();
        let archive = self.archive.as_ref().map(|row| row.details.archived_at_ms);
        self.loading.wake = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(500))
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.generation != generation
                    || !this.loading.behind
                    || !this.services.submissions.read(cx).online
                    || this.session != session
                    || this.services.model.read(cx).snapshot.epoch != epoch
                    || this.archive.as_ref().map(|row| row.details.archived_at_ms) != archive
                {
                    return;
                }
                let anchor = this.reader_anchor().map(|a| a.0);
                this.enqueue(anchor, None, None, true, cx);
                this.start_history(window, cx);
            });
        }));
    }

    fn publish_history(
        &mut self,
        intent: Intent,
        mut history: History,
        replay: Replay,
    ) -> Result<(), String> {
        if history.control.epoch != intent.epoch
            || history.control.session_id != intent.session
            || history.control.summary.id != intent.session
            || history
                .control
                .summary
                .archive
                .as_ref()
                .map(|a| a.archived_at_ms)
                != intent.archive
        {
            return Err("The session changed. Reopen it to load history.".into());
        }
        // A control read is later than the individual transcript reads. It
        // cannot prove coverage of a gap in an earlier collection.
        let transcript = replay.transcript();
        if let Some(events) = transcript {
            let reading = intent.position.or_else(|| {
                if let Some(Destination::Turn(turn)) = &intent.destination {
                    return Some(turn.position);
                }
                if let Some(reveal) = &intent.reveal {
                    return history
                        .turns
                        .iter()
                        .find(|turn| turn.id == reveal.target.turn_id)
                        .map(|turn| turn.position);
                }
                if let Some(Destination::Task(task)) = &intent.destination {
                    return task.position(&history);
                }
                None
            });
            for event in events {
                history.apply_visible(event, reading);
            }
        } else {
            // Even control events can overflow. Do not replace a newer
            // Turn with stale controls or revive an answered request.
            if history.control.sequence < replay.dropped_control {
                let Some(current) = self.control().filter(|c| {
                    c.epoch == intent.epoch
                        && c.session_id == intent.session
                        && c.sequence >= replay.dropped_control
                }) else {
                    return Err("Session controls changed while opening history. Try again.".into());
                };
                history.control.clone_from(current);
            }
            for event in &replay.events {
                crate::history::control_event(&mut history.control, event);
            }
        }
        let latest = matches!(intent.destination, Some(Destination::Latest));
        let anchor = match intent.destination {
            Some(Destination::Latest) => None,
            Some(Destination::Turn(turn)) => {
                if !turn.accepts(&history) {
                    return Err("Could not open this turn. Select it to retry.".into());
                }
                self.conversation.navigator.choose(turn.position);
                Some((turn.position, px(0.)))
            }
            Some(Destination::Task(task)) => {
                let position = task
                    .position(&history)
                    .ok_or("The original task activity is unavailable.")?;
                self.reveal_task(task, position);
                Some((position, px(0.)))
            }
            None if intent.refresh => self.reader_anchor(),
            None => match &intent.reveal {
                Some(reveal) => {
                    let turn = history
                        .turns
                        .iter()
                        .find(|turn| turn.id == reveal.target.turn_id)
                        .ok_or("Could not open this message. Search again.")?;
                    Some((turn.position, px(0.)))
                }
                None => intent.position.map(|p| (p, px(0.))),
            },
        };
        if intent.refresh
            && (self.paging.is_some() || anchor.is_none() != intent.position.is_none())
        {
            return Ok(());
        }
        let target = if let Some((position, offset_in_item)) = anchor {
            let Some(item_ix) = history.turns.iter().position(|t| t.position == position) else {
                if !intent.refresh {
                    return Err("Could not open this turn. Select it to retry.".into());
                }
                return Ok(());
            };
            if let Some(hit) = intent.reveal.and_then(|r| r.find.upgrade()) {
                self.disclose_find(&history, &history.turns[item_ix], &hit);
            }
            Some(ListOffset {
                item_ix,
                offset_in_item,
            })
        } else {
            None
        };
        if intent.refresh
            && let Some(target) = target
        {
            // A refreshed page can start on a different day or lose its
            // paging notice while retaining the same visible Turn.
            let shift = self.list.logical_scroll_top().item_ix as i64 - target.item_ix as i64;
            self.conversation.page.preserve(&self.list, &history, shift);
        } else {
            // A deliberate jump or a new Session owns its new position.
            self.conversation.page = Default::default();
            self.conversation.scroll = std::rc::Rc::new(PageScroll {
                page: self.conversation.scroll.page.wrapping_add(1),
                ..Default::default()
            });
        }
        self.list.reset(history.turns.len());
        if let Some(target) = target {
            self.list.set_follow_mode(FollowMode::Normal);
            self.list.scroll_to(target);
        } else {
            self.list.set_follow_mode(FollowMode::Tail);
            self.list.scroll_to_end();
        }
        self.loading.behind = transcript.is_none();
        if let Some(entry) = &mut self.archive {
            // A gap can hide a new archive with the same wall-clock time.
            // Only a newly published history can rebind its Restore action.
            entry.epoch.clone_from(&history.control.epoch);
            entry.observed = history.control.sequence;
        }
        self.install_history(history);
        self.conversation.newer_failed = None;
        self.conversation.newer_blocked = None;
        // A send can begin this read. Its receipt owns the composer error,
        // in either order of completion.
        if !intent.refresh && !latest {
            self.fault = None;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(generation: u64) -> Intent {
        Intent {
            generation,
            session: "session".into(),
            epoch: "epoch".into(),
            archive: None,
            position: Some(generation as u32),
            destination: None,
            reveal: None,
            refresh: false,
        }
    }

    fn event(sequence: u32) -> EngineEvent {
        EngineEvent {
            sequence,
            update: EngineUpdate::SessionControlChanged {
                session_id: "session".into(),
                runtime_present: true,
                has_background_tasks: None,
                has_background_agents: None,
                waiting_for_background_tasks: None,
            },
        }
    }

    fn fragment(sequence: u32, text: &str) -> EngineEvent {
        use bytebite_code_contracts::{ContentField, HistoryTextRef, HistoryTextValue};
        EngineEvent {
            sequence,
            update: EngineUpdate::ContentAppended {
                session_id: "session".into(),
                item_id: "reply".into(),
                field: ContentField::Text,
                previous_revision: (sequence - 1).to_string(),
                value: HistoryTextValue {
                    preview: "a".into(),
                    complete: false,
                    byte_length: sequence.to_string(),
                    text_ref: HistoryTextRef {
                        id: "text".into(),
                        revision: sequence.to_string(),
                    },
                },
                fragment: text.into(),
                trim_start_bytes: 0,
                output_dropped_bytes: None,
            },
        }
    }

    #[::core::prelude::v1::test]
    fn large_fragments_end_a_replay_before_their_number_does() {
        let mut loading = Loading {
            pending: Some(request(1)),
            ..Default::default()
        };
        loading.start().unwrap();
        loading.record(&event(1));
        let piece = "a".repeat(64 * 1024);
        let whole = (REPLAY_BYTES / piece.len()) as u32;
        for n in 0..whole {
            loading.record(&fragment(2 + n, &piece));
        }
        let replay = loading.replay.as_ref().unwrap();
        assert_eq!(replay.transcript().unwrap().len(), 1 + whole as usize);
        loading.record(&fragment(2 + whole, &piece));
        loading.record(&event(3 + whole));
        // The text is read again; what a Stop or an approval needs stays.
        let kept: Vec<_> = loading.events(0).unwrap().map(|e| e.sequence).collect();
        assert_eq!(kept, [1, 3 + whole]);
        assert!(loading.finish().unwrap().transcript().is_none());
    }

    #[::core::prelude::v1::test]
    fn streaming_overflow_preserves_stop_and_control_catchup() {
        let mut loading = Loading {
            pending: Some(request(1)),
            ..Default::default()
        };
        loading.start().unwrap();
        let mut stopped = event(10);
        if let EngineUpdate::SessionControlChanged {
            runtime_present, ..
        } = &mut stopped.update
        {
            *runtime_present = false;
        }
        loading.record(&stopped);
        for sequence in 11..=1035 {
            loading.record(&fragment(sequence, "a"));
        }
        let mut updates = loading
            .events(9)
            .expect("only transcript deltas were dropped");
        assert_eq!(updates.next(), Some(&stopped));
        drop(updates);
        let replay = loading.finish().unwrap();
        assert!(replay.transcript().is_none());
    }

    #[::core::prelude::v1::test]
    fn repeated_overflow_keeps_the_read_and_never_replays_a_partial_transcript() {
        let mut loading = Loading::default();
        for generation in 1..=3 {
            loading.pending = Some(request(generation));
            assert_eq!(loading.start().unwrap().generation, generation);
            let base = generation as u32 * 1000;
            for n in 1..=768 {
                loading.record(&event(base + n));
                assert!(loading.start().is_none());
            }
            assert!(loading.events(base + 511).is_none());
            let covered: Vec<_> = loading
                .events(base + 512)
                .unwrap()
                .map(|e| e.sequence)
                .collect();
            assert_eq!(covered, (base + 513..=base + 768).collect::<Vec<_>>());
            let completed = loading
                .finish()
                .expect("publish the snapshot even after overflow");
            assert!(completed.transcript().is_none());
        }
        loading.pending = Some(request(4));
        loading.start().unwrap();
        loading.record(&event(4001));
        let ready = loading.finish().unwrap();
        assert_eq!(ready.transcript().unwrap().front().unwrap().sequence, 4001);
    }

    #[::core::prelude::v1::test]
    fn newest_jump_waits_for_the_running_read_and_cancellation_drops_the_queue() {
        let mut loading = Loading {
            pending: Some(request(1)),
            ..Default::default()
        };
        loading.start().unwrap();
        for generation in 2..=100 {
            loading.pending = Some(request(generation));
            assert!(loading.start().is_none());
        }
        assert!(loading.finish().is_none());
        assert_eq!(loading.start().unwrap().position, Some(100));
        loading.pending = Some(request(101));
        loading.cancel();
        assert!(loading.start().is_none());
        loading.finish().unwrap();
        assert!(loading.start().is_none());
        assert_eq!(loading.events(0).unwrap().count(), 0);
    }
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod find_tests {
    use super::*;
    use crate::desktop::test_window::on_a_window;
    use ::core::prelude::v1::test;
    use bytebite_code_contracts::SessionFindPosition;

    #[test]
    fn a_latest_read_and_a_delivery_keep_their_own_failures_in_either_order() {
        on_a_window(
            "desktop::conversation::loading::find_tests::a_latest_read_and_a_delivery_keep_their_own_failures_in_either_order",
            |shown| {
                shown.work(1);
                for receipt_first in [true, false] {
                    for accepted in [false, true] {
                        shown.act(|this, window, cx| {
                            let active = this.state(cx).active;
                            this.tabs[&active].update(cx, |tab, cx| {
                                let page = tab.history.as_ref().unwrap();
                                let fresh = History::fixture(
                                    page.control.clone(),
                                    page.turns[0].clone(),
                                    page.items["turn"][0].clone(),
                                );
                                tab.history.as_mut().unwrap().has_newer = true;
                                tab.list.set_follow_mode(FollowMode::Normal);
                                tab.enqueue(None, Some(Destination::Latest), None, false, cx);
                                let intent = tab.loading.start().unwrap();
                                let receipt = serde_json::from_value(serde_json::json!({
                                    "commandId":"sent","accepted":accepted,"sessionId":"one",
                                    "error":if accepted { None } else { Some("Message refused") }
                                }))
                                .unwrap();
                                let deliver =
                                    |tab: &mut Conversation,
                                     window: &mut Window,
                                     cx: &mut ViewCx| {
                                        let next = edits::Opened {
                                            editor: tab.editor.clone(),
                                            draft: tab.draft.clone(),
                                            uncertain: false,
                                        };
                                        tab.install_delivery(next, &receipt, true, window, cx);
                                    };
                                if receipt_first {
                                    deliver(tab, window, cx);
                                }
                                let read = if accepted {
                                    Err("Read failed".into())
                                } else {
                                    Ok(fresh)
                                };
                                tab.finish_history(intent, read, window, cx);
                                if !receipt_first {
                                    deliver(tab, window, cx);
                                }
                                assert_eq!(
                                    tab.fault.as_deref(),
                                    (!accepted).then_some("Message refused")
                                );
                                assert_eq!(
                                    tab.conversation
                                        .newer_failed
                                        .as_ref()
                                        .map(paging::NewerFailure::message),
                                    accepted.then_some("Read failed")
                                );
                                assert_eq!(tab.history.as_ref().unwrap().has_newer, accepted);
                                assert_eq!(tab.list.is_following_tail(), !accepted);
                            });
                        });
                    }
                }
            },
        );
    }

    #[test]
    fn a_thumb_move_cancels_the_latest_read_even_before_paint_or_release() {
        use gpui_base::ScrollbarHandle;
        on_a_window(
            "desktop::conversation::loading::find_tests::a_thumb_move_cancels_the_latest_read_even_before_paint_or_release",
            |shown| {
                shown.work(1);
                shown.act(|this, window, cx| {
                    let active = this.state(cx).active;
                    this.tabs[&active].update(cx, |tab, cx| {
                        let page = tab.history.as_mut().unwrap();
                        page.has_newer = true;
                        let mut last = page.turns[0].clone();
                        last.position = 9;
                        page.control.latest_turn = Some(last.clone());
                        let latest = History::fixture(
                            page.control.clone(),
                            last,
                            page.items["turn"][0].clone(),
                        );
                        tab.list.set_follow_mode(FollowMode::Normal);
                        let handle = HistoryScroll {
                            list: tab.list.clone(),
                            first: page.turns[0].position,
                            last: 9,
                            newer: true,
                            seek: std::rc::Rc::new(Seek {
                                scroll: tab.conversation.scroll.clone(),
                                ..Default::default()
                            }),
                        };
                        // Hold the physical read slot so the test controls its completion.
                        tab.loading.replay = Some(Replay::default());
                        tab.jump_latest(window, cx);
                        assert!(tab.loading.finish().is_none());
                        let intent = tab.loading.start().unwrap();
                        let height = handle.viewport_bounds().size.height;
                        assert!(height > px(0.));
                        handle.start_drag();
                        handle.set_offset(point(px(0.), -height * 4.5));
                        tab.finish_history(intent, Ok(latest), window, cx);
                        assert_eq!(tab.history.as_ref().unwrap().turns[0].position, 1);
                        assert!(tab.opening.is_none());
                        assert!(!tab.list.is_following_tail());
                        assert_eq!(handle.seek.released(), None);
                        handle.end_drag();
                        assert_eq!(handle.seek.released(), Some(0.5));
                    });
                });
            },
        );
    }

    #[test]
    fn a_hit_on_the_loaded_page_is_shown_without_reading_history_again() {
        on_a_window(
            "desktop::conversation::loading::find_tests::a_hit_on_the_loaded_page_is_shown_without_reading_history_again",
            |shown| {
                shown.work(1);
                shown.act(|this, window, cx| {
                    let active = this.state(cx).active;
                    this.tabs[&active].update(cx, |tab, cx| {
                        let mut target = SessionFindTarget {
                            turn_id: "turn".into(),
                            position: SessionFindPosition {
                                item_id: "reply".into(),
                                occurrence: 0,
                            },
                            text_ref: tab.history.as_ref().unwrap().items["turn"][0]
                                .text
                                .text_ref
                                .clone(),
                            index: 0,
                        };
                        let mut find = |target: &SessionFindTarget, tab: &mut Conversation| {
                            let hit = crate::search::found(target.clone(), "reply");
                            let reveal = Reveal {
                                search: WeakEntity::new_invalid(),
                                find: std::rc::Rc::downgrade(&hit),
                                target: target.clone(),
                            };
                            tab.load_found(reveal, window, cx);
                        };
                        let generation = tab.generation;
                        find(&target, tab);
                        assert!(tab.opening.is_none());
                        assert_eq!(tab.generation, generation);
                        assert!(tab.history.is_some());

                        // A reply that grows keeps its mark, but a jump has to
                        // wait for the text the search read.
                        let hit = crate::search::found(target.clone(), "reply");
                        let history = tab.history.as_mut().unwrap();
                        let item = &mut history.items.get_mut("turn").unwrap()[0];
                        let revision =
                            std::mem::replace(&mut item.text.text_ref.revision, "2".into());
                        assert!(hit.matches(item) && !hit.read(item));
                        item.text.text_ref.revision = revision;

                        // An Item above the loaded ones has to be read.
                        target.position.item_id = "earlier".into();
                        find(&target, tab);
                        assert!(tab.opening.is_some());
                    });
                });
            },
        );
    }
}
