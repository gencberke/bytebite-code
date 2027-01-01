//! Native session search palette and find-in-session bar.
//!
//! Mirrors the beta desktop's `SessionSearch` screen and `SessionFind` bar:
//! `apps/desktop/src/screens/session-search.tsx`,
//! `apps/desktop/src/components/session-search/*`,
//! `apps/desktop/src/app/use-session-search.ts` and
//! `apps/desktop/src/app/use-session-find.ts`.
//!
//! The engine answers every search: `search_sessions` for the palette and
//! `find_in_session` for an open Session. Blocking engine calls run on
//! `tokio::task::spawn_blocking`; each request carries a generation ticket and
//! holds a GPUI `Task` that is dropped when a newer request supersedes it, so a
//! stale answer can never overwrite newer state. Dropping it also stops the
//! engine call at its next check.
//!
//! `SearchView::new` takes `session: None` for the palette (Sessions, messages
//! and actions) and `Some(id)` for the in-Session Find bar. The host wraps the
//! returned view in its modal and handles the emitted [`SearchEvent`]s.

use std::{
    ops::Range,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use bytebite_code_contracts::{
    MessageAuthor, SearchRange, SessionFindPosition, SessionFindQuery, SessionMessageMatch,
    SessionSearchQuery, SessionSearchResults,
};
use bytebite_code_native_client::workspace_access::LocalWorkspace;
use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, Div, Entity, EventEmitter, FontWeight,
    HighlightStyle, InteractiveElement as _, IntoElement, KeyBinding, ParentElement as _, Render,
    Role, ScrollHandle, SharedString, Stateful, StatefulInteractiveElement as _, Styled,
    StyledText, Task, Window, actions, div, prelude::FluentBuilder as _, px,
};
use gpui_component::{
    Sizable as _, Size,
    input::{Input, InputEvent, InputState},
};
use tokio::sync::Semaphore;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use crate::theme::Palette;
mod commands;
mod computers;
pub use computers::PeerChoice;
mod context;
mod rows;
pub use commands::PaletteAction;
use commands::Spec;
pub use context::{Picks, SearchContext};
use rows::{key_hint, mark};

/// The panel's maximum width (`max-w-xl` in the beta palette).
const MAX_PANEL_WIDTH: f32 = 576.0;
/// The results list's maximum height (`max-h-96` in the beta palette).
const MAX_LIST_HEIGHT: f32 = 384.0;
/// The longest query the beta accepts, in characters.
const MAX_QUERY_CHARS: usize = 200;
/// How long the palette waits before reading the engine after a keystroke.
const PALETTE_DEBOUNCE: Duration = Duration::from_millis(120);
/// How long the Find bar waits before reading the engine after a keystroke.
const FIND_DEBOUNCE: Duration = Duration::from_millis(100);
/// A streaming reply is counted again at most this often, as in the beta.
const FIND_REFRESH: Duration = Duration::from_millis(250);
/// How many remembered palette picks the beta keeps.
const MAX_PICKS: usize = 50;

actions!(bytebite_search_view, [Dismiss, SelectPrevious, SelectNext]);

/// The key context that carries the palette's list navigation while the
/// input keeps text editing, selection and IME handling.
struct KeysBound;
impl gpui::Global for KeysBound {}
const KEY_CONTEXT: &str = "ByteBiteSearchView";

/// What the host does after the view reports a choice.
#[derive(Clone, Debug, PartialEq)]
pub enum SearchEvent {
    /// Escape or the Find bar's close button.
    Close,
    /// The host must unmount any previous marked text, even for an empty result.
    ClearReveal,
    /// A Session was chosen, or a message in it.
    Open {
        session_id: String,
        /// The palette stays a palette until the host admits this result.
        hit: Option<Box<bytebite_code_contracts::SessionFindResults>>,
    },
    OpenPeer(Box<PeerChoice>),
    Run(PaletteAction),
}

/// The native search panel. `session == None` is the search-and-actions
/// palette; `session == Some(id)` is the Find bar for that Session.
pub struct SearchView {
    engine: LocalWorkspace,
    remote: crate::remote::Remote,
    computers: Vec<computers::Computer>,
    remote_reads: std::sync::Arc<tokio::sync::Semaphore>,
    inventory: Option<Task<()>>,
    discovering: bool,
    inventory_failed: bool,
    presentation: u64,
    pending_slot: Option<Slot>,
    session: Option<String>,
    palette: Palette,
    input: Entity<InputState>,
    query: String,
    generation: u64,
    palette_state: PaletteState,
    missing: bool,
    opening: bool,
    find_status: FindStatus,
    find_selected: Option<SessionFindPosition>,
    reveal: Option<std::rc::Rc<crate::message::Find>>,
    yielded: bool,
    selected: Option<(usize, usize)>,
    slot_groups: Vec<Vec<Slot>>,
    row_flat: Vec<Vec<Option<usize>>>,
    scroll_handle: ScrollHandle,
    context: SearchContext,
    preview: Option<Task<()>>,
    partial: bool,
    search_task: Option<Task<()>>,
    find_task: Option<Task<()>>,
    /// The conversation changed since Find last read it.
    find_stale: bool,
    refresh: Option<Task<()>>,
    open_task: Option<Task<()>>,
    _subscriptions: Vec<gpui::Subscription>,
}

#[derive(Clone, Debug)]
enum PaletteState {
    Searching,
    Error,
    Refused,
    Ready(SessionSearchResults),
}

#[derive(Clone, Debug, PartialEq)]
enum FindStatus {
    Idle,
    Searching,
    Error,
    Missing,
    Ready { current: u32, total: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Action(usize),
    Session(Option<usize>, usize),
    Message(Option<usize>, usize),
    Retry,
    Disabled,
}

// Keep an explicit choice, even Retry. Only offer Retry as the default
// once no outstanding read can still produce a result.
fn palette_selection(
    groups: &[Vec<Slot>],
    wanted: Option<Slot>,
    pending: bool,
) -> Option<(usize, usize)> {
    let mut fallback = None;
    for (section, group) in groups.iter().enumerate() {
        for (row, &slot) in group.iter().enumerate() {
            if slot == Slot::Disabled {
                continue;
            }
            if Some(slot) == wanted {
                return Some((section, row));
            }
            if !pending || slot != Slot::Retry {
                fallback.get_or_insert((section, row));
            }
        }
    }
    fallback
}

struct ActionMatch {
    index: usize,
    label_matches: Vec<Range<usize>>,
}

struct PaletteModel {
    groups: Vec<BuiltGroup>,
    empty: Option<String>,
    pending: bool,
}

struct BuiltGroup {
    heading: Option<&'static str>,
    rows: Vec<BuiltRow>,
    slots: Vec<Slot>,
}

enum BuiltRow {
    Action {
        action: usize,
        matches: Vec<Range<usize>>,
    },
    Session {
        owner: Option<usize>,
        index: usize,
        title: String,
        matches: Vec<Range<usize>>,
        time: String,
    },
    Message {
        owner: Option<usize>,
        index: usize,
        snippet: String,
        matches: Vec<Range<usize>>,
        author: MessageAuthor,
        time: String,
    },
    Status {
        text: String,
    },
    Retry,
}

impl BuiltRow {
    fn slot(&self) -> Slot {
        match self {
            Self::Action { action, .. } => Slot::Action(*action),
            Self::Session { owner, index, .. } => Slot::Session(*owner, *index),
            Self::Message { owner, index, .. } => Slot::Message(*owner, *index),
            Self::Status { .. } => Slot::Disabled,
            Self::Retry => Slot::Retry,
        }
    }
}

// One short-lived result per opened row.
#[allow(clippy::large_enum_variant)]
enum OpenOutcome {
    Opened {
        session_id: String,
        hit: bytebite_code_contracts::SessionFindResults,
    },
    Missing,
}

impl SearchView {
    pub fn new(
        engine: LocalWorkspace,
        remote: crate::remote::Remote,
        context: SearchContext,
        session: Option<String>,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = if session.is_some() {
            "Find in session"
        } else {
            "Search sessions, or type > for actions"
        };
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let subscriptions = vec![cx.subscribe_in(&input, window, Self::on_input_event)];
        let mut view = Self {
            engine,
            remote,
            computers: Vec::new(),
            remote_reads: std::sync::Arc::new(tokio::sync::Semaphore::new(
                crate::peer::ActivityInventory::MAX_COMPUTERS,
            )),
            inventory: None,
            discovering: false,
            inventory_failed: false,
            presentation: 0,
            pending_slot: None,
            session,
            palette,
            input,
            query: String::new(),
            generation: 0,
            palette_state: PaletteState::Searching,
            missing: false,
            opening: false,
            find_status: FindStatus::Idle,
            find_selected: None,
            reveal: None,
            yielded: false,
            selected: None,
            slot_groups: Vec::new(),
            row_flat: Vec::new(),
            scroll_handle: ScrollHandle::new(),
            context,
            preview: None,
            partial: false,
            search_task: None,
            find_task: None,
            find_stale: false,
            refresh: None,
            open_task: None,
            _subscriptions: subscriptions,
        };
        view.bind_keys(cx);
        if view.session.is_none() {
            view.discovering = true;
            view.watch_computers(cx);
            view.start_palette_search(true, window, cx);
        }
        view.input.update(cx, |state, cx| state.focus(window, cx));
        view
    }

