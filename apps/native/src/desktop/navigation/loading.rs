//! One physical read per tab. Replacing a destination invalidates its result,
//! but the running blocking task still owns the slot until it returns.
use super::*;
use conversation::{background, navigator};
use std::collections::VecDeque;

const REPLAY_LIMIT: usize = 256;

pub(in crate::desktop) enum Destination {
    Turn(navigator::Destination),
    Task(background::Origin),
}

struct Intent {
    generation: u64,
    session: String,
    epoch: String,
    archive: Option<f64>,
    position: Option<u32>,
    destination: Option<Destination>,
    reveal: Option<std::rc::Weak<message::Find>>,
    refresh: bool,
}

#[derive(Default)]
pub(in crate::desktop) struct Loading {
    pending: Option<Intent>,
    replay: Option<Replay>,
    wake: Option<Task<()>>,
    pub(in crate::desktop) behind: bool,
}

#[derive(Default)]
struct Replay {
    retry_on_error: bool,
    incomplete: bool,
    dropped_control: u32,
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
        self.wake = None;
    }

    pub(in crate::desktop) fn record(&mut self, event: &EngineEvent) {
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
        if !replay.incomplete && replay.events.len() == REPLAY_LIMIT {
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
        self.loading.cancel();
        self.conversation.navigator.begin(false);
    }

    fn history_failed(&mut self, message: String) {
        if self.loading.behind
            && let Some(history) = self.history.as_mut()
        {
            history.has_newer = true;
        }
        self.fault = Some(message);
    }

    fn reader_anchor(&self) -> Option<(u32, Pixels)> {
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
        epoch: &str,
        position: Option<u32>,
        destination: Option<Destination>,
        refresh: bool,
    ) {
        let Some(session) = self.session.clone() else {
            return;
        };
        self.loading.pending = Some(Intent {
            generation: self.generation,
            session,
            epoch: epoch.to_owned(),
            archive: self.archive.as_ref().map(|row| row.details.archived_at_ms),
            position,
            destination,
            reveal: None,
            refresh,
        });
    }
}

impl Desktop {
    pub(in crate::desktop) fn load(
        &mut self,
        key: TabId,
        position: Option<u32>,
        window: &Window,
        cx: &mut Cx,
    ) {
        self.load_destination(key, position, None, window, cx);
    }

    pub(in crate::desktop) fn load_destination(
        &mut self,
        key: TabId,
        position: Option<u32>,
        destination: Option<Destination>,
        window: &Window,
        cx: &mut Cx,
    ) {
        let Some(view) = self.tabs.get(&key).filter(|v| v.read(cx).session.is_some()) else {
            return;
        };
        view.update(cx, |tab, cx| {
            tab.loading.cancel();
            tab.conversation.navigator.begin(destination.is_some());
            tab.generation += 1;
            tab.opening = Some(tab.generation);
            tab.paging = false;
            if tab.history.is_none() {
                tab.loading.behind = false;
            }
            tab.enqueue(
                &self.model.read(cx).snapshot.epoch,
                position,
                destination,
                false,
            );
            if let Some(intent) = &mut tab.loading.pending
                && intent.position.is_some()
                && intent.destination.is_none()
            {
                intent.reveal = self
                    .search
                    .as_ref()
                    .and_then(|s| s.read(cx).reveal())
                    .map(std::rc::Rc::downgrade);
            }
        });

        self.start_history(key, window, cx);
        cx.notify();
    }