    pub fn focused(&self, window: &Window, cx: &gpui::App) -> bool {
        use gpui::Focusable as _;
        self.input.focus_handle(cx).is_focused(window)
    }

    pub fn select_query(&self, window: &mut Window, cx: &mut App) {
        self.input.update(cx, |state, cx| {
            if !state.is_composing() {
                state.focus(window, cx);
                state.select_all(window, cx);
            }
        });
    }

    /// Restore focus after revealing a result without changing the selection.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.input.update(cx, |state, cx| state.focus(window, cx));
    }

    fn bind_keys(&self, cx: &mut Context<Self>) {
        if cx.has_global::<KeysBound>() {
            return;
        }
        cx.set_global(KeysBound);
        cx.bind_keys([
            KeyBinding::new("escape", Dismiss, Some(KEY_CONTEXT)),
            KeyBinding::new("up", SelectPrevious, Some(KEY_CONTEXT)),
            KeyBinding::new("down", SelectNext, Some(KEY_CONTEXT)),
        ]);
    }

    fn on_input_event(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => {
                let raw = self.input.read(cx).value().to_string();
                let query = clamp_query(&raw);
                if query != raw {
                    self.input.update(cx, |state, cx| {
                        state.set_value(query.clone(), window, cx);
                    });
                }
                if self.query != query {
                    self.apply_query(query, window, cx);
                }
            }
            InputEvent::PressEnter { shift, .. } => {
                if self.session.is_some() {
                    self.confirm_find(*shift, window, cx);
                } else if !self.opening {
                    self.activate_selected(window, cx);
                }
            }
            _ => {}
        }
    }

    fn apply_query(&mut self, query: String, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_reveal(cx);
        self.query = query;
        self.selected = None;
        self.missing = false;
        self.opening = false;
        self.open_task = None;
        if self.session.is_some() {
            self.find_selected = None;
            if self.query.trim().is_empty() {
                self.generation = self.generation.wrapping_add(1);
                self.find_task = None;
                self.find_status = FindStatus::Idle;
                cx.notify();
            } else {
                self.find_status = FindStatus::Searching;
                self.spawn_find(0, FIND_DEBOUNCE, window, cx);
            }
        } else {
            self.start_palette_search(true, window, cx);
        }
    }

    // MARK: Palette search

    fn start_palette_search(
        &mut self,
        clear_missing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.generation = self.generation.wrapping_add(1);
        let ticket = self.generation;
        self.search_task = None;
        self.preview = None;
        self.partial = false;
        self.search_computers(cx);
        self.pending_slot = None;
        self.slot_groups.clear();
        self.selected = None;
        if clear_missing {
            self.missing = false;
        }
        let query = self.query.clone();
        if asks_for_actions(&query) {
            // Actions answer from the static command list; no engine read.
            self.palette_state = PaletteState::Searching;
            cx.notify();
            return;
        }
        self.palette_state = PaletteState::Searching;
        cx.notify();

        let engine = self.engine.clone();
        let input = SessionSearchQuery {
            active_session_id: self.context.active.clone(),
            picked_session_id: self.context.picks.get(&query),
            query: query.clone(),
        };
        if !query.trim().is_empty() {
            let preview = input.clone();
            let reader = engine.clone();
            self.preview = Some(cx.spawn_in(window, async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(260))
                    .await;
                if !this
                    .update_in(cx, |v, _, _| {
                        v.generation == ticket && matches!(v.palette_state, PaletteState::Searching)
                    })
                    .unwrap_or(false)
                {
                    return;
                }
                let Ok(mut results) =
                    run_blocking(move || reader.search_session_titles(preview)).await
                else {
                    return;
                };
                let _ = this.update_in(cx, |v, _, cx| {
                    if v.generation != ticket
                        || !matches!(v.palette_state, PaletteState::Searching)
                        || results.epoch != v.context.epoch
                    {
                        return;
                    }
                    v.context.retain_listed(&mut results);
                    if !results.sessions.is_empty() {
                        v.partial = true;
                        v.palette_state = PaletteState::Ready(results);
                        cx.notify();
                    }
                });
            }));
        }
        let delay = if query.trim().is_empty() {
            Duration::ZERO
        } else {
            PALETTE_DEBOUNCE
        };
        let task = cx.spawn_in(window, async move |this, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let current = this
                .update_in(cx, |view, _, _| view.generation == ticket)
                .unwrap_or(false);
            if !current {
                return;
            }
            let result = run_replaceable(&PALETTE_READ, move |cancelled| {
                engine.search_sessions_until_cancelled(input, cancelled)
            })
            .await;
            let _ = this.update_in(cx, |view, _, cx| {
                if view.generation != ticket {
                    return;
                }
                view.preview = None;
                view.partial = false;
                let slot = view.selected_slot();
                let preview_id = match slot {
                    Some(Slot::Session(None, i)) => view
                        .results(None)
                        .and_then(|p| p.sessions.get(i))
                        .map(|s| s.session_id.clone()),
                    _ => None,
                };
                view.slot_groups.clear();
                view.palette_state = match result {
                    Ok(mut results) if results.epoch == view.context.epoch => {
                        view.context.retain_listed(&mut results);
                        PaletteState::Ready(results)
                    }
                    _ => PaletteState::Error,
                };
                view.pending_slot = match preview_id {
                    Some(id) => view
                        .results(None)
                        .and_then(|p| p.sessions.iter().position(|s| s.session_id == id))
                        .map(|i| Slot::Session(None, i)),
                    None => slot,
                };
                view.selected = None;
                cx.notify();
            });
        });
        self.search_task = Some(task);
    }

    fn open_message(
        &mut self,
        message: SessionMessageMatch,
        epoch: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.opening {
            return;
        }
        self.generation = self.generation.wrapping_add(1);
        let ticket = self.generation;
        self.open_task = None;
        self.search_task = None;
        self.find_task = None;
        self.preview = None;
        self.opening = true;
        self.search_computers(cx);
        cx.notify();

        let engine = self.engine.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let result = run_replaceable(&FIND_READ, move |cancelled| {
                let session_id = message.session_id.clone();
                let input = SessionFindQuery {
                    session_id: session_id.clone(),
                    query: message.find_query.clone(),
                    start: Some(SessionFindPosition {
                        item_id: message.message_id.clone(),
                        occurrence: 0,
                    }),
                    expected_text: Some(message.text_ref.clone()),
                    offset: 0,
                };
                match engine.find_in_session_until_cancelled(input, cancelled) {
                    Ok(found) => {
                        if confirmed_message(&message, &found, &epoch).is_none() {
                            return Ok(OpenOutcome::Missing);
                        }
                        Ok(OpenOutcome::Opened {
                            session_id,
                            hit: found,
                        })
                    }
                    Err(error) if is_missing_error(&error) => Ok(OpenOutcome::Missing),
                    Err(error) => Err(error),
                }
            })
            .await;
            let _ = this.update_in(cx, |view, window, cx| {
                if view.generation != ticket {
                    return;
                }
                view.opening = false;
                match result {
                    Ok(OpenOutcome::Opened { session_id, hit }) => {
                        cx.emit(SearchEvent::Open {
                            session_id,
                            hit: Some(Box::new(hit)),
                        });
                        cx.notify();
                    }
                    Ok(OpenOutcome::Missing) => {
                        // The beta resets the query's results and keeps the
                        // "no longer available" notice while searching again.
                        view.missing = true;
                        view.start_palette_search(false, window, cx);
                    }
                    Err(_) => {
                        view.search_computers(cx);
                        view.palette_state = PaletteState::Error;
                        cx.notify();
                    }
                }
            });
        });
        self.open_task = Some(task);
    }

    pub fn target(&self) -> Option<&bytebite_code_contracts::SessionFindTarget> {
        self.reveal.as_ref().map(|found| &found.target)
    }

    pub fn reveal(&self) -> Option<&std::rc::Rc<crate::message::Find>> {
        self.reveal.as_ref()
    }

    fn clear_reveal(&mut self, cx: &mut Context<Self>) {
        if self.reveal.take().is_some() {
            cx.emit(SearchEvent::ClearReveal);
        }
    }

    pub fn yield_reveal(&mut self, cx: &mut Context<Self>) {
        self.yielded = true;
        if self.reveal.take().is_some() {
            cx.notify();
        }
    }

    fn request_reveal(&mut self, hit: &bytebite_code_contracts::SessionFindResults) {
        self.reveal = hit.target.as_ref().map(|target| {
            std::rc::Rc::new(crate::message::Find::new(target.clone(), hit.query.clone()))
        });
    }

    pub fn reveal_hit(
        &mut self,
        hit: &bytebite_code_contracts::SessionFindResults,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.opening = false;
        self.inventory = None;
        self.computers.clear();
        self.request_reveal(hit);
        self.session = Some(hit.session_id.clone());
        self.find_selected = hit.target.as_ref().map(|t| t.position.clone());
        self.find_status = FindStatus::Ready {
            current: hit.target.as_ref().map_or(0, |t| t.index.saturating_add(1)),
            total: hit.total_matches,
        };
        self.query.clone_from(&hit.query);
        self.input.update(cx, |input, cx| {
            input.set_value(self.query.clone(), window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    #[cfg(feature = "driver")]
    pub fn driver_palette_retry(&self) -> bool {
        !self.opening && self.selected_slot() == Some(Slot::Retry)
    }

    /// A message-only result list with a keyboard selection, after all
    /// placeholder, error and action rows have left the rendered palette.
    #[cfg(feature = "driver")]
    pub fn driver_palette_messages(&self) -> Option<usize> {
        let (section, row) = self.selected?;
        let slots = self.slot_groups.iter().flatten();
        (!self.is_find()
            && !self.opening
            && self.is_selectable(section, row)
            && slots.clone().all(|slot| matches!(slot, Slot::Message(..))))
        .then(|| slots.count())
    }

    #[cfg(feature = "driver")]
    pub fn driver_match(&self) -> bool {
        matches!(self.find_status, FindStatus::Ready { current, .. } if current > 0)
    }

    #[cfg(feature = "driver")]
    pub fn driver_find_position(&self) -> Option<(u32, u32)> {
        match self.find_status {
            FindStatus::Ready { current, total } => Some((current, total)),
            _ => None,
        }
    }

    pub fn unavailable(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.opening = false;
        if self.session.is_some() {
            self.clear_reveal(cx);
            self.find_selected = None;
            self.find_status = FindStatus::Missing;
            cx.notify();
        } else {
            self.missing = true;
            self.start_palette_search(false, window, cx);
        }
    }
    pub fn query(&self) -> &str {
        match &self.palette_state {
            PaletteState::Ready(results) => &results.query,
            _ => &self.query,
        }
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn find_session(&self) -> Option<&str> {
        self.session.as_deref()
    }

    pub fn wait_for_selection(&mut self, cx: &mut Context<Self>) {
        self.opening = true;
        self.preview = None;
        self.search_task = None;
        self.partial = false;
        cx.notify();
    }

    pub fn selection_refused(&mut self, cx: &mut Context<Self>) {
        self.opening = false;
        self.inventory = None;
        self.computers.clear();
        self.inventory_failed = false;
        self.discovering = false;
        self.palette_state = PaletteState::Refused;
        self.selected = None;
        self.slot_groups.clear();
        self.pending_slot = None;
        cx.notify();
    }

    pub fn is_find(&self) -> bool {
        self.session.is_some()
    }

    fn spawn_find(
        &mut self,
        offset: i32,
        delay: Duration,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session_id) = self.session.clone() else {
            return;
        };
        let query = self.query.clone();
        if query.trim().is_empty() {
            return;
        }
        self.generation = self.generation.wrapping_add(1);
        let ticket = self.generation;
        self.find_task = None;
        self.yielded = false;
        self.find_status = FindStatus::Searching;
        self.selected = None;
        cx.notify();

        let engine = self.engine.clone();
        let start = self.find_selected.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let current = this
                .update_in(cx, |view, _, _| view.generation == ticket)
                .unwrap_or(false);
            if !current {
                return;
            }
            let input_session = session_id.clone();
            let result = run_replaceable(&FIND_READ, move |cancelled| {
                let input = SessionFindQuery {
                    session_id: input_session,
                    query,
                    start,
                    expected_text: None,
                    offset,
                };
                engine.find_in_session_until_cancelled(input, cancelled)
            })
            .await;
            let _ = this.update_in(cx, |view, window, cx| {
                if view.generation != ticket || view.session.as_deref() != Some(session_id.as_str())
                {
                    return;
                }
                view.find_finished(result, session_id, false, cx);
                view.refresh_find(window, cx);
            });
        });
        self.find_task = Some(task);
    }

    fn find_finished(
        &mut self,
        result: Result<bytebite_code_contracts::SessionFindResults, String>,
        session_id: String,
        refresh: bool,
        cx: &mut Context<Self>,
    ) {
        let before = self.find_status.clone();
        match result {
            Ok(found) => {
                if found.session_id != session_id || found.epoch != self.context.epoch {
                    self.clear_reveal(cx);
                    self.find_selected = None;
                    self.find_status = FindStatus::Error;
                } else if let Some(target) = &found.target {
                    // A refresh keeps the mark of the same occurrence. Only a
                    // new one moves the reader.
                    let kept = refresh
                        && self.target().is_some_and(|shown| {
                            shown.turn_id == target.turn_id && shown.position == target.position
                        });
                    self.find_selected = Some(target.position.clone());
                    self.find_status = FindStatus::Ready {
                        current: target.index.saturating_add(1),
                        total: found.total_matches,
                    };
                    if !self.yielded && !kept {
                        self.request_reveal(&found);
                        cx.emit(SearchEvent::Open {
                            session_id,
                            hit: None,
                        });
                    }
                } else {
                    self.clear_reveal(cx);
                    self.find_selected = None;
                    self.find_status = FindStatus::Ready {
                        current: 0,
                        total: found.total_matches,
                    };
                }
            }
            Err(error) => {
                self.clear_reveal(cx);
                self.find_selected = None;
                self.find_status = if is_missing_error(&error) {
                    FindStatus::Missing
                } else {
                    FindStatus::Error
                };
            }
        }
        if !refresh || self.find_status != before {
            cx.notify();
        }
    }

    /// Find counts what the conversation says now.
    pub fn content_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find_stale = true;
        self.refresh_find(window, cx);
    }

    /// Reads again once per pause while a reply streams. A hidden window waits
    /// until it returns.
    pub fn refresh_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let waiting = matches!(self.find_status, FindStatus::Idle | FindStatus::Searching);
        if !self.find_stale || waiting || self.refresh.is_some() || !window.is_visible() {
            return;
        }
        let Some(session_id) = self.session.clone() else {
            return;
        };
        let ticket = self.generation;
        self.refresh = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(FIND_REFRESH).await;
            let input = this.update_in(cx, |view, window, cx| {
                if view.generation != ticket || !window.is_visible() {
                    view.refresh = None;
                    view.refresh_find(window, cx);
                    return None;
                }
                view.find_stale = false;
                let input = SessionFindQuery {
                    session_id: session_id.clone(),
                    query: view.query.clone(),
                    start: view.find_selected.clone(),
                    expected_text: None,
                    offset: 0,
                };
                Some((view.engine.clone(), input))
            });
            let Ok(Some((engine, input))) = input else {
                return;
            };
            let result = run_replaceable(&FIND_READ, move |cancelled| {
                engine.find_in_session_until_cancelled(input, cancelled)
            })
            .await;
            let _ = this.update_in(cx, |view, window, cx| {
                view.refresh = None;
                // A newer request answers for itself. Text that changed under
                // this read is no missing match, and is read again below.
                let raced = result.is_err() && view.find_stale;
                if !raced
                    && view.generation == ticket
                    && view.session.as_deref() == Some(session_id.as_str())
                {
                    view.find_finished(result, session_id, true, cx);
                }
                view.refresh_find(window, cx);
            });
        }));
    }

    fn confirm_find(&mut self, shift: bool, window: &mut Window, cx: &mut Context<Self>) {
        match &self.find_status {
            FindStatus::Error | FindStatus::Missing => self.move_find(0, window, cx),
            FindStatus::Ready { total, .. } if *total > 0 => {
                self.move_find(if shift { -1 } else { 1 }, window, cx);
            }
            _ => {}
        }
    }

    fn move_find(&mut self, offset: i32, window: &mut Window, cx: &mut Context<Self>) {
        self.focus(window, cx);
        match &self.find_status {
            FindStatus::Error | FindStatus::Missing => {
                self.find_selected = None;
                self.spawn_find(0, Duration::ZERO, window, cx);
            }
            FindStatus::Ready { total, .. } if *total > 0 => {
                self.spawn_find(offset, Duration::ZERO, window, cx);
            }
            _ => {}
        }
    }

    // MARK: Keyboard and activation

    fn on_dismiss(&mut self, _: &Dismiss, _window: &mut Window, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        cx.emit(SearchEvent::Close);
    }

    fn on_previous(&mut self, _: &SelectPrevious, window: &mut Window, cx: &mut Context<Self>) {
        if self.session.is_some() {
            self.move_find(-1, window, cx);
        } else {
            self.move_selection(-1, window, cx);
        }
    }

    fn on_next(&mut self, _: &SelectNext, window: &mut Window, cx: &mut Context<Self>) {
        if self.session.is_some() {
            self.move_find(1, window, cx);
        } else {
            self.move_selection(1, window, cx);
        }
    }

    fn selected_slot(&self) -> Option<Slot> {
        let (section, row) = self.selected?;
        self.slot_groups.get(section)?.get(row).copied()
    }

    fn activate_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((section, row)) = self.selected else {
            return;
        };
        self.activate_slot(section, row, window, cx);
    }

    fn activate_slot(
        &mut self,
        section: usize,
        row: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.session.is_some() || self.opening {
            return;
        }
        let Some(slot) = self
            .slot_groups
            .get(section)
            .and_then(|group| group.get(row))
            .copied()
        else {
            return;
        };
        match slot {
            Slot::Action(index) => {
                if let Some(command) = self.context.actions.get(index) {
                    cx.emit(SearchEvent::Run(command.action.clone()));
                }
            }
            Slot::Session(owner, index) => {
                if let Some(session) = self.results(owner).and_then(|r| r.sessions.get(index)) {
                    if let Some(computer) = owner {
                        self.choose_computer(
                            computer,
                            session.session_id.clone(),
                            None,
                            window,
                            cx,
                        );
                    } else {
                        cx.emit(SearchEvent::Open {
                            session_id: session.session_id.clone(),
                            hit: None,
                        });
                    }
                }
            }
            Slot::Message(owner, index) => {
                if let Some(results) = self.results(owner)
                    && let Some(hit) = results.messages.get(index)
                {
                    if let Some(computer) = owner {
                        self.choose_computer(
                            computer,
                            hit.session_id.clone(),
                            Some(hit.clone()),
                            window,
                            cx,
                        );
                    } else {
                        self.open_message(hit.clone(), results.epoch.clone(), window, cx);
                    }
                }
            }
            Slot::Retry => {
                self.inventory = None;
                self.inventory_failed = false;
                self.computers.clear();
                self.discovering = true;
                self.watch_computers(cx);
                self.start_palette_search(true, window, cx);
            }
            Slot::Disabled => {}
        }
    }

    fn select_slot(
        &mut self,
        section: usize,
        row: usize,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.opening || !self.is_selectable(section, row) {
            return;
        }
        if self.selected != Some((section, row)) {
            self.selected = Some((section, row));
            if let Some(flat) = self.flat_index_for(section, row) {
                self.scroll_handle.scroll_to_item(flat);
            }
            cx.notify();
        }
    }

    fn move_selection(&mut self, delta: isize, _window: &mut Window, cx: &mut Context<Self>) {
        let available: Vec<(usize, usize)> = self
            .slot_groups
            .iter()
            .enumerate()
            .flat_map(|(section, group)| {
                group
                    .iter()
                    .enumerate()
                    .filter(|(_, slot)| **slot != Slot::Disabled)
                    .map(move |(row, _)| (section, row))
            })
            .collect();
        if available.is_empty() {
            self.selected = None;
            return;
        }
        let current = self
            .selected
            .and_then(|selected| available.iter().position(|slot| *slot == selected));
        let next = match (current, delta.is_positive()) {
            (Some(at), true) => (at + 1) % available.len(),
            (Some(at), false) => (at + available.len() - 1) % available.len(),
            (None, true) => 0,
            (None, false) => available.len() - 1,
        };
        let target = available[next];
        self.selected = Some(target);
        if let Some(flat) = self.flat_index_for(target.0, target.1) {
            self.scroll_handle.scroll_to_item(flat);
        }
        cx.notify();
    }

    fn is_selectable(&self, section: usize, row: usize) -> bool {
        self.slot_groups
            .get(section)
            .and_then(|group| group.get(row))
            .is_some_and(|slot| *slot != Slot::Disabled)
    }

    fn flat_index_for(&self, section: usize, row: usize) -> Option<usize> {
        self.row_flat
            .get(section)
            .and_then(|group| group.get(row))
            .copied()
            .flatten()
    }

    // MARK: Model

    fn results(&self, owner: Option<usize>) -> Option<&SessionSearchResults> {
        if let Some(i) = owner {
            return self.computers.get(i)?.page.as_ref();
        }
        match &self.palette_state {
            PaletteState::Ready(page) => Some(page),
            _ => None,
        }
    }

    fn metadata(&self, owner: Option<usize>, session: &str) -> Option<&context::Row> {
        match owner {
            Some(i) => self.computers.get(i)?.rows.get(session),
            None => self.context.rows.get(session),
        }
    }

    fn build_palette_model(&self) -> PaletteModel {
        let now = now_ms();
        let mut groups = Vec::new();
        let mut empty = None;

        if asks_for_actions(&self.query) {
            if let Some(group) = action_group(&self.context.actions, &self.query) {
                groups.push(group);
            } else {
                empty = Some("No action matches.".to_string());
            }
            return PaletteModel {
                groups,
                empty,
                pending: false,
            };
        }

        if self.opening {
            return PaletteModel {
                groups,
                empty,
                pending: true,
            };
        }

        let mut pending = self.partial
            || self.discovering
            || matches!(self.palette_state, PaletteState::Searching);
        let mut titles = Vec::new();
        let mut messages = Vec::new();
        let mut failed = Vec::new();
        if self.inventory_failed {
            failed.push(BuiltRow::Status {
                text: "Could not search other computers.".into(),
            })
        }
        let mut append = |owner: Option<usize>, results: &SessionSearchResults| {
            for (index, session) in results.sessions.iter().enumerate() {
                titles.push(BuiltRow::Session {
                    owner,
                    index,
                    title: session.title.clone(),
                    matches: utf16_ranges_to_byte_ranges(&session.title, &session.title_matches),
                    time: activity_time_label(session.recent_at_ms, now),
                });
            }
            for (index, message) in results.messages.iter().enumerate() {
                messages.push(BuiltRow::Message {
                    owner,
                    index,
                    snippet: message.snippet.clone(),
                    matches: utf16_ranges_to_byte_ranges(
                        &message.snippet,
                        &message.snippet_matches,
                    ),
                    author: message.author,
                    time: activity_time_label(message.created_at_ms, now),
                });
            }
        };
        match &self.palette_state {
            PaletteState::Ready(results) => append(None, results),
            PaletteState::Refused => failed.push(BuiltRow::Status {
                text: "Could not open the session.".into(),
            }),
            PaletteState::Error => failed.push(BuiltRow::Status {
                text: "Could not search sessions.".into(),
            }),
            PaletteState::Searching => {}
        }
        for (i, c) in self.computers.iter().enumerate() {
            if c.task.is_some() {
                pending = true
            } else if let Some(page) = &c.page {
                append(Some(i), page);
            } else if !c.label.is_empty() {
                failed.push(BuiltRow::Status {
                    text: format!("Could not search {}.", c.label),
                })
            }
        }
        let group = |heading, rows: Vec<BuiltRow>| BuiltGroup {
            heading,
            slots: rows.iter().map(BuiltRow::slot).collect(),
            rows,
        };
        let recent = self.query.trim().is_empty();
        if !titles.is_empty() {
            groups.push(group(
                Some(if recent { "Recent" } else { "Sessions" }),
                titles,
            ));
        }
        if !matches!(
            self.palette_state,
            PaletteState::Searching | PaletteState::Refused
        ) && let Some(actions) = action_group(&self.context.actions, &self.query)
        {
            groups.push(actions);
        }
        if !messages.is_empty() {
            groups.push(group(Some("Messages"), messages));
        }
        if !failed.is_empty() {
            failed.push(BuiltRow::Retry);
            groups.push(group(None, failed));
        }
        if groups.is_empty() && !pending {
            empty = Some(if recent {
                "No other sessions yet.".to_string()
            } else {
                format!("No session, message or action matches “{}”.", self.query)
            });
        }
        if pending && !groups.is_empty() {
            groups.push(group(
                None,
                vec![BuiltRow::Status {
                    text: "Searching…".into(),
                }],
            ));
        }
        PaletteModel {
            groups,
            empty,
            pending,
        }
    }

    // MARK: Rendering

    fn render_palette(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let palette = self.palette;
        let meta_size = meta_size(palette);
        let model = self.build_palette_model();
        let wanted = self.pending_slot.take().or_else(|| self.selected_slot());
        let next: Vec<_> = model
            .groups
            .iter()
            .map(|group| group.slots.clone())
            .collect();
        if next != self.slot_groups {
            self.presentation = self.presentation.wrapping_add(1);
        }
        self.slot_groups = next;
        let old = self.selected;
        self.selected = palette_selection(&self.slot_groups, wanted, model.pending);
        let selection_changed = old != self.selected;
        self.row_flat = model
            .groups
            .iter()
            .map(|group| vec![None; group.rows.len()])
            .collect();

        let mut children: Vec<AnyElement> = Vec::new();

        children.push(
            div()
                .flex()
                .items_center()
                .flex_none()
                .h(px(48.))
                .pl(px(14.))
                .pr(px(4.))
                .border_b_1()
                .border_color(palette.border)
                .child(mark("search", 16., palette))
                .child(
                    div().flex_1().min_w_0().child(
                        Input::new(&self.input)
                            .with_size(Size::Medium)
                            .aria_label("Search sessions, messages and actions")
                            .appearance(false)
                            .bordered(false)
                            .focus_bordered(false)
                            .w_full()
                            .text_color(palette.foreground)
                            .text_size(px(palette.ui_size)),
                    ),
                )
                .into_any_element(),
        );
        if self.missing {
            children.push(
                div()
                    .px_4()
                    .pt_2()
                    .text_size(px(meta_size))
                    .text_color(palette.muted)
                    .child("That result is no longer available. Choose another result.")
                    .into_any_element(),
            );
        }

        // The result list.
        let scroll_handle = self.scroll_handle.clone();
        let mut list_children: Vec<AnyElement> = Vec::new();
        let mut flat = 0usize;

        if model.pending && model.groups.is_empty() {
            list_children.push(status_row("Searching…", palette, true));
        } else if model.groups.is_empty() {
            if let Some(empty) = &model.empty {
                list_children.push(status_row(empty, palette, true));
            }
        } else {
            // GPUI retains mouse-down by ElementId. Never hand a press to
            // another result at the same position after an asynchronous redraw.
            let scope: SharedString = format!(
                "search-row-{}-{}-{}",
                cx.entity_id(),
                self.generation,
                self.presentation
            )
            .into();
            for (section, group) in model.groups.iter().enumerate() {
                if let Some(heading) = group.heading {
                    list_children.push(heading_row(heading, palette, meta_size));
                    flat += 1;
                }
                for (row_index, row) in group.rows.iter().enumerate() {
                    let selected = self.selected == Some((section, row_index));
                    if row.slot() != Slot::Disabled {
                        self.row_flat[section][row_index] = Some(flat);
                    }
                    list_children.push(self.render_row(
                        row,
                        section,
                        row_index,
                        (scope.clone(), flat),
                        selected,
                        palette,
                        cx,
                    ));
                    flat += 1;
                }
            }
        }

        if selection_changed
            && let Some((section, row)) = self.selected
            && let Some(flat) = self.flat_index_for(section, row)
        {
            self.scroll_handle.scroll_to_item(flat);
        }

        let list = div()
            .id("search-view-list")
            .flex()
            .flex_col()
            .gap_0()
            .p(px(8.))
            .max_h(px(MAX_LIST_HEIGHT))
            .overflow_y_scroll()
            .track_scroll(&scroll_handle)
            .children(list_children);
        children.push(list.into_any_element());

        children.push(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(16.))
                .px(px(16.))
                .flex_none()
                .h(px(36.))
                .border_t_1()
                .border_color(palette.border)
                .text_size(px(meta_size))
                .text_color(palette.muted)
                .child(key_hint(&["↑", "↓"], "to move", palette))
                .child(key_hint(&["↵"], "to select", palette))
                .child(key_hint(&["Esc"], "to close", palette))
                .into_any_element(),
        );
        panel_shell(palette, children, cx)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_row(
        &self,
        row: &BuiltRow,
        section: usize,
        row_index: usize,
        row_id: (SharedString, usize),
        selected: bool,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let meta_size = meta_size(palette);
        let position = (section, row_index, self.presentation);
        match row {
            BuiltRow::Action { action, matches } => {
                let spec = &self.context.actions[*action];
                base_row(row_id, position, selected, palette, cx)
                    .items_center()
                    .aria_label(spec.label.clone())
                    .child(mark(spec.icon, 16., palette))
                    .child(div().min_w_0().truncate().child(highlighted_text(
                        &spec.label,
                        matches,
                        palette,
                    )))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .text_size(px(meta_size))
                            .text_color(palette.muted)
                            .child(spec.detail.clone()),
                    )
                    .when_some(spec.shortcut.clone(), |r, key| {
                        r.child(
                            div()
                                .flex_none()
                                .text_size(px(meta_size))
                                .text_color(palette.muted)
                                .child(key),
                        )
                    })
                    .into_any_element()
            }
            BuiltRow::Session {
                owner,
                index,
                title,
                matches,
                time,
            } => {
                let Some(meta) = self
                    .results(*owner)
                    .and_then(|r| r.sessions.get(*index))
                    .and_then(|r| self.metadata(*owner, &r.session_id))
                else {
                    return div().into_any_element();
                };
                let label = if owner.is_none() && !self.computers.is_empty() {
                    format!("This computer · {}", meta.project)
                } else {
                    meta.project.clone()
                };
                base_row(row_id, position, selected, palette, cx)
                    .items_center()
                    .aria_label(format!("{title}, {label}"))
                    .child(
                        div()
                            .size(px(20.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child((self.context.provider)(&meta.provider, false, palette)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .child(highlighted_text(title, matches, palette)),
                    )
                    .child(rows::session_status(meta, palette))
                    .child(
                        div()
                            .max_w(px(180.))
                            .truncate()
                            .text_size(px(meta_size))
                            .text_color(palette.muted)
                            .child(label.clone()),
                    )
                    .child(
                        div()
                            .w(px(32.))
                            .flex_none()
                            .text_right()
                            .text_size(px(meta_size))
                            .text_color(palette.muted)
                            .child(time.clone()),
                    )
                    .into_any_element()
            }
            BuiltRow::Message {
                owner,
                index,
                snippet,
                matches,
                author,
                time,
            } => {
                let Some(meta) = self
                    .results(*owner)
                    .and_then(|r| r.messages.get(*index))
                    .and_then(|r| self.metadata(*owner, &r.session_id))
                else {
                    return div().into_any_element();
                };
                let label = if owner.is_none() && !self.computers.is_empty() {
                    format!("This computer · {}", meta.project)
                } else {
                    meta.project.clone()
                };
                let (icon, who) = match author {
                    MessageAuthor::User => ("user", "Your message"),
                    MessageAuthor::Assistant => ("message-circle", "Agent reply"),
                };
                base_row(row_id, position, selected, palette, cx)
                    .items_start()
                    .py(px(8.))
                    .aria_label(format!("{who}, {}, {label}, {snippet}", meta.title))
                    .child(mark(icon, 14., palette))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .min_w_0()
                            .flex_1()
                            .text_size(px(meta_size))
                            .line_height(px(16.))
                            .text_color(palette.muted)
                            .child(
                                div()
                                    .min_w_0()
                                    .w_full()
                                    .line_clamp(2)
                                    .child(highlighted_text(snippet, matches, palette)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .min_w_0()
                                    .child(
                                        div()
                                            .truncate()
                                            .min_w_0()
                                            .text_color(palette.foreground)
                                            .child(meta.title.clone()),
                                    )
                                    .child("·")
                                    .child(div().max_w(px(168.)).truncate().child(label.clone()))
                                    .child("·")
                                    .child(time.clone()),
                            ),
                    )
                    .into_any_element()
            }
            BuiltRow::Status { text } => status_row(text, palette, false),
            BuiltRow::Retry => base_row(row_id, position, selected, palette, cx)
                .items_center()
                .aria_label("Retry")
                .child(
                    div()
                        .w(px(20.))
                        .flex()
                        .flex_none()
                        .justify_center()
                        .text_color(palette.muted)
                        .child("↻"),
                )
                .child(
                    div()
                        .text_size(px(palette.ui_size))
                        .text_color(palette.foreground)
                        .child("Retry"),
                )
                .into_any_element(),
        }
    }

    fn icon_button(
        &self,
        id: &'static str,
        glyph: &'static str,
        label: &'static str,
        enabled: bool,
        cx: &mut Context<Self>,
        handler: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        let palette = self.palette;
        let mut button = div()
            .id(id)
            .flex()
            .items_center()
            .justify_center()
            .w(px(28.))
            .h(px(28.))
            .flex_none()
            .rounded(px(8.))
            .role(Role::Button)
            .aria_label(label)
            .text_size(px(palette.ui_size));
        if enabled {
            button = button
                .tab_index(0)
                .focus_visible(move |s| s.shadow(palette.focus_ring()))
                .cursor_pointer()
                .text_color(palette.foreground)
                .hover(|style| style.bg(palette.hover))
                .on_click(cx.listener(move |view, _: &ClickEvent, window, cx| {
                    handler(view, window, cx);
                }));
        } else {
            button = button.text_color(palette.muted).opacity(0.5);
        }
        button
            .child(
                gpui::svg()
                    .path(format!("icons/{glyph}.svg"))
                    .size(px(16.))
                    .text_color(palette.muted),
            )
            .tooltip(move |window, cx| crate::tooltip::Tooltip::new(label).build(window, cx))
            .into_any_element()
    }

    fn render_find(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = self.palette;
        let meta_size = meta_size(palette);
        let failed = matches!(self.find_status, FindStatus::Error | FindStatus::Missing);
        let (label, can_move) = match &self.find_status {
            FindStatus::Ready { current, total } if *total > 0 => {
                (format!("{current} of {total}"), true)
            }
            FindStatus::Ready { .. } => ("No matches".to_string(), false),
            FindStatus::Error => ("Search failed".to_string(), false),
            FindStatus::Missing => ("Match unavailable".to_string(), false),
            FindStatus::Searching => ("Searching…".to_string(), false),
            FindStatus::Idle => (String::new(), false),
        };

        let previous = self.icon_button(
            "search-find-previous",
            "chevron-up",
            "Previous match",
            can_move,
            cx,
            |view, window, cx| view.move_find(-1, window, cx),
        );
        let next = self.icon_button(
            "search-find-next",
            "chevron-down",
            "Next match",
            can_move,
            cx,
            |view, window, cx| view.move_find(1, window, cx),
        );
        let retry = self.icon_button(
            "search-find-retry",
            "rotate-cw",
            "Retry search",
            failed,
            cx,
            |view, window, cx| view.move_find(0, window, cx),
        );
        let close = self.icon_button(
            "search-find-close",
            "x",
            "Close find",
            true,
            cx,
            |_view, _window, cx| cx.emit(SearchEvent::Close),
        );

        keyed("search-view", cx)
            .flex()
            .items_center()
            .gap_1()
            .w_full()
            .max_w(px(384.))
            .text_color(palette.foreground)
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.input)
                        .with_size(Size::Small)
                        .aria_label("Find in session")
                        .w_full()
                        .text_color(palette.foreground)
                        .text_size(px(palette.ui_size)),
                ),
            )
            .child(
                div()
                    .flex_none()
                    .px_1()
                    .text_size(px(meta_size))
                    .text_color(palette.muted)
                    .child(label),
            )
            .when(failed, |this| this.child(retry))
            .when(!failed, |this| this.child(previous).child(next))
            .child(close)
            .into_any_element()
    }
}

impl EventEmitter<SearchEvent> for SearchView {}

impl Render for SearchView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.session.is_some() {
            self.render_find(cx)
        } else {
            self.render_palette(cx)
        }
    }
}

// MARK: Rendering helpers

fn meta_size(palette: Palette) -> f32 {
    (palette.ui_size - 2.0).max(10.0)
}

/// What takes the keys of search and Find.
fn keyed(id: &'static str, cx: &mut Context<SearchView>) -> Stateful<Div> {
    div()
        .id(id)
        .key_context(KEY_CONTEXT)
        .on_action(cx.listener(SearchView::on_dismiss))
        .on_action(cx.listener(SearchView::on_previous))
        .on_action(cx.listener(SearchView::on_next))
}

fn panel_shell(
    palette: Palette,
    children: Vec<AnyElement>,
    cx: &mut Context<SearchView>,
) -> AnyElement {
    keyed("search-view", cx)
        .flex()
        .flex_col()
        .w_full()
        .max_w(px(MAX_PANEL_WIDTH))
        .bg(palette.popover)
        .font_weight(FontWeight::NORMAL)
        .shadow(palette.floating_shadow())
        .text_color(palette.foreground)
        .border_1()
        .border_color(palette.border)
        .rounded(px(16.))
        .overflow_hidden()
        .children(children)
        .into_any_element()
}