    fn start_history(&mut self, key: TabId, window: &Window, cx: &mut Cx) {
        let Some(view) = self.tabs.get(&key) else {
            return;
        };
        let Some(intent) = view.update(cx, |tab, _| tab.loading.start()) else {
            return;
        };
        if view.read(cx).history.is_none() {
            self.read_fallback_control(key, window, cx);
        }
        let engine = self.host.workspace.clone();
        let session = intent.session.clone();
        let position = intent.position;
        let origin = match &intent.destination {
            Some(Destination::Task(target)) => Some(target.address.clone()),
            _ => None,
        };
        #[cfg(feature = "driver")]
        let fail_history = if self.tab(key, cx).is_some_and(|t| t.is_side(cx)) {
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
                this.finish_history(key, intent, result, window, cx);
                this.resume_detail_tasks(key, cx);
            });
        })
        .detach();
    }

    fn finish_history(
        &mut self,
        key: TabId,
        intent: Intent,
        result: Result<History, String>,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        // An event subscription failure does not invalidate a bounded read
        // from this same local engine. Admission and answers remain offline.
        let valid = self.model.read(cx).snapshot.epoch == intent.epoch;
        let can_retry = self.submissions.read(cx).online && !self.closing();
        let abandoned = intent.reveal.as_ref().is_some_and(|request| {
            key != self.state(cx).active
                || !self.visible_find(cx)
                || !self.visible_conversation(key, cx)
                || !self
                    .search
                    .as_ref()
                    .and_then(|s| s.read(cx).reveal())
                    .is_some_and(|live| request.as_ptr() == std::rc::Rc::as_ptr(live))
        });
        let destination_valid = intent.destination.as_ref().is_none_or(|d| match d {
            Destination::Turn(turn) => self
                .tab(key, cx)
                .is_some_and(|tab| turn.valid(tab, intent.generation, cx)),
            Destination::Task(task) => task.valid(self, key, window, cx),
        });
        let Some(view) = self.tabs.get(&key) else {
            return;
        };
        let Some(replay) = view.update(cx, |tab, _| tab.loading.finish()) else {
            self.start_history(key, window, cx);
            return;
        };
        view.update(cx, |tab, _| {
            if tab.opening == Some(intent.generation) {
                tab.opening = None;
                tab.conversation.navigator.begin(false);
            }
        });

        let tab = view.read(cx);
        if !valid
            || tab.session.as_ref() != Some(&intent.session)
            || tab.archive.as_ref().map(|row| row.details.archived_at_ms) != intent.archive
        {
            cx.notify();
            return;
        }
        let current = tab.generation == intent.generation;
        let task = matches!(intent.destination, Some(Destination::Task(_)));
        // A Turn-only refresh can evict an older command from a long Turn.
        // Keep the live page instead of focusing an incomplete task result.
        let missed_task = task && replay.incomplete;
        let missing = tab.history.is_none();
        if current && (abandoned || !destination_valid || missed_task) {
            if missed_task && destination_valid {
                self.notices.show(
                    "Activity changed while opening this task. Select it again.".into(),
                    cx,
                );
            }
            // Both search and task navigation can supersede the first read.
            // A newer edit cancels the jump, not the Session's transcript.
            if missing {
                self.load(key, None, window, cx);
            } else {
                self.schedule_catch_up(key, window, cx);
                cx.notify();
            }
            return;
        }
        if current {
            if replay.retry_on_error && result.is_err() && can_retry {
                // This read began before reconnect. A valid result is usable,
                // but one failure must not strand the tab on that old read.
                if intent.refresh {
                    self.schedule_catch_up(key, window, cx);
                } else {
                    self.load_destination(key, intent.position, intent.destination, window, cx);
                }
                return;
            }
            match result {
                Ok(history) => {
                    if let Err(message) =
                        view.update(cx, |tab, _| tab.publish_history(intent, history, replay))
                    {
                        view.update(cx, |tab, _| {
                            tab.history_failed(message);
                        });
                        if view.read(cx).history.is_none() {
                            self.read_fallback_control(key, window, cx);
                        }
                        cx.notify();
                        return;
                    }
                }
                Err(error) => {
                    view.update(cx, |tab, _| {
                        tab.history_failed(error);
                    });
                    cx.notify();
                    return;
                }
            }
        }
        cx.notify();
        self.schedule_catch_up(key, window, cx);
    }

    // An overflow can complete offline, or its scheduled wake can expire
    // before we reconnect. An unchanged summary cannot fill either gap.
    pub(in crate::desktop) fn resume_incomplete_history(&mut self, window: &Window, cx: &mut Cx) {
        let pending: Vec<_> = self
            .tabs
            .iter()
            .filter_map(|(&key, tab)| {
                tab.update(cx, |tab, _| {
                    if tab.session.is_none() || (tab.history.is_some() && !tab.loading.behind) {
                        return None;
                    }
                    if let Some(read) = tab.loading.replay.as_mut() {
                        // Superseding a read discards its replay, including this flag.
                        read.retry_on_error = true;
                        return None;
                    }
                    Some((key, tab.history.is_none()))
                })
            })
            .collect();
        for (key, missing) in pending {
            if missing {
                self.load(key, None, window, cx);
            } else {
                self.schedule_catch_up(key, window, cx);
            }
        }
    }

    fn schedule_catch_up(&mut self, key: TabId, window: &Window, cx: &mut Cx) {
        let Some(tab) = self.tab(key, cx) else {
            return;
        };
        if !tab.loading.behind || !self.submissions.read(cx).online || tab.history.is_none() {
            return;
        }
        // Catch up at most once per delay, even under continuous overflow.
        // Re-read the current scroll anchor, not the original destination.
        let generation = tab.generation;
        let session = tab.session.clone();
        let epoch = self.model.read(cx).snapshot.epoch.clone();
        let archive = tab.archive.as_ref().map(|row| row.details.archived_at_ms);
        let wake = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(500))
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(view) = this.tabs.get(&key).filter(|v| {
                    let t = v.read(cx);
                    t.generation == generation
                        && t.loading.behind
                        && this.submissions.read(cx).online
                        && t.session == session
                        && this.model.read(cx).snapshot.epoch == epoch
                        && t.archive.as_ref().map(|row| row.details.archived_at_ms) == archive
                }) else {
                    return;
                };
                view.update(cx, |tab, cx| {
                    tab.enqueue(
                        &this.model.read(cx).snapshot.epoch,
                        tab.reader_anchor().map(|a| a.0),
                        None,
                        true,
                    );
                });

                this.start_history(key, window, cx);
            });
        });
        self.tabs[&key].update(cx, |tab, _| tab.loading.wake = Some(wake));
    }
}