fn base_row(
    row_id: (SharedString, usize),
    (section, row_index, presentation): (usize, usize, u64),
    selected: bool,
    palette: Palette,
    cx: &mut Context<SearchView>,
) -> Stateful<Div> {
    div()
        .id(row_id)
        .flex()
        .flex_row()
        .gap_2()
        .w_full()
        .min_h(px(36.))
        .flex_shrink_0()
        .text_size(px(palette.ui_size))
        .line_height(px(20.))
        .px(px(8.))
        .py(px(6.))
        .rounded(px(8.))
        .when(selected, |this| this.bg(palette.hover))
        .cursor_pointer()
        .role(Role::ListBoxOption)
        .aria_selected(selected)
        // A redraw alone can put a different row beneath a stationary pointer.
        .on_mouse_move(
            cx.listener(move |view, event: &gpui::MouseMoveEvent, window, cx| {
                if event.pressed_button.is_none()
                    && !cx.has_active_drag()
                    && view.presentation == presentation
                {
                    view.select_slot(section, row_index, window, cx);
                }
            }),
        )
        .on_click(cx.listener(move |view, _: &ClickEvent, window, cx| {
            if view.presentation == presentation {
                view.activate_slot(section, row_index, window, cx);
            }
        }))
}

fn heading_row(heading: &str, palette: Palette, meta_size: f32) -> AnyElement {
    div()
        .px(px(8.))
        .h(px(26.))
        .flex_none()
        .pt(px(6.))
        .line_height(px(18.))
        .text_size(px(meta_size))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.muted)
        .child(heading.to_string())
        .into_any_element()
}

fn status_row(text: &str, palette: Palette, centered: bool) -> AnyElement {
    div()
        .w_full()
        .when(centered, |this| this.flex().justify_center())
        .px_2()
        .py_3()
        .text_size(px(palette.ui_size))
        .text_color(palette.muted)
        .child(text.to_string())
        .into_any_element()
}

fn highlighted_text(text: &str, ranges: &[Range<usize>], palette: Palette) -> StyledText {
    let strong = HighlightStyle {
        color: Some(palette.foreground),
        font_weight: Some(FontWeight::MEDIUM),
        ..HighlightStyle::default()
    };
    let highlights = ranges
        .iter()
        .filter(|range| range.start < range.end && range.end <= text.len())
        .cloned()
        .map(|range| (range, strong));
    StyledText::new(SharedString::from(text.to_string())).with_highlights(highlights)
}

// MARK: LocalWorkspace helpers

// The engine answers one message search and one Find at a time. Replaced ones
// wait here, where dropping them costs nothing, instead of on blocking threads.
static PALETTE_READ: Semaphore = Semaphore::const_new(1);
static FIND_READ: Semaphore = Semaphore::const_new(1);

/// Run a search that stops when its GPUI `Task` is dropped. A blocking thread
/// cannot be aborted, so the closure asks whether anyone still waits for it.
async fn run_replaceable<T: Send + 'static>(
    lane: &'static Semaphore,
    work: impl FnOnce(&dyn Fn() -> bool) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let permit = lane
        .acquire()
        .await
        .map_err(|_| "Search task did not finish.".to_string())?;
    let waiting = Arc::new(());
    let waiter = Arc::downgrade(&waiting);
    let result = run_blocking(move || {
        let _permit = permit;
        work(&|| waiter.strong_count() == 0)
    })
    .await;
    drop(waiting);
    result
}