impl Conversation {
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
            for event in events {
                history.apply_visible(
                    event,
                    intent.position.is_none() && intent.destination.is_none(),
                );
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
        let anchor = match intent.destination {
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
            None => intent.position.map(|p| (p, px(0.))),
        };
        if intent.refresh && (self.paging || anchor.is_none() != intent.position.is_none()) {
            return Ok(());
        }
        let target = if let Some((position, offset_in_item)) = anchor {
            let Some(item_ix) = history.turns.iter().position(|t| t.position == position) else {
                if !intent.refresh {
                    return Err("Could not open this turn. Select it to retry.".into());
                }
                return Ok(());
            };
            if let Some(hit) = intent.reveal.and_then(|r| r.upgrade()) {
                self.disclose_find(&history, &history.turns[item_ix], &hit);
            }
            Some(ListOffset {
                item_ix,
                offset_in_item,
            })
        } else {
            None
        };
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
        if !intent.refresh {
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
                waiting_for_background_tasks: None,
            },
        }
    }

    #[::core::prelude::v1::test]
    fn streaming_overflow_preserves_stop_and_control_catchup() {
        use bytebite_code_contracts::{ContentField, HistoryTextRef, HistoryTextValue};
        let mut loading = Loading::default();
        loading.pending = Some(request(1));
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
            loading.record(&EngineEvent {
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
                    fragment: "a".into(),
                    trim_start_bytes: 0,
                    output_dropped_bytes: None,
                },
            });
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
        let mut loading = Loading::default();
        loading.pending = Some(request(1));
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