async fn run_blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| "Search task did not finish.".to_string())?
}

// Message IDs are scoped to the owning turn. A replacement at the same
// position must never receive the navigation intended for the original.
fn confirmed_message<'a>(
    message: &SessionMessageMatch,
    found: &'a bytebite_code_contracts::SessionFindResults,
    epoch: &str,
) -> Option<&'a bytebite_code_contracts::SessionFindTarget> {
    found.target.as_ref().filter(|target| {
        found.epoch == epoch
            && found.session_id == message.session_id
            && target.turn_id == message.turn_id
            && target.position.item_id == message.message_id
            && target.text_ref == message.text_ref
    })
}

/// A result without a search, for tests of what shows it.
#[cfg(feature = "driver")]
pub fn found(
    target: bytebite_code_contracts::SessionFindTarget,
    query: &str,
) -> std::rc::Rc<crate::message::Find> {
    std::rc::Rc::new(crate::message::Find::new(target, query.into()))
}

fn is_missing_error(error: &str) -> bool {
    error.to_lowercase().contains("no longer available")
}

// MARK: Text helpers

fn clamp_query(value: &str) -> String {
    value.chars().take(MAX_QUERY_CHARS).collect()
}

fn asks_for_actions(query: &str) -> bool {
    query.trim_start().starts_with('>')
}

fn match_commands(commands: &[Spec], query: &str) -> Vec<ActionMatch> {
    let all = asks_for_actions(query);
    let typed = words_of(query);
    if typed.is_empty() {
        return commands
            .iter()
            .enumerate()
            .filter(|(_, command)| all || command.suggested)
            .map(|(index, _)| ActionMatch {
                index,
                label_matches: Vec::new(),
            })
            .collect();
    }
    let mut by_label = Vec::new();
    let mut by_keyword = Vec::new();
    for (index, command) in commands.iter().enumerate() {
        let label_words = words_of(&command.label);
        let words: Vec<String> = label_words
            .iter()
            .cloned()
            .chain(words_of(command.keywords))
            .collect();
        if !typed
            .iter()
            .all(|part| words.iter().any(|word| word.starts_with(part)))
        {
            continue;
        }
        let is_by_label = typed
            .iter()
            .all(|part| label_words.iter().any(|word| word.starts_with(part)));
        let matched = ActionMatch {
            index,
            label_matches: label_ranges(&command.label, &typed),
        };
        if is_by_label {
            by_label.push(matched);
        } else {
            by_keyword.push(matched);
        }
    }
    by_label.extend(by_keyword);
    by_label
}

fn action_group(commands: &[Spec], query: &str) -> Option<BuiltGroup> {
    let matches = match_commands(commands, query);
    if matches.is_empty() {
        return None;
    }
    let (rows, slots): (Vec<BuiltRow>, Vec<Slot>) = matches
        .into_iter()
        .map(|matched| {
            let row = BuiltRow::Action {
                action: matched.index,
                matches: matched.label_matches,
            };
            let slot = row.slot();
            (row, slot)
        })
        .unzip();
    Some(BuiltGroup {
        heading: Some("Actions"),
        rows,
        slots,
    })
}

fn words_of(text: &str) -> Vec<String> {
    fold_text(text)
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}

/// Without case or accents, so "istanbul" finds "İstanbul" and "calisma"
/// finds "Çalışma". Mirrors the beta's canonical NFD, mark removal, lower-case
/// fold and Turkish dotless i mapping. NFD does not decompose ł, so it stays.
fn fold_text(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    // Case conversion needs the word for context (for example, final sigma).
    text.nfd()
        .filter(|ch| !is_combining_mark(*ch))
        .collect::<String>()
        .to_lowercase()
        .replace('ı', "i")
}

fn label_ranges(label: &str, typed: &[String]) -> Vec<Range<usize>> {
    let mut words = Vec::new();
    let mut word_start: Option<usize> = None;
    for (offset, ch) in label.char_indices() {
        let in_word = ch.is_alphanumeric() || is_combining_mark(ch);
        match (in_word, word_start) {
            (true, None) => word_start = Some(offset),
            (false, Some(start)) => {
                words.push((start, offset));
                word_start = None;
            }
            _ => {}
        }
    }
    if let Some(start) = word_start {
        words.push((start, label.len()));
    }

    let mut ranges = Vec::new();
    for (start, end) in words {
        let word = &label[start..end];
        let folded_word = fold_text(word);
        let Some(length) = typed
            .iter()
            .filter(|part| folded_word.starts_with(part.as_str()))
            .map(|part| part.chars().count())
            .max()
        else {
            continue;
        };
        let mut remaining = length;
        let mut matched_end = start;
        for (offset, ch) in word.char_indices() {
            if !is_combining_mark(ch) {
                if remaining == 0 {
                    break;
                }
                // A composed character can expand to several folded letters.
                let letters = std::iter::once(ch)
                    .nfd()
                    .filter(|c| !is_combining_mark(*c))
                    .count();
                remaining = remaining.saturating_sub(letters);
            }
            // Keep trailing marks attached to the last matched letter.
            matched_end = start + offset + ch.len_utf8();
        }
        if matched_end > start {
            ranges.push(start..matched_end);
        }
    }
    ranges
}

fn utf16_ranges_to_byte_ranges(text: &str, ranges: &[SearchRange]) -> Vec<Range<usize>> {
    ranges
        .iter()
        .filter_map(|range| {
            let start = utf16_offset_to_byte(text, range.start)?;
            let end = utf16_offset_to_byte(text, range.end)?;
            (start < end).then_some(start..end)
        })
        .collect()
}

fn utf16_offset_to_byte(text: &str, units: u32) -> Option<usize> {
    if units == 0 {
        return Some(0);
    }
    let mut seen = 0u32;
    for (byte, ch) in text.char_indices() {
        if seen == units {
            return Some(byte);
        }
        seen = seen.checked_add(ch.len_utf16() as u32)?;
        if seen > units {
            return None;
        }
    }
    (seen == units).then_some(text.len())
}

fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as f64)
        .unwrap_or(0.0)
}

/// "now", then minutes, hours and days since the timestamp, as the beta's
/// `activityTimeLabel` writes it.
fn activity_time_label(timestamp_ms: f64, now_ms: f64) -> String {
    let minutes = ((now_ms - timestamp_ms) / 60_000.0).floor().max(0.0);
    if minutes < 1.0 {
        "now".to_string()
    } else if minutes < 60.0 {
        format!("{}m", minutes as u64)
    } else {
        let hours = (minutes / 60.0).floor();
        if hours < 24.0 {
            format!("{}h", hours as u64)
        } else {
            format!("{}d", (hours / 24.0).floor() as u64)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn a_slow_result_beats_automatic_retry_but_preserves_a_deliberate_choice() {
        let failed = vec![Slot::Disabled, Slot::Retry];
        assert_eq!(
            palette_selection(std::slice::from_ref(&failed), None, true),
            None
        );
        assert_eq!(
            palette_selection(std::slice::from_ref(&failed), None, false),
            Some((0, 1))
        );
        let peer = Slot::Session(Some(2), 0);
        let ready = [vec![Slot::Session(None, 0), peer], failed];
        assert_eq!(palette_selection(&ready, None, true), Some((0, 0)));
        assert_eq!(palette_selection(&ready, Some(peer), false), Some((0, 1)));
        assert_eq!(
            palette_selection(&ready, Some(Slot::Retry), false),
            Some((1, 1))
        );
    }

    #[::core::prelude::v1::test]
    fn query_clamps_to_200_characters_not_bytes() {
        let long = "ş".repeat(205);
        assert_eq!(clamp_query(&long).chars().count(), 200);
        let short = "search";
        assert_eq!(clamp_query(short), short);
    }

    #[::core::prelude::v1::test]
    fn action_queries_and_suggested_commands_follow_the_beta() {
        assert!(asks_for_actions(" >new"));
        assert!(!asks_for_actions("new"));
        assert!(asks_for_actions(">"));

        let specs = commands::commands(&[], None, None, None, None, Default::default());
        let match_commands = |query: &str| super::match_commands(&specs, query);
        let labels = |query: &str| {
            match_commands(query)
                .into_iter()
                .map(|m| specs[m.index].label.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            labels(""),
            [
                "New session",
                "Add project",
                "Settings",
                "Keyboard shortcuts"
            ]
        );
        assert!(labels(">").contains(&"Show or hide the sidebar"));
        assert_eq!(labels(">folder repository"), ["Add project"]);
        assert_eq!(labels(">keys"), ["Keyboard shortcuts"]);
        assert_eq!(labels(">settings login"), ["Providers"]);
        assert_eq!(fold_text("Çalışma İstanbul"), "calisma istanbul");
        assert_eq!(
            words_of("  Show,   SIDEBAR! "),
            vec!["show".to_string(), "sidebar".to_string()]
        );

        // Label before keyword, and highlight ranges in label bytes.
        assert!(match_commands("zzz").is_empty());
        let matched = match_commands("show sid");
        assert_eq!(matched.len(), 1);
        assert_eq!(specs[matched[0].index].label, "Show or hide the sidebar");
        assert_eq!(&matched[0].label_matches[0], &(0..4));
        let matched = match_commands("collapse");
        assert_eq!(matched.len(), 1);
        assert_eq!(specs[matched[0].index].label, "Show or hide the sidebar");
        assert!(matched[0].label_matches.is_empty());
        let matched = match_commands(">set");
        assert_eq!(specs[matched[0].index].label, "Settings");
        assert_eq!(&matched[0].label_matches[0], &(0..3));
    }

    fn project(name: &str) -> bytebite_code_contracts::Project {
        bytebite_code_contracts::Project {
            id: format!("project-{name}"),
            name: name.to_string(),
            root: "C:/project".to_string(),
            pinned: false,
            position: 0,
        }
    }

    #[::core::prelude::v1::test]
    fn action_matching_folds_precomposed_accents_and_highlights_original_bytes() {
        let name = "Český Łódź ńandú Việt Σοφία ΝΈΟΣ İstanbul Kırmızı";
        let specs =
            commands::commands(&[project(name)], None, None, None, None, Default::default());
        let label = format!("New session in {name}");
        for (query, word) in [
            ("cesky", "Český"),
            ("český", "Český"),
            ("łodz", "Łódź"),
            ("nandu", "ńandú"),
            ("viet", "Việt"),
            ("σοφια", "Σοφία"),
            ("νέος", "ΝΈΟΣ"),
            ("istanbul", "İstanbul"),
            ("ıstanbul", "İstanbul"),
            ("kirmizi", "Kırmızı"),
        ] {
            let matched = super::match_commands(&specs, query);
            assert_eq!(matched.len(), 1, "{query}");
            let spec = &specs[matched[0].index];
            assert_eq!(spec.label, label, "{query}");
            let start = label.find(word).expect("word is in the label");
            assert_eq!(
                matched[0].label_matches,
                vec![start..start + word.len()],
                "{query}"
            );
        }
        // Canonical decomposition preserves the stroke through ł.
        assert!(super::match_commands(&specs, ">lodz").is_empty());
    }

    #[::core::prelude::v1::test]
    fn action_ranges_include_combining_marks_and_stop_at_the_matched_cluster() {
        let specs = commands::commands(
            &[project("Cafe\u{301}")],
            None,
            None,
            None,
            None,
            Default::default(),
        );
        let label = "New session in Cafe\u{301}";
        let partial = super::match_commands(&specs, "caf");
        assert_eq!(partial.len(), 1);
        let start = label.find("Caf").expect("prefix is in the label");
        assert_eq!(partial[0].label_matches, vec![start..start + "Caf".len()]);
        for query in ["cafe", "café", "cafe\u{301}"] {
            let matched = super::match_commands(&specs, query);
            assert_eq!(matched.len(), 1, "{query}");
            let word = "Cafe\u{301}";
            let start = label.find(word).expect("word is in the label");
            assert_eq!(
                matched[0].label_matches,
                vec![start..start + word.len()],
                "{query}"
            );
        }
    }

    #[::core::prelude::v1::test]
    fn late_find_must_still_describe_the_picked_message() {
        use bytebite_code_contracts::{HistoryTextRef, SessionFindResults, SessionFindTarget};
        let message = SessionMessageMatch {
            session_id: "session".into(),
            turn_id: "turn".into(),
            message_id: "item".into(),
            text_ref: HistoryTextRef {
                id: "body".into(),
                revision: "original".into(),
            },
            author: MessageAuthor::User,
            created_at_ms: 1.,
            snippet: "text".into(),
            snippet_matches: vec![],
            find_query: "text".into(),
        };
        let mut found = SessionFindResults {
            epoch: "first".into(),
            sequence: 2,
            session_id: "session".into(),
            query: "text".into(),
            total_matches: 1,
            target: Some(SessionFindTarget {
                turn_id: "turn".into(),
                position: SessionFindPosition {
                    item_id: "item".into(),
                    occurrence: 0,
                },
                text_ref: message.text_ref.clone(),
                index: 0,
            }),
        };
        assert!(confirmed_message(&message, &found, "first").is_some());
        assert!(confirmed_message(&message, &found, "replacement").is_none());
        found.target.as_mut().unwrap().turn_id = "different".into();
        assert!(confirmed_message(&message, &found, "first").is_none());
        found.target.as_mut().unwrap().turn_id = "turn".into();
        found.target.as_mut().unwrap().text_ref.revision = "edited".into();
        assert!(confirmed_message(&message, &found, "first").is_none());
    }

    #[::core::prelude::v1::test]
    fn choices_survive_reopening_only_in_their_own_window_and_remain_bounded() {
        let window = Picks::default();
        let reopened = window.clone();
        window.remember("  A ", "old");
        assert_eq!(reopened.get("a").as_deref(), Some("old"));
        assert_eq!(Picks::default().get("a"), None);
        for n in 0..MAX_PICKS {
            window.remember(&n.to_string(), "session");
        }
        assert_eq!(reopened.get("a"), None);
        assert_eq!(reopened.get("0").as_deref(), Some("session"));
    }

    #[::core::prelude::v1::test]
    fn utf16_match_ranges_become_byte_ranges_for_styled_text() {
        let text = "a😀bÇ";
        // "😀" is two UTF-16 units and four UTF-8 bytes; "Ç" is two bytes.
        let ranges = [
            SearchRange { start: 1, end: 3 },
            SearchRange { start: 4, end: 5 },
        ];
        assert_eq!(utf16_ranges_to_byte_ranges(text, &ranges), vec![1..5, 6..8]);
        assert_eq!(utf16_offset_to_byte(text, 0), Some(0));
        assert_eq!(utf16_offset_to_byte(text, 2), None);
        assert_eq!(utf16_offset_to_byte(text, 5), Some(text.len()));
        assert_eq!(utf16_offset_to_byte(text, 6), None);
    }

    #[::core::prelude::v1::test]
    fn time_labels_match_activity_time_label() {
        let now = 1_000_000_000.0;
        assert_eq!(activity_time_label(now - 30_000.0, now), "now");
        assert_eq!(activity_time_label(now - 59_000.0, now), "now");
        assert_eq!(activity_time_label(now - 60_000.0, now), "1m");
        assert_eq!(activity_time_label(now - 59.0 * 60_000.0, now), "59m");
        assert_eq!(activity_time_label(now - 60.0 * 60_000.0, now), "1h");
        assert_eq!(activity_time_label(now - 25.0 * 3_600_000.0, now), "1d");
        assert_eq!(activity_time_label(now + 60_000.0, now), "now");
    }

    #[::core::prelude::v1::test]
    fn missing_errors_are_recognized_case_insensitively() {
        assert!(is_missing_error(
            "The selected message is no longer available. Search again."
        ));
        assert!(!is_missing_error("Could not search this session"));
    }
}
