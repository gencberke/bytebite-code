//! A virtual list mounts only the Turns next to the viewport. Unfinished
//! messages never promote Markdown references to live child views.
use super::*;
use crate::links::{self, Block};
use crate::scene::{Place, SceneBackdrop};
use bytebite_code_contracts::{ReasoningDetail, SessionViewPreferences, ToolDetail, WorkStatus};

mod archive;
mod attachments;
pub(super) mod background;
pub(super) use attachments::size_label;
mod caret;
mod children;
pub(super) use children::{Standing, group_badge, standing};
mod compaction;
mod delivery;
pub(super) use delivery::Deferred;
mod delivery_check;
pub(super) use delivery_check::receipt_hints;
mod fold;
mod fold_row;
mod history_page;
mod inherited_turn;
pub(super) use inherited_turn::Extras;
mod line;
pub(super) mod loading;
pub(super) use line::{duration, live_clock};
mod message_copy;
pub(super) use message_copy::copy_cancelled;
pub(super) mod navigator;
pub(super) mod notices;
pub(super) use notices::Attention;
#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod beside_work;
mod outcome;
mod paging;
mod plan;
#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod pointed;
mod queue;
pub(super) mod quote;
mod recall;
pub(super) use recall::Recall;
mod receipt;
mod restart;
mod retry;
mod rows;
mod selection;
mod sent;
mod shown;
pub(super) use shown::Arrival;
mod steer;
mod stopped;
mod task_list;
mod turn_files;
pub(super) use turn_files::Previews;
mod work;
use line::{faint, timestamp};

#[derive(Default)]
pub(super) struct ConversationState {
    pub(super) inherited: Option<branches::inherited::Reading>,
    details: HashMap<String, bool>,
    /// The child that the panel shows, which fills its row.
    pub(super) child_shown: Option<String>,
    runs: work::RunFolds,
    /// The texts whose height differed from the guess. See `fold`.
    folds: HashMap<String, bool>,
    shown: std::cell::RefCell<shown::Shown>,
    rows: std::rc::Rc<std::cell::RefCell<rows::Rows>>,
    parts: std::cell::RefCell<rows::Parts>,
    /// When the composer last drew itself.
    caret: Option<Instant>,
    passage: Option<selection::Passage>,
    attachment: Option<attachments::Viewer>,
    gallery: GalleryOrder,
    gallery_generation: u64,
    /// Why the last read of older messages gave none. It waits for a retry.
    pub(super) older_failed: Option<String>,
    /// A failed jump leaves the current page and delivery status intact.
    newer_failed: Option<paging::NewerFailure>,
    /// The next Turn could not fit without evicting the reader.
    newer_blocked: Option<(crate::history::Boundary, u32)>,
    /// The history has no room for older messages that nobody asked for.
    older_asks: bool,
    pub(super) page: std::rc::Rc<paging::PageAnchor>,
    scroll: std::rc::Rc<PageScroll>,
    media_order: Option<Vec<String>>,
    media_source: Option<(String, String)>,
    pub(super) navigator: navigator::State,
    live_turn: Option<String>,
    pub(super) forking: Option<(String, String)>,
    pub(super) queue: queue::Tray,
    retry: retry::State,
    recall: Option<recall::Copying>,
    copying: Option<message_copy::Pending>,
    copied: Option<(String, Instant, Result<(), String>)>,
}

// A manual choice is absolute. If the default catches up with it, the row
// already shows the new default. Only a click changes remembered state.
#[derive(Clone, Copy)]
struct DetailFold {
    default_open: bool,
    open: bool,
}

impl ConversationState {
    fn detail(&self, id: &str, default_open: bool) -> DetailFold {
        DetailFold {
            default_open,
            open: self.details.get(id).copied().unwrap_or(default_open),
        }
    }

    fn toggle_detail(&mut self, id: &str, fold: DetailFold) {
        if fold.open == fold.default_open {
            self.details.insert(id.to_owned(), !fold.open);
        } else {
            self.details.remove(id);
        }
    }
}

// GPUI visits a virtual list in layout order. Image navigation instead follows
// completed replies in history order, including turns represented by a summary.
// The window asks on every frame, so an unchanged history only compares after
// a mutation marked it dirty.
struct GalleryOrder {
    workspace: String,
    replies: Vec<Pictures>,
    paths: Vec<String>,
    dirty: bool,
}

impl Default for GalleryOrder {
    fn default() -> Self {
        Self {
            workspace: String::new(),
            replies: Vec::new(),
            paths: Vec::new(),
            dirty: true,
        }
    }
}

struct Pictures {
    field: String,
    revision: String,
    paths: Vec<String>,
}

fn sync_media_order(cached: &mut Option<Vec<String>>, paths: &[String], rebuilt: bool) -> bool {
    if rebuilt || cached.as_deref() != Some(paths) {
        *cached = Some(paths.to_vec());
        true
    } else {
        false
    }
}

impl GalleryOrder {
    fn invalidate(&mut self) {
        self.dirty = true;
    }

    fn paths(&mut self, history: &History, workspace: &str) -> (&[String], bool) {
        let replies = || {
            history.turns.iter().flat_map(|turn| {
                let items = history
                    .items
                    .get(&turn.id)
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                let session = &history.control.session_id;
                let last = answer(turn, items).filter(|item| can_enhance(session, turn, item));
                items
                    .iter()
                    .filter(move |item| {
                        item.kind == ItemKind::AssistantMessage
                            && item.completed
                            && item.text.complete
                            && &item.session_id == session
                            && item.turn_id == turn.id
                            && last.is_none_or(|final_item| item.id != final_item.id)
                    })
                    .chain(last)
                    .map(|item| &item.text)
            })
        };
        let mut changed = false;
        if self.workspace != workspace {
            self.workspace = workspace.to_owned();
            self.replies.clear();
            self.paths.clear();
            self.dirty = true;
            changed = true;
        }
        if !self.dirty {
            return (&self.paths, false);
        }
        self.dirty = false;
        if replies()
            .map(|text| (&text.text_ref.id, &text.text_ref.revision))
            .eq(self.replies.iter().map(|r| (&r.field, &r.revision)))
        {
            return (&self.paths, changed);
        }
        let mut known: HashMap<_, _> = std::mem::take(&mut self.replies)
            .into_iter()
            .map(|reply| (reply.field.clone(), reply))
            .collect();
        self.paths.clear();
        let mut seen = HashSet::new();
        for text in replies() {
            let reference = &text.text_ref;
            let reply = known
                .remove(&reference.id)
                .filter(|reply| reply.revision == reference.revision)
                .unwrap_or_else(|| Pictures {
                    field: reference.id.clone(),
                    revision: reference.revision.clone(),
                    paths: text
                        .preview
                        .contains("![")
                        .then(|| links::cards(&text.preview, workspace))
                        .flatten()
                        .into_iter()
                        .flatten()
                        .filter_map(|block| match block {
                            Block::Image { path, .. } => Some(path),
                            _ => None,
                        })
                        .take(512)
                        .collect(),
                });
            for path in &reply.paths {
                if self.paths.len() < 512 && seen.insert(path.clone()) {
                    self.paths.push(path.clone());
                }
            }
            self.replies.push(reply);
        }
        (&self.paths, true)
    }
}

pub(super) fn column_limit(cx: &App) -> f32 {
    theme::conversation_column(cx.global::<Appearance>().preferences.conversation_width)
}

/// A Turn has 12 px of padding on either side. The marks take another
/// 36 px on the left, balanced on the right only when there is room.
fn text_width(room: f32, limit: f32, marks: bool) -> f32 {
    (room - if marks { 60. } else { 24. }).clamp(0., limit)
}

/// Where a pane's scene stands: behind the greeting, or around the transcript column and
/// Session details `beside` it.
pub(super) fn pane_scene_place(session: bool, room: f32, beside: bool, column: f32) -> Place {
    if session {
        Place::Conversation {
            room,
            beside,
            column,
        }
    } else {
        Place::Launch
    }
}

fn transcript(p: Palette) -> Palette {
    p.transcript()
}

fn answer<'a>(turn: &'a TurnOverview, items: &'a [HistoryItem]) -> Option<&'a HistoryItem> {
    if turn.status.is_active() {
        return None;
    }
    // Prefer an expanded revision over the bounded overview, but never
    // substitute another message for an explicitly identified final answer.
    if let Some(last) = &turn.final_assistant_message {
        return Some(
            items
                .iter()
                .find(|item| {
                    item.id == last.id
                        && item.text.text_ref == last.text.text_ref
                        && item.text.complete
                })
                .unwrap_or(last),
        );
    }
    items
        .iter()
        .rev()
        .find(|i| i.kind == ItemKind::AssistantMessage && i.child_item_id.is_none())
}

impl Conversation {
    pub(super) fn invalidate_gallery(&mut self) {
        self.conversation.gallery.invalidate();
    }

    pub(super) fn sync_media_order_source(&mut self, source: Option<(String, String)>) {
        self.conversation.reset_media_source(source);
    }

    pub(super) fn disclose_find(
        &mut self,
        history: &History,
        turn: &TurnOverview,
        hit: &message::Find,
    ) {
        let key = self.key;
        let items = history
            .items
            .get(&turn.id)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let Some(item) = items
            .iter()
            .chain(&turn.user_message)
            .chain(&turn.final_assistant_message)
            .find(|item| {
                hit.matches(item) && item.session_id == turn.session_id && item.turn_id == turn.id
            })
        else {
            // The bounded page may omit earlier activity. Never substitute another Item.
            return;
        };
        // Keep the located message visible when Find closes or yields.
        if item.kind == ItemKind::UserMessage {
            self.expanded.insert(format!("user-{key}-{}", item.id));
        }
        if item.kind == ItemKind::Plan {
            self.expanded.insert(format!("plan-{key}-{}", item.id));
        }
        if turn.user_message.as_ref().is_none_or(|m| m.id != item.id)
            && answer(turn, items).is_none_or(|m| m.id != item.id)
            && matches!(
                item.kind,
                ItemKind::UserMessage | ItemKind::AssistantMessage
            )
        {
            self.expanded.insert(disclosure(key, &turn.id));
        }
    }
}

fn plain_user_message(text: &str) -> bool {
    text.starts_with(char::is_alphabetic)
        && text
            .chars()
            .all(|c| c.is_alphanumeric() || " ,!?'’\"".contains(c))
}

/// The way back to the end shows beyond this distance from it.
const FAR: Pixels = px(48.);

const TURN_TOP: Pixels = px(32.);

/// A notice of results that the agent received during its work.
fn delivers(item: &HistoryItem) -> bool {
    item.kind == ItemKind::Notice
        && (item.delegated_task_ids.as_deref()).is_some_and(|tasks| !tasks.is_empty())
}

fn away_from_end(list: &ListState) -> bool {
    let end = list.max_offset_for_scrollbar().y;
    let left = end + list.scroll_px_offset_for_scrollbar().y;
    match list.is_scrolled_to_end() {
        Some(at_end) => !at_end && left > FAR,
        // Rows below are not measured yet, or everything is in sight.
        None => !list.is_following_tail() && end > px(0.),
    }
}

fn disclosure(key: TabId, turn: &str) -> String {
    format!("turn-work-{key}-{turn}")
}

// An item can finish before the provider settles the turn. Only the engine's
// explicit final answer is a source of live pages, media or visual fences.
fn can_enhance(session: &str, turn: &TurnOverview, item: &HistoryItem) -> bool {
    !turn.status.is_active()
        && turn.session_id == session
        && item.kind == ItemKind::AssistantMessage
        && item.session_id == session
        && item.turn_id == turn.id
        && item.completed
        && item.text.complete
        && item.child_item_id.is_none()
        && turn.final_assistant_message.as_ref().is_some_and(|last| {
            last.id == item.id
                && last.turn_id == turn.id
                && last.session_id == session
                && last.kind == ItemKind::AssistantMessage
                && last.completed
                && last.child_item_id.is_none()
                && last.text.text_ref == item.text.text_ref
        })
}

impl ConversationState {
    fn reset_media_source(&mut self, source: Option<(String, String)>) {
        if self.media_source != source {
            self.media_source = source;
            self.media_order = None;
        }
    }

    pub(super) fn current_reply<'a>(
        &self,
        tab: &'a Conversation,
        page: &pages::Page,
    ) -> Option<&'a HistoryItem> {
        if tab.archive.is_some()
            || tab.generation != page.generation
            || tab.opening.is_some()
            || tab.session.as_ref() != Some(&page.session)
        {
            return None;
        }
        let history = tab.history.as_ref()?;
        if history.control.session_id != page.session
            || history.control.summary.id != page.session
            || history.control.summary.workspace != page.workspace
        {
            return None;
        }
        let pages::Origin::Reply {
            turn,
            item: expected,
            reference,
            ..
        } = &page.origin
        else {
            return None;
        };
        let turn = history.turns.iter().find(|t| &t.id == turn)?;
        let items = history
            .items
            .get(&turn.id)
            .map(Vec::as_slice)
            .unwrap_or_default();
        answer(turn, items).filter(|item| {
            can_enhance(&page.session, turn, item)
                && &item.id == expected
                && &item.text.text_ref == reference
        })
    }
}

pub(super) type ViewCx<'a> = Context<'a, Conversation>;
mod events;
pub(super) use events::Event;
// Cross-tab and window inputs for the next paint. The window
// validates the original targets again when the user acts.
#[derive(Default)]
pub(super) struct Controls {
    hit: Option<std::rc::Weak<message::Find>>,
    read_only: bool,
    pub(super) fork_pending: Option<String>,
    pub(super) deleted_forks: HashSet<String>,
    pub(super) side_retry: Option<String>,
    quotes: Vec<String>,
    /// The Turn a second Escape would stop.
    pub(super) armed: Option<String>,
    pub(super) dropping: bool,
    /// Where "Ask in side chat" would go. The inner None starts one.
    side: Option<Option<String>>,
    pub(super) import: Option<std::rc::Rc<external::Target>>,
}
impl Desktop {
    fn paint_controls(&self, key: TabId, cx: &Cx) -> Controls {
        let summary = self.summary(key, cx);
        let parent = summary.and_then(|s| s.side_chat_parent_id.as_deref());
        let quotes = parent
            .and_then(|id| {
                self.tabs
                    .values()
                    .map(|v| v.read(cx))
                    .find(|tab| tab.session.as_deref() == Some(id))
            })
            .map(|t| {
                t.draft
                    .comments
                    .iter()
                    .filter_map(|c| match c {
                        edits::ReviewComment::Reply { quote, .. } => Some(quote.clone()),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let hit = self
            .search
            .as_ref()
            .and_then(|view| view.read(cx).reveal())
            .map(std::rc::Rc::downgrade);
        Controls {
            hit,
            read_only: self.tab(key, cx).is_none_or(|t| t.composer_read_only(cx)),
            fork_pending: summary
                .and_then(|s| self.branches.pending(&s.id, true))
                .map(|op| op.token().to_owned()),
            deleted_forks: self
                .branches
                .deleted_forks
                .iter()
                .filter(|(e, _)| e == &self.model.read(cx).snapshot.epoch)
                .map(|(_, id)| id.clone())
                .collect(),
            side_retry: parent.and_then(|_| self.retryable_side_turn(key, cx)),
            quotes,
            armed: self
                .escape
                .as_ref()
                .and_then(|armed| armed.armed_turn(key))
                .map(str::to_owned),
            dropping: self.file_drag_over(key),
            side: self.quote_side_target(key, cx),
            import: self.import_target(key, cx).map(std::rc::Rc::new),
        }
    }

    pub(super) fn welcome(&self, key: TabId, width: f32, window: &Window, cx: &mut Cx) -> Div {
        let controls = self.paint_controls(key, cx);
        self.tabs[&key].update(cx, |tab, _| tab.controls = controls);
        column()
            .flex_1()
            .min_h_0()
            .relative()
            .overflow_hidden()
            .child(SceneBackdrop::new(
                &self.scene,
                pane_scene_place(false, width, false, column_limit(cx)),
            ))
            .child(self.tab_content(key, width, window, cx))
    }
}

/// A comment or an edit can grow inside the foot without changing the draft.
fn watch_growth(field: &Entity<TextareaState>, foot: EntityId, cx: &mut Cx) -> gpui::Subscription {
    let mut last = field.read(cx).fitted_rows();
    cx.observe(field, move |_, field, cx| {
        let now = field.read(cx).fitted_rows();
        if std::mem::replace(&mut last, now) != now {
            App::notify(cx, foot);
        }
    })
}

/// The queue, a request, the composer and its notices under a transcript.
#[derive(PartialEq)]
pub(super) struct Foot {
    key: TabId,
    width: f32,
    /// An edit invalidates the field itself. Only a change in its fitted height
    /// needs to move the transcript, including equal-length edits that rewrap.
    rows: usize,
}

impl Conversation {
    pub(super) fn draw_body(
        &mut self,
        &width: &f32,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> AnyElement {
        if self.archive.is_some() {
            self.archive_timeline(width, window, cx)
        } else if self.session.is_none() {
            self.welcome_content(width, window, cx)
        } else {
            self.transcript_body(width, window, cx)
        }
        .into_any_element()
    }

    pub(super) fn state<'a>(&self, cx: &'a App) -> &'a WindowState {
        self.services.window_state.read(cx)
    }
}

impl Desktop {
    pub(super) fn tab_content(
        &self,
        key: TabId,
        width: f32,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let style = StyleRefinement::default().size_full();
        let tab = self.tabs[&key].read(cx);
        let kept = Region::mount(&tab.body, width, style.clone(), window, cx);
        if tab.steps_alone() {
            return region::show(&tab.body, style, false, window);
        }
        kept
    }
}
impl Conversation {
    fn begin_column(&self, width: f32, cx: &App) -> f32 {
        let marked = self.history.as_ref().is_some_and(navigator::has_marks);
        let limit = column_limit(cx);
        let text = text_width(width, limit, marked);
        self.conversation
            .parts
            .borrow_mut()
            .begin(text, limit, &self.list);
        text
    }

    fn transcript_body(&self, width: f32, window: &mut Window, cx: &mut ViewCx) -> Div {
        self.begin_frame(window, cx);
        self.watch_parts(cx);
        let text = self.begin_column(width, cx);
        self.conversation.rows.borrow_mut().begin(rows::Look {
            width: text,
            scale: window.scale_factor(),
            palette: Palette::current(cx),
            fonts: [
                window.text_style().font_family,
                gpui_base::Theme::global(cx).tokens.typography.mono.clone(),
            ],
        });
        let Some(history) = self.history.as_ref() else {
            return div();
        };
        let weak = cx.weak_entity();
        let area = column().size_full().min_h_0().relative();
        #[cfg(feature = "driver")]
        {
            self.transcript_renders
                .set(self.transcript_renders.get() + 1);
            acceptance::visible::start_transcript(self.key, window, cx);
        }
        self.conversation.page.begin(&self.list, history);
        let timeline = list(self.list.clone(), move |index, window, cx| {
            weak.update(cx, |this, cx| this.turn_part(index, window, cx))
                .unwrap_or_else(|_| div().into_any_element())
        })
        .w_full()
        .flex_1()
        .min_h_0();
        self.beside_navigator(area, timeline, history, width, window, cx)
    }

    fn beside_navigator(
        &self,
        mut area: Div,
        timeline: gpui::List,
        history: &History,
        width: f32,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Div {
        if let Some(nav) = self.turn_navigator(history, width, window, cx) {
            let right = (width - column_limit(cx) - 48.).clamp(12., 48.);
            area = area
                .child(
                    column()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .pl(px(36.))
                        .pr(px(right - 12.))
                        .child(timeline),
                )
                .child(nav);
        } else {
            area = area.child(timeline);
        }
        area.children(self.history_scrollbar(history, window, cx))
    }

    fn history_scrollbar(
        &self,
        h: &History,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<Stateful<Div>> {
        let last = h.control.latest_turn.as_ref()?.position;
        if last < 3 {
            return None;
        }
        let first = h.turns.first()?.position;
        let generation = self.generation;
        // Keep the thumb and its capture for as long as the displayed page
        // survives. Opening or cancelling a jump only changes the read generation.
        let scroll = &self.conversation.scroll;
        let name = format!("history-scroll-{}-{}", self.key, scroll.page);
        let state = window.use_keyed_state(name.clone(), cx, |_, cx| {
            (
                cx.focus_handle().tab_index(0).tab_stop(true),
                std::rc::Rc::new(Seek {
                    scroll: scroll.clone(),
                    ..Default::default()
                }),
            )
        });
        let (focus, seek) = state.read(cx).clone();
        if let Some(ratio) = seek.released() {
            let weak = cx.weak_entity();
            window.defer(cx, move |w, cx| {
                let _ = weak.update(cx, |tab, cx| tab.seek_history(generation, ratio, w, cx));
            });
        } else if scroll.moved.get() && self.opening.is_some() {
            let weak = cx.weak_entity();
            window.defer(cx, move |_, cx| {
                let _ = weak.update(cx, |tab, cx| {
                    if tab.generation == generation && tab.cancel_turn_jump() {
                        tab.changed(cx);
                    }
                });
            });
        }
        let handle = HistoryScroll {
            list: self.list.clone(),
            first,
            last,
            newer: h.has_newer,
            seek: seek.clone(),
        };
        Some(
            div()
                .id(name)
                .absolute()
                .right_0()
                .top_0()
                .bottom_0()
                .w(px(12.))
                .role(Role::ScrollBar)
                .aria_label("Conversation position")
                .track_focus(&focus)
                .capture_any_mouse_down(move |e, w, cx| {
                    if e.button == MouseButton::Left {
                        focus.focus(w, cx);
                    }
                })
                .on_scroll(cx.listener(move |tab, e: &ScrollEvent, w, cx| {
                    cx.stop_propagation();
                    tab.scroll_marks(generation, -e.delta.pixel_delta(px(16.)).y, w, cx);
                }))
                .on_key_down(cx.listener(move |tab, e: &KeyDownEvent, w, cx| {
                    if e.keystroke.modifiers.modified() {
                        return;
                    }
                    match e.keystroke.key.as_str() {
                        "home" => tab.seek_history(generation, 0., w, cx),
                        "end" => tab.seek_history(generation, 1., w, cx),
                        "escape" if seek.start.get().is_some() => {
                            seek.cancelled.set(true);
                            seek.preview.set(None);
                            App::notify(cx, tab.body.entity_id());
                        }
                        _ => return,
                    }
                    cx.stop_propagation();
                    w.prevent_default();
                }))
                .child(handle.bar()),
        )
    }

    fn seek_history(&mut self, generation: u64, ratio: f32, w: &mut Window, cx: &mut ViewCx) {
        let Some(h) = &self.history else { return };
        let Some(last) = &h.control.latest_turn else {
            return;
        };
        if !self.scrolls_resident_page(generation) {
            return;
        }
        let generation = self.generation;
        let position = ((ratio * (last.position as f32 + 1.)) as u32).min(last.position);
        let target = navigator::Destination::at(h, position);
        if ratio < 1. {
            self.navigate_turn(generation, target, w, cx);
        } else if target.valid(self, generation, cx) {
            self.jump_latest(w, cx);
        }
    }

    pub(in crate::desktop) fn jump_latest(&mut self, w: &Window, cx: &mut ViewCx) {
        // A send, too, can start a read that replaces the source of a
        // comment. Leave that page in place while the comment is unsaved.
        if !self.can_leave_selection(cx) {
            return;
        }
        self.dismiss_selection(cx);
        let Some(h) = &self.history else { return };
        if h.needs_latest_read(self.services.submissions.read(cx).online) {
            // Keep the resident page in place until the latest read succeeds.
            // A wheel event can supersede this jump just like a Turn jump.
            self.load_destination(loading::Destination::Latest, w, cx);
        } else {
            self.cancel_turn_jump();
            self.conversation.navigator.begin(None);
            self.conversation.newer_failed = None;
            self.list.set_follow_mode(FollowMode::Tail);
            cx.notify();
        }
    }
}

/// A drag changes the preview before the next frame can dispatch its seek.
#[derive(Default)]
struct PageScroll {
    page: u64,
    moved: std::cell::Cell<bool>,
}

#[derive(Default)]
struct Seek {
    scroll: std::rc::Rc<PageScroll>,
    start: std::cell::Cell<Option<f32>>,
    cancelled: std::cell::Cell<bool>,
    preview: std::cell::Cell<Option<f32>>,
}

impl Seek {
    fn released(&self) -> Option<f32> {
        if self.start.get().is_some() {
            None
        } else {
            self.preview.take()
        }
    }
}

// A sibling of the list. Row layout holds the list's mutable borrow.
#[derive(Clone)]
struct HistoryScroll {
    list: ListState,
    first: u32,
    last: u32,
    newer: bool,
    seek: std::rc::Rc<Seek>,
}

impl HistoryScroll {
    fn bar(&self) -> gpui_base::Scrollbar {
        gpui_base::Scrollbar::vertical(self)
            .mode(gpui_base::ScrollbarMode::Always)
            .viewport_from_layout()
            .styles(|s| {
                s.track(|t| t.width(px(12.)))
                    .thumb(|t| t.min_length(px(28.)))
            })
    }
}

impl gpui_base::ScrollbarHandle for HistoryScroll {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.list.viewport_bounds()
    }

    fn content_size(&self) -> Size<Pixels> {
        let mut size = self.viewport_bounds().size;
        if self.list.max_offset_for_scrollbar().y > px(0.) {
            size.height *= self.last as f32 + 1.;
        }
        size
    }

    fn offset(&self) -> Point<Pixels> {
        let height = self.viewport_bounds().size.height;
        let ratio = self.seek.preview.get().unwrap_or_else(|| {
            if !self.newer
                && (self.list.is_following_tail() || self.list.is_scrolled_to_end() == Some(true))
            {
                return 1.;
            }
            let top = self.list.logical_scroll_top();
            let fraction = self
                .list
                .bounds_for_item(top.item_ix)
                .map_or(0., |b| top.offset_in_item / b.size.height.max(px(1.)));
            ((self.first as f32 + top.item_ix as f32 + fraction) / (self.last as f32 + 1.))
                .clamp(0., 1.)
        });
        point(px(0.), -height * self.last as f32 * ratio)
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        let range = self.viewport_bounds().size.height * self.last as f32;
        if !self.seek.cancelled.get() && range > px(0.) {
            let ratio = (-offset.y / range).clamp(0., 1.);
            if self
                .seek
                .start
                .get()
                .is_none_or(|start| (start - ratio).abs() > f32::EPSILON)
            {
                self.seek.scroll.moved.set(true);
            }
            self.seek.preview.set(Some(ratio));
        }
    }

    fn start_drag(&self) {
        let range = self.viewport_bounds().size.height * self.last as f32;
        self.seek
            .start
            .set(Some(-self.offset().y / range.max(px(1.))));
        self.seek.cancelled.set(false);
    }

    fn end_drag(&self) {
        if let (Some(start), Some(end)) = (self.seek.start.take(), self.seek.preview.get())
            && (start - end).abs() < f32::EPSILON
        {
            self.seek.preview.set(None);
        }
        self.seek.cancelled.set(false);
    }
}

impl Desktop {
    pub(super) fn conversation(
        &mut self,
        key: TabId,
        width: f32,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let p = Palette::current(cx);
        // A settled turn folds its interim replies even without scrolling.
        // Retire any embedded host hidden by that transition.
        let controls = self.paint_controls(key, cx);
        let settled = self.tabs[&key].update(cx, |tab, _| {
            tab.controls = controls;
            let live = tab.active_turn().map(|t| t.id.clone());
            let settled =
                tab.conversation.live_turn.is_some() && tab.conversation.live_turn != live;
            tab.conversation.live_turn = live;
            settled
        });
        if settled {
            self.prune_pages(key, cx);
        }
        self.tabs[&key].update(cx, |tab, cx| {
            if let Some(history) = tab.history.as_ref()
                && let Some(session) = tab
                    .session
                    .as_deref()
                    .and_then(|id| self.model.read(cx).session(id))
                && history.control.session_id == session.id
            {
                if tab.conversation.gallery_generation != tab.generation {
                    tab.conversation.gallery_generation = tab.generation;
                    tab.conversation.gallery.invalidate();
                }
                let (paths, rebuilt) = tab.conversation.gallery.paths(history, &session.workspace);
                if sync_media_order(&mut tab.conversation.media_order, paths, rebuilt)
                    && let Some(order) = tab.conversation.media_order.as_deref()
                {
                    tab.media.update(cx, |media, _| media.order_slice(order));
                }
            }
        });
        let inherited = if self.tabs[&key]
            .read(cx)
            .history
            .as_ref()
            .is_some_and(|h| h.turns.is_empty())
        {
            self.tabs[&key].update(cx, |tab, cx| tab.inherited_view(p, window, cx))
        } else {
            None
        };
        let from_fork = inherited.is_some();
        let tab = self.tabs[&key].read(cx);
        let mut area = column()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .relative();
        if let Some(view) = inherited {
            area = area.child(view);
        }
        if let Some(history) = tab.history.as_ref() {
            let reload = history.needs_latest_read(self.submissions.read(cx).online);
            if history.turns.is_empty() {
                area = area.child(fill().flex().items_center().justify_center().child(caption(
                    if from_fork {
                        "Send a message to continue this fork."
                    } else {
                        "No messages yet."
                    },
                    p,
                )));
                area = area.children(
                    self.tabs[&key]
                        .update(cx, |tab, cx| tab.archive_wait_line(None, cx))
                        .map(|line| line.mx(px(12.))),
                );
            } else {
                area = area.child(self.tab_content(key, width, window, cx));
            }
            let tab = self.tabs[&key].read(cx);

            let error = tab.conversation.newer_failed.as_ref();
            let adjacent = matches!(error, Some(paging::NewerFailure::Adjacent(..)));
            if reload || error.is_some() || away_from_end(&tab.list) {
                let label = if error.is_some() {
                    "Retry"
                } else {
                    "Jump to latest"
                };
                let generation = tab.generation;
                // It floats over the text, so its fills are opaque.
                let solid = Palette {
                    hover: p.popover.blend(p.hover),
                    pressed: p.popover.blend(p.pressed),
                    ..p
                };
                area = area.child(
                    row()
                        .absolute()
                        .bottom(px(20.))
                        .w_full()
                        .justify_center()
                        .child(
                            action(
                                format!("latest-{key}"),
                                label,
                                solid,
                                cx,
                                move |this, w, cx| {
                                    if !this.visible_conversation(key, cx)
                                        || (this.state(cx).covered() && !this.visible_find(cx))
                                        || this
                                            .tab(key, cx)
                                            .is_none_or(|t| t.generation != generation)
                                    {
                                        return;
                                    }
                                    this.release_find(key, cx);
                                    this.tabs[&key].update(cx, |tab, cx| {
                                        if adjacent {
                                            tab.retry_newer(w, cx);
                                        } else {
                                            tab.jump_latest(w, cx);
                                        }
                                    });
                                },
                            )
                            .px(px(12.))
                            .bg(p.popover)
                            .border_1()
                            .border_color(p.border)
                            .rounded_full()
                            .shadow(p.floating_shadow())
                            .text_size(px((p.ui_size - 2.).max(10.)))
                            .text_color(p.foreground)
                            .max_w_full()
                            .child(mark("arrow-down", 16., p.foreground))
                            .when_some(error, |button, error| {
                                button.child(
                                    div().min_w_0().truncate().child(error.message().to_owned()),
                                )
                            })
                            .child(label),
                        ),
                );
            }
        } else if tab.opening.is_some() {
            area = area
                .justify_center()
                .items_center()
                .child(caption("Opening session…", p));
        } else {
            area = area.justify_center().items_center().child(button(
                format!("retry-open-{key}"),
                "Retry opening session",
                p,
                cx,
                move |this, w, cx| this.tabs[&key].update(cx, |tab, cx| tab.load(w, cx)),
            ));
        }
        let tab = self.tabs[&key].read(cx);
        let rows = tab.writing_field().read(cx).fitted_rows();
        let foot = Foot {
            key,
            width: width.min(column_limit(cx) + 24.),
            rows,
        };
        let style = StyleRefinement::default()
            .w_full()
            .max_w(px(column_limit(cx) + 24.))
            .flex_shrink_0();
        let foot = Region::mount(&tab.foot, foot, style, window, cx);
        let side = tab.is_side(cx);
        let mut pane = column().size_full().min_h_0().items_center();
        // Empty forks and controls-only reads have no first list row.
        if tab.history.as_ref().is_none_or(|h| h.turns.is_empty())
            && let Some(notice) = self.tabs[&key].read(cx).workspace_notice(transcript(p), cx)
        {
            pane = pane.child(
                column()
                    .w_full()
                    .items_center()
                    .px(px(12.))
                    .pt(px(if side { 24. } else { 32. }))
                    .pb(px(24.))
                    .flex_shrink_0()
                    .child(notice),
            );
        }
        pane.child(area).child(foot)
    }

    pub(super) fn draw_foot(
        &mut self,
        foot: &Foot,
        window: &mut Window,
        cx: &mut Cx,
    ) -> AnyElement {
        let &Foot { key, width, .. } = foot;
        if !self.tabs.contains_key(&key) {
            return Empty.into_any_element();
        }
        let p = Palette::current(cx);
        if self.tabs[&key].read(cx).archive.is_some() {
            return self.tabs[&key]
                .update(cx, |tab, cx| tab.archive_foot(width, p, cx))
                .into_any_element();
        }
        self.watch_second_field(key, window, cx);
        self.tabs[&key]
            .clone()
            .update(cx, |tab, cx| tab.sync_composer_hint(window, cx));
        let request = self.tabs[&key].update(cx, |tab, cx| tab.request_card(window, cx));
        let mut foot = column().w_full().px(px(12.)).gap(px(6.)).pb(px(12.));
        let tallest = window.viewport_size().height * 0.5;
        let tray = self.tabs[&key].update(cx, |tab, cx| tab.composer_tray(request, tallest, cx));
        let mut notes = self.tabs[&key].update(cx, |tab, cx| {
            let loaded = tab.history.as_ref().map_or(0, |h| h.turns.len());
            if loaded > 0 && tab.awaits_in(loaded - 1) {
                vec![]
            } else {
                tab.awaiting_rows(cx)
            }
        });
        let notices = self.tabs[&key].update(cx, |tab, cx| tab.session_notices(cx));
        notes.extend(notices.map(IntoElement::into_any_element));
        if !notes.is_empty() {
            // Stop and Send stay in a low window, whatever stands above them.
            let room = if tray.is_some() { 0.3 } else { 1. };
            foot = foot.child(
                column()
                    .id(format!("foot-notes-{key}"))
                    .max_h(tallest * room)
                    .overflow_y_scroll()
                    .gap(px(6.))
                    .children(notes.into_iter().map(|note| div().flex_none().child(note))),
            );
        }
        let composer = if self.tabs[&key].read(cx).is_side(cx) {
            self.side_composer(key, tray, p, window, cx)
        } else {
            self.tabs[&key].update(cx, |tab, cx| tab.composer(width < 470., tray, window, cx))
        };
        let tab = self.tabs[&key].read(cx);
        if tab.history.is_none()
            && tab.active_turn().is_none()
            && self
                .summary(key, cx)
                .is_some_and(|s| s.latest_turn_status == TurnStatus::Working)
        {
            foot = foot.child(button(
                format!("check-stop-{key}"),
                "Check stop status",
                p,
                cx,
                move |this, w, cx| {
                    this.tabs[&key].update(cx, |tab, cx| tab.read_fallback_control(w, cx))
                },
            ));
        }
        foot = foot.child(composer);
        if let Some(edit) = self.edit_stopped(key, cx) {
            foot = foot.child(edit);
        }
        foot.into_any_element()
    }

    /// A queue edit and a comment grow with their text too.
    fn watch_second_field(&mut self, key: TabId, window: &mut Window, cx: &mut Cx) {
        use gpui_component::{WindowExt as _, input::AnyInputState};
        let field = match window.focused_input(cx) {
            Some(AnyInputState::Textarea(field)) => Some(field),
            _ => None,
        }
        .filter(|field| !self.tabs.values().any(|tab| tab.read(cx).input == *field));
        let id = field.as_ref().map(|field| field.entity_id());
        let tab = self.tabs[&key].read(cx);
        if tab.foot_field.as_ref().map(|(id, _)| *id) == id {
            return;
        }
        let foot = tab.foot.entity_id();
        let watch = field.map(|field| (field.entity_id(), watch_growth(&field, foot, cx)));
        self.tabs[&key].update(cx, |tab, _| tab.foot_field = watch);
    }
}
impl Conversation {
    fn workspace_notice(&self, p: Palette, cx: &App) -> Option<Div> {
        let key = self.key;

        let control = self.control()?;
        let session = &control.summary;
        if !choices::workspace::managed()
            || self.session.as_ref() != Some(&session.id)
            || control.session_id != session.id
            || session.project_id.is_some()
            || session.side_chat_parent_id.is_some()
        {
            return None;
        }
        let path = SharedString::from(session.workspace.clone());
        let limit = column_limit(cx);
        Some(
            row()
                .w_full()
                .max_w(px(limit))
                .gap(px(6.))
                .child(mark("folder", 12., faint(p)))
                .child(
                    caption(path.clone(), p)
                        .id(format!("workspace-notice-{key}"))
                        .map(|label| {
                            #[cfg(feature = "driver")]
                            let label = label.relative().child(acceptance::control_target(
                                key,
                                acceptance::Control::WorkspaceNotice,
                            ));
                            label
                        })
                        .role(Role::Label)
                        .aria_label(path.clone())
                        .min_w_0()
                        .truncate()
                        .line_height(relative(4. / 3.))
                        .text_color(faint(p))
                        .tooltip(move |w, cx| {
                            bytebite_code_native::tooltip::Tooltip::new(path.clone())
                                .max_w(px(limit))
                                .build(w, cx)
                        }),
                ),
        )
    }

    fn turn(&self, index: usize, width: f32, window: &mut Window, cx: &mut ViewCx) -> AnyElement {
        let key = self.key;

        let Some(h) = self.history.as_ref() else {
            return div().into_any_element();
        };

        let Some(turn) = h.turns.get(index) else {
            return div().into_any_element();
        };
        let p = transcript(Palette::current(cx));
        let mut heading = Vec::new();
        if index == 0 && h.before.is_some() {
            heading.push(self.older_edge(p, cx).into_any_element());
        }
        // Scroll with the loaded window, after its paging control and before lineage.
        if index == 0
            && let Some(notice) = self.workspace_notice(p, cx)
        {
            heading.push(notice.mb(px(12.)).into_any_element());
        }
        if index == 0
            && turn.position == 0
            && h.before.is_none()
            && let Some(inherited) = self.inherited_view(p, window, cx)
        {
            heading.push(inherited.into_any_element());
        }
        let mut end_told = false;
        if turn.origin == bytebite_code_contracts::TurnOrigin::Provider
            && let Some(task_id) = turn.background_task_id.clone()
            && let Some(session_id) = self.session.clone()
            && session_id == h.control.summary.id
        {
            let task = h.tasks.headers().iter().find(|t| t.id == task_id);
            // The end of a child that woke the agent names the child.
            let child = task
                .and_then(|task| task.item_id.as_deref())
                .and_then(|id| {
                    self.child_event(h, &turn.id, id, children::Told::Ended, window, cx)
                });
            if let Some(child) = child {
                end_told = true;
                heading.push(child.into_any_element());
            } else if let Some(task) = task {
                if let Some(end) = self.task_end_line(task, window, cx) {
                    end_told = true;
                    heading.push(end.into_any_element());
                }
            } else {
                heading.push(
                    button(
                        format!("background-task-{key}-{}", turn.id),
                        "View background task",
                        p,
                        cx,
                        move |_, _, cx| {
                            cx.emit(Event::ShowTask(session_id.clone(), task_id.clone()))
                        },
                    )
                    .self_start()
                    .into_any_element(),
                );
            }
        }
        if index == 0 && h.limited {
            heading.push(
                caption(
                    "Only part of this history is loaded. Search to jump to an earlier message.",
                    p,
                )
                .into_any_element(),
            );
        }
        if let Some(day) = line::day_label(h, index) {
            heading.push(
                row()
                    .w_full()
                    .justify_center()
                    .child(caption(day, p).text_color(faint(p)))
                    .into_any_element(),
            );
        }
        let first = heading.len();
        let body = column()
            .w_full()
            .max_w(px(width))
            .gap(px(12.))
            .text_size(px(p.chat_size))
            .line_height(relative(1.6))
            .children(heading);
        let mut body = self
            .conversation
            .page
            .watch(body, index, turn.position, first);
        let items = h.items.get(&turn.id).map(Vec::as_slice).unwrap_or_default();
        let user = turn
            .user_message
            .as_ref()
            .map(|first| items.iter().find(|i| i.id == first.id).unwrap_or(first))
            .or_else(|| items.iter().find(|i| i.kind == ItemKind::UserMessage));
        let asked = user.and_then(|message| self.child_asked(h, message, window, cx));
        if asked.is_some() {
            body = body.children(asked);
        } else if let Some(message) = user {
            body = body.child(self.user_bubble(message, window, cx));
        }
        if user.is_none()
            && turn.origin == bytebite_code_contracts::TurnOrigin::Provider
            && let Some(tasks) = turn.delegated_task_ids.as_deref()
            && let Some(lines) = self.child_delivery(h, &turn.id, tasks, window, cx)
        {
            body = body.child(lines);
        } else if let Some(notice) = &turn.opening_notice
            && let notice = items.iter().find(|i| i.id == notice.id).unwrap_or(notice)
            && let Some(compaction) = &notice.compaction
        {
            body = body.child(self.compaction_notice(notice, compaction, window, cx));
        } else if let Some(notice) = &turn.opening_notice
            && !end_told
        {
            let preview = caption(notice.text.preview.clone(), p);
            body = body.child(if notice.text.complete {
                preview
            } else {
                self.more_text(notice, &notice.text, preview, window, cx)
            });
        }
        let pref = SessionViewPreferences::from_setting(
            self.services.model.read(cx).setting("sessionView"),
        );
        let live = turn.status.is_active();
        let fold = disclosure(key, &turn.id);
        let expanded = self.expanded.contains(&fold);
        let final_message = answer(turn, items);
        let automatic =
            turn.compaction.is_some_and(|c| c.is_automatic()) && turn.opening_notice.is_some();
        if !automatic {
            body = body
                .children(line::automatic_resume(turn, p))
                .child(self.turn_line(turn, fold, expanded, window, cx));
        }
        let (last_tasks, work_tasks) = match task_list::place(h, turn) {
            Some((task_list::Place::Last, tasks)) => (Some(tasks), None),
            Some((task_list::Place::Work, tasks)) => (None, Some(tasks)),
            None => (None, None),
        };
        let wait = self.turn_wait(turn);
        let open = expanded || (live && wait.is_none());
        let split = wait.map(|wait| items.partition_point(|item| item.position < wait.position));
        if !open && !automatic {
            // While waiting, keep the agent's last words above the children.
            if let Some(at) = split
                && let Some(message) = items[..at].iter().rev().find(|item| {
                    item.kind == ItemKind::AssistantMessage && item.child_item_id.is_none()
                })
            {
                body = body.children(self.item(message, pref, window, cx));
            }
            body = body.children(self.kept_children(h, turn, pref, window, cx));
        }
        let mut resumed = wait.and_then(|wait| wait.resumed_at_ms);
        // Stop, steer delivery, and Requests remain live during a wait. Only
        // work before the split belongs to the disclosure.
        let wait_content = split.is_some_and(|start| {
            resumed.is_some()
                || turn.status == TurnStatus::Stopping
                || self.awaits_in(index)
                || h.request_count(turn) > 0
                || work_tasks.is_some()
                || items[start..].iter().any(|item| !work::passed(item, pref))
        });
        if (open || wait_content) && !automatic {
            let mut work = column().w_full().gap(px(4.));
            if open && let Some(cursor) = h.item_before.get(&turn.id) {
                let cursor = cursor.clone();
                let turn_id = turn.id.clone();
                work = work.child(
                    button(
                        format!("items-{key}-{turn_id}"),
                        "Load earlier activity",
                        p,
                        cx,
                        move |this, w, cx| this.older_items(turn_id.clone(), cursor.clone(), w, cx),
                    )
                    .self_start(),
                );
            }
            let seen = if !live {
                rows::Seen::Settled
            } else if self.only_seen(window, cx) {
                let hold = window
                    .focused(cx)
                    .is_some_and(|focus| focus != self.input.focus_handle(cx));
                rows::Seen::Near { hold }
            } else {
                rows::Seen::All
            };
            let jobs = background::by_item(h, &turn.id);
            // Only replace a successful delegate tool with a corresponding
            // child on this page. Keep failures and unmatched receipts.
            let resident: HashSet<_> = items
                .iter()
                .filter(|entry| entry.kind == ItemKind::Subagent && entry.child_item_id.is_none())
                .map(|entry| entry.id.as_str())
                .collect();
            let represented = |item: &HistoryItem| {
                item.work
                    .as_ref()
                    .filter(|work| work.status == WorkStatus::Succeeded)
                    .and_then(|work| work.delegated_task_id.as_deref())
                    .and_then(|task| h.child_for_task(task))
                    .is_some_and(|id| resident.contains(id))
            };
            let requests = h
                .requests
                .get(&turn.id)
                .map(Vec::as_slice)
                .unwrap_or_default();
            // An answered question stands after the item that asked it. One
            // whose item is not here comes first.
            let questions = self.placed_questions(h, turn, requests);
            let all = questions.len();
            let (mut placed, mut early) = (HashMap::<_, Vec<_>>::new(), Vec::new());
            if all > 0 {
                let here: HashSet<_> = items.iter().map(|item| item.id.as_str()).collect();
                for question in questions {
                    match question.item_id.as_deref().filter(|id| here.contains(id)) {
                        Some(id) => placed.entry(id).or_default().push(question),
                        None => early.push(question),
                    }
                }
            }
            if open && !early.is_empty() {
                work = work.children(self.receipts_at(turn, &early, all, window, cx));
            }
            let mut boundaries = items
                .iter()
                .enumerate()
                .filter(|(_, item)| placed.contains_key(item.id.as_str()))
                .map(|(at, _)| at + 1)
                .peekable();
            let mut end = 0;
            let mut offset = if open { 0 } else { split.unwrap_or(0) };
            let mut told = offset;
            loop {
                for item in &items[told..offset] {
                    if let Some(rows) = placed.get(item.id.as_str()) {
                        work = work.children(self.receipts_at(turn, rows, all, window, cx));
                    }
                }
                told = offset;
                if split == Some(offset)
                    && let Some(since) = resumed.take()
                {
                    work = work.child(self.resumed_line(turn, since, window, cx));
                }
                if offset == items.len() {
                    break;
                }
                let item = &items[offset];
                if let Some(tasks) = jobs
                    .get(item.id.as_str())
                    .filter(|tasks| background::apart(item, tasks))
                {
                    // Below the work a task that still runs has its own row.
                    for task in tasks.iter().filter(|task| live || !task.state.is_live()) {
                        work = work.child(self.background_row(task, window, cx));
                    }
                    offset += 1;
                    continue;
                }
                if represented(item) || work::passed(item, pref) {
                    offset += 1;
                    continue;
                }
                // A receipt ends the run that asked.
                if offset >= end {
                    end = if placed.is_empty() {
                        items.len()
                    } else {
                        while boundaries.next_if(|at| *at <= offset).is_some() {}
                        boundaries.peek().copied().unwrap_or(items.len())
                    };
                    if let Some(at) = split.filter(|at| *at > offset && *at < end) {
                        // A run cannot cross the second clock, even with work
                        // on both sides. Reuse this receipt boundary afterward.
                        end = at;
                    }
                }
                let run = work::run(&items[..end], offset, pref, |item| {
                    represented(item)
                        || jobs
                            .get(item.id.as_str())
                            .is_some_and(|tasks| background::apart(item, tasks))
                });
                if work::headed(&items[run.clone()]) {
                    offset = run.end;
                    work = work.children(self.row(h, index, run, pref, seen, &jobs, window, cx));
                    continue;
                }
                offset += 1;
                if user.is_some_and(|u| u.id == item.id)
                    || item.kind == ItemKind::Plan
                    || (item.kind == ItemKind::Notice && !steer::placed(item) && !delivers(item))
                    || final_message.is_some_and(|last| last.id == item.id)
                {
                    continue;
                }
                if delivers(item) {
                    let tasks = item.delegated_task_ids.as_deref().unwrap_or_default();
                    work = work.children(
                        self.child_delivery(h, &item.id, tasks, window, cx)
                            .map(IntoElement::into_any_element)
                            .or_else(|| self.item(item, pref, window, cx)),
                    );
                    continue;
                }
                if item.kind == ItemKind::Notice
                    && let Some(lines) = self.child_report(h, item, window, cx)
                {
                    work = work.child(lines);
                    continue;
                }
                if item.kind == ItemKind::Subagent && h.carries_child(&item.id) {
                    // Children that were launched together share a header. A
                    // `delegate` call between them shows as its child.
                    let mut ids = vec![item.id.as_str()];
                    while offset < end {
                        let next = &items[offset];
                        let child = next.kind == ItemKind::Subagent
                            && next.child_item_id.is_none()
                            && h.carries_child(&next.id);
                        if child {
                            ids.push(&next.id);
                        } else if !represented(next) && !work::passed(next, pref) {
                            break;
                        }
                        offset += 1;
                    }
                    work = work.children(self.child_rows(h, &ids, window, cx));
                    continue;
                }
                let row = match item.kind {
                    ItemKind::AssistantMessage
                    | ItemKind::Reasoning
                    | ItemKind::WebSearch
                    | ItemKind::CommandExecution => {
                        self.row(h, index, offset - 1..offset, pref, seen, &jobs, window, cx)
                    }
                    _ => self.item(item, pref, window, cx),
                };
                work = work.children(row);
            }
            if h.request_count(turn) > 0 {
                work = work.children(self.work_receipts(turn, requests, window, cx));
            }
            if self.awaits_in(index) {
                work = work.children(self.awaiting_rows(cx));
            }
            if turn.status == TurnStatus::Stopping && h.control.pending_requests.is_empty() {
                work = work.child(
                    row()
                        .id(format!("stopping-{key}-{}", turn.id))
                        .role(Role::Status)
                        .aria_label("Stopping…")
                        .h(px(28.))
                        .px(px(4.))
                        .text_size(px(p.ui_size))
                        .line_height(relative(1.5))
                        .text_color(fold_row::reading(p))
                        .child("Stopping…"),
                );
            }
            work = work.children(work_tasks.map(|tasks| self.task_list(h, turn, tasks, cx)));
            body = body.child(work);
        }
        if !live {
            body = body.children(self.kept_tasks(h, &turn.id, window, cx));
        }
        for item in items.iter().filter(|i| {
            matches!(i.kind, ItemKind::Notice | ItemKind::Plan)
                && i.child_item_id.is_none()
                && !(i.kind == ItemKind::Notice && (steer::placed(i) || delivers(i)))
                // The row of a child and the composer show its request.
                && !(i.kind == ItemKind::Notice && i.child_request.is_some())
                && !turn.opening_notice.as_ref().is_some_and(|n| n.id == i.id)
        }) {
            body = body.children(self.item(item, pref, window, cx));
        }
        let recovery = self.recovery_notice(turn, window, cx);
        let told = turn.limit.is_some() && recovery.is_some();
        body = body.children(recovery);
        body = body.children(outcome::unsaved_message(turn, p));
        if !told && !compaction::tells_outcome(turn, items) {
            body = body.children(self.failure_notice(turn, true, window, cx));
        }
        if let Some(last) = final_message
            && let Some(reply) = self.in_place(
                &last.turn_id,
                format!("item-{key}-{}", last.id),
                window,
                cx,
                |window, cx| self.render_item(last, pref, Some(turn), window, cx),
            )
        {
            let actions = self.reply_footer(last, window, cx);
            let actions =
                actions.when_some(self.quote_reply(last, cx), |row, button| row.child(button));
            let name = format!("reply-focus-{key}-{}", turn.id);
            let focus = window.use_keyed_state(name.clone(), cx, |_, cx| cx.focus_handle());
            let focus = focus.read(cx);
            let revealed = focus.contains_focused(window, cx);
            body = body.child(
                column()
                    .id(name)
                    .track_focus(focus)
                    .group("reply")
                    .w_full()
                    .gap(px(4.))
                    .child(reply)
                    .child(actions.children(self.reply_fork(turn, revealed, p, cx))),
            );
        } else if !live {
            body = body.children(self.reply_fork(turn, true, p, cx));
        }
        if !live {
            body = self.append_turn_files(body, turn, final_message, width, cx);
        }
        column()
            .id(self.turn_name(&turn.id))
            .w_full()
            .items_center()
            .px(px(12.))
            .pt(if index == 0 { TURN_TOP } else { px(0.) })
            .pb(px(if index + 1 == h.turns.len() { 40. } else { 24. }))
            .child(
                body.children(self.standalone_task_ends(turn, window, cx))
                    .children(last_tasks.map(|tasks| self.task_list(h, turn, tasks, cx)))
                    .children(self.archive_wait_line(Some(index), cx))
                    .children(self.fork_lines(turn, p, cx)),
            )
            .into_any_element()
    }

    fn reply_footer(&self, last: &HistoryItem, window: &mut Window, cx: &mut ViewCx) -> Div {
        let p = transcript(Palette::current(cx));
        let copy = self.message_copy(last, "Copy reply", String::new(), window, cx);
        #[cfg(feature = "driver")]
        let copy = copy.relative().child(acceptance::control_target(
            self.key,
            acceptance::Control::Output(acceptance::OutputControl::ReplyCopy),
        ));
        row()
            .h(px(24.))
            .ml(px(-4.))
            .gap(px(4.))
            .text_size(px((p.ui_size - 2.).max(10.)))
            .text_color(faint(p))
            .child(copy)
            .child(timestamp(last.created_at_ms))
    }

    fn yield_find(&self, cx: &mut ViewCx) {
        if self.key == self.state(cx).active && self.state(cx).find {
            cx.emit(Event::YieldFind);
        }
    }

    fn find_hit(&self, cx: &App) -> Option<std::rc::Rc<message::Find>> {
        let state = self.state(cx);
        if self.key != state.active || !state.find {
            return None;
        }
        self.controls.hit.as_ref()?.upgrade()
    }

    fn find_message(&self, item: &HistoryItem, cx: &App) -> Option<std::rc::Rc<message::Find>> {
        if self.opening.is_some()
            || self.session.as_ref() != Some(&item.session_id)
            || self.history.as_ref()?.control.epoch != self.services.model.read(cx).snapshot.epoch
        {
            return None;
        }
        self.find_hit(cx).filter(|hit| hit.matches(item))
    }

    /// An agent of another Session wrote this message, not the user.
    fn sender_line(&self, sender: &str, uid: &str, p: Palette, cx: &ViewCx) -> Div {
        let line = row()
            .max_w_full()
            .gap(px(4.))
            .line_height(relative(4. / 3.))
            .child(caption("From", p).text_color(faint(p)));
        let Some(session) = self.services.model.read(cx).session(sender) else {
            return line.child(caption("Unavailable session", p).text_color(faint(p)));
        };
        let title = match session.title.as_str() {
            "" => "Untitled session".to_owned(),
            title => title.to_owned(),
        };
        let target = sender.to_owned();
        // A link of the text underlines and shows no wash.
        let quiet = Palette {
            hover: transparent_black(),
            ..p
        };
        let name = SharedString::from(format!("sender-{uid}"));
        let open = action(name.clone(), title.clone(), quiet, cx, move |_, _, cx| {
            cx.emit(Event::Open(target.clone()))
        });
        line.child(
            open.flex_shrink(1.)
                .min_w_0()
                .h(px(20.))
                .font_weight(FontWeight::MEDIUM)
                .group(name.clone())
                .child(
                    caption(title, p)
                        .text_color(p.foreground)
                        .truncate()
                        .group_hover(name, |style| style.underline()),
                ),
        )
    }

    fn sent_references<'a>(
        &self,
        uid: &str,
        text: &'a str,
        complete: bool,
        p: Palette,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> (&'a str, Option<Div>) {
        if !complete {
            return (text, None);
        }
        let (text, ids) = crate::commands::split_session_references(text);
        if ids.is_empty() {
            return (text, None);
        }
        let mut tray = row().flex_wrap().gap(px(6.)).py(px(4.));
        for (index, id) in ids.into_iter().enumerate() {
            tray = tray.child(self.sent_reference(
                format!("{uid}-reference-{index}"),
                id,
                p,
                window,
                cx,
            ));
        }
        (text, Some(tray))
    }

    fn sent_reference(
        &self,
        name: String,
        id: &str,
        p: Palette,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Div {
        let model = self.services.model.read(cx);
        let title = if let Some(session) = model.session(id) {
            Some(session.title.clone())
        } else {
            let epoch = model.snapshot.epoch.clone();
            let key = format!("{name}-{epoch}-{id}");
            let workspace = self.workspace.clone();
            let target = id.to_owned();
            let saved = window.use_keyed_state(key, cx, |_, cx| {
                let job = tokio::task::spawn_blocking(move || {
                    let control = workspace.read_session_activity(&target).ok()?;
                    let row = control.summary;
                    (control.epoch == epoch
                        && control.session_id == target
                        && row.id == target
                        && row.archive.is_some()
                        && row.remote_fork.is_none()
                        && row.side_chat_parent_id.is_none())
                    .then_some(row.title)
                });
                cx.spawn(async move |state, cx| {
                    let title = job.await.ok().flatten();
                    let _ = state.update(cx, |saved, cx| {
                        *saved = Some(title);
                        cx.notify();
                    });
                })
                .detach();
                None::<Option<String>>
            });
            let Some(title) = saved.read(cx) else {
                return composer::pill(p).px(px(6.)).child("Loading session…");
            };
            title.clone()
        };
        let chip = composer::pill(p).font_weight(FontWeight::MEDIUM);
        let Some(title) = title else {
            return chip.opacity(0.5).px(px(6.)).child(
                div()
                    .truncate()
                    .child(format!("Unavailable session ({id})")),
            );
        };
        let target = id.to_owned();
        let name = SharedString::from(name);
        chip.child(
            action(
                name.clone(),
                format!("Open session {title}"),
                within_row(p),
                cx,
                move |_, _, cx| {
                    cx.emit(Event::OpenReference(target.clone()));
                },
            )
            .group(name.clone())
            .flex_shrink(1.)
            .min_w_0()
            .h(px(24.))
            .px(px(6.))
            .gap(px(4.))
            .child(mark("chat", 14., p.foreground))
            .child(
                div()
                    .truncate()
                    .group_hover(name, |s| s.underline())
                    .child(title),
            ),
        )
    }

    fn user_bubble(&self, item: &HistoryItem, window: &mut Window, cx: &mut ViewCx) -> AnyElement {
        let key = self.key;
        let p = transcript(Palette::current(cx));
        let uid = format!("user-{key}-{}", item.id);
        #[cfg(test)]
        self.note_state(&uid, window, cx);
        let steer = steer::read(item);
        let text = steer
            .as_ref()
            .map_or(item.text.preview.as_str(), |steer| steer.words);
        let has_text = !text.is_empty() || !item.text.complete;
        let (text, references) =
            self.sent_references(&uid, text, item.text.complete, p, window, cx);
        let guess = text.lines().nth(7).is_some() || text.chars().take(601).count() > 600;
        let long = self.overflows(&uid, guess);
        let hit = self.find_message(item, cx);
        let folded = !self.expanded.contains(&uid);
        let mut root = column()
            .group("user-message")
            .w_full()
            .items_end()
            .gap(px(4.));
        if let Some(files) = self.sent_attachments(item, p, window, cx) {
            root = root.child(files);
        }
        let skills = message_copy::skill_line(item);
        let mut inner = column()
            .px(px(12.))
            .py(px(8.))
            .max_w(relative(0.8))
            .bg(p.user_message)
            .rounded(px(16.))
            .text_color(p.foreground);
        if let Some(sender) = item.sender_session_id.as_deref() {
            inner = inner.child(self.sender_line(sender, &uid, p, cx));
        }
        if !skills.is_empty() {
            inner = inner.child(
                caption(skills.clone(), p)
                    .text_size(px(p.code_size))
                    .font_family(crate::scene::mono_font_family(cx)),
            );
        }
        let referenced = references.is_some();
        inner = inner.children(references);
        if !item.text.complete {
            let preview = column().child(text.to_owned());
            inner = inner.child(self.more_text(item, &item.text, preview, window, cx));
        } else if !text.is_empty() {
            let content = div();
            let content = if let Some(hit) = &hit {
                let mut visible;
                let item = if !referenced {
                    item
                } else {
                    visible = item.clone();
                    visible.text.preview = text.to_owned();
                    &visible
                };
                content.child(message::found(&uid, item, p, hit, window, cx))
            } else if !plain_user_message(text) {
                let document = self.document(&uid, &item.turn_id, text, cx);
                let text = if steer.is_some() || referenced {
                    text.into()
                } else {
                    message::Text::of(&item.text, None)
                };
                let files = self.text_files(item, cx);
                content.child(message::owned(
                    &uid, &document, text, true, files, p, window, cx,
                ))
            } else {
                let name = SharedString::from(format!("text-{uid}"));
                let text = text.to_owned();
                content.child(gpui_base::SelectableText::new(name, text).in_paint_order())
            };
            let foot = fold::Foot {
                height: 176.,
                shown: folded,
                fade: Some((px(176. * 0.3), p.user_message)),
            };
            inner = inner.child(self.foldable(&uid, long, content, foot, cx));
            if long {
                let label = if folded {
                    "Show full message"
                } else {
                    "Show less"
                };
                let toggle = button(uid.clone(), label, p, cx, move |this, _, cx| {
                    this.fold(&uid, cx)
                });
                inner = inner.child(
                    notices::sized(toggle, 24., p)
                        .aria_expanded(!folded)
                        .mt(px(4.))
                        .ml(px(-8.))
                        .self_start()
                        .text_color(faint(p)),
                );
            }
        }
        let sent = item.sender_session_id.is_some();
        if sent || !skills.is_empty() || has_text {
            root = root.child(inner);
        }
        if let Some(line) = steer.and_then(|steer| self.steer_delivery(item, steer.status, p, cx)) {
            return root.child(line).into_any_element();
        }
        let mut actions = row()
            .h(px(24.))
            .gap(px(4.))
            .text_size(px((p.ui_size - 2.).max(10.)))
            .text_color(faint(p));
        let mut shown = false;
        if !skills.is_empty() || has_text {
            let name = format!("copy-focus-{}", item.id);
            let focus = window.use_keyed_state(name, cx, |_, cx| cx.focus_handle());
            let focus = focus.read(cx).clone().tab_index(0).tab_stop(true);
            // The keyboard shows the whole row, the time too.
            shown = focus.is_focused(window);
            actions = actions.child(
                self.message_copy(item, "Copy message", skills, window, cx)
                    .track_focus(&focus)
                    .when(!shown, |el| el.opacity(0.))
                    .group_hover("user-message", |s| s.opacity(1.)),
            );
        }
        root.child(
            actions.child(
                div()
                    .when(!shown, |el| el.opacity(0.))
                    .group_hover("user-message", |s| s.opacity(1.))
                    .child(timestamp(item.created_at_ms)),
            ),
        )
        .into_any_element()
    }

    fn item(
        &self,
        item: &HistoryItem,
        pref: SessionViewPreferences,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<AnyElement> {
        self.render_item(item, pref, None, window, cx)
    }

    fn render_item(
        &self,
        item: &HistoryItem,
        pref: SessionViewPreferences,
        final_turn: Option<&TurnOverview>,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<AnyElement> {
        let key = self.key;
        let p = transcript(Palette::current(cx));

        let id = format!("item-{key}-{}", item.id);
        let mut body = column().w_full().gap(px(5.));
        match item.kind {
            ItemKind::UserMessage => return Some(self.user_bubble(item, window, cx)),
            ItemKind::AssistantMessage => {
                let text = &item.text.preview;
                #[cfg(test)]
                self.note_state(&id, window, cx);
                #[cfg(feature = "driver")]
                if let Some(probe) = acceptance::visible::reply(
                    key,
                    &item.session_id,
                    &item.turn_id,
                    &self.revealed(&id, text, cx),
                    cx,
                ) {
                    body = body.relative().child(probe);
                }
                #[cfg(feature = "driver")]
                if text.starts_with("Codex peer is working.")
                    && self.active_turn().is_some_and(|turn| {
                        turn.id == item.turn_id
                            && turn.session_id == item.session_id
                            && turn.status == TurnStatus::Working
                    })
                {
                    body = body.relative().children(acceptance::render::target(
                        key,
                        acceptance::render::Input::Send,
                        &item.session_id,
                        &item.turn_id,
                        cx,
                    ));
                }
                let rich = final_turn.is_some_and(|turn| can_enhance(&item.session_id, turn, item))
                    && self.session.as_ref() == Some(&item.session_id)
                    && self.opening.is_none()
                    && self.history.as_ref().is_some_and(|h| {
                        h.control.session_id == item.session_id
                            && h.control.summary.id == item.session_id
                            && self
                                .summary(cx)
                                .is_some_and(|s| s.workspace == h.control.summary.workspace)
                    });
                if !item.text.complete {
                    // A bounded preview may cut through a code fence or table.
                    // It must not offer actions on an incomplete document.
                    let preview = body.child(text.clone());
                    body = self.more_text(item, &item.text, preview, window, cx);
                    return Some(body.into_any_element());
                }
                let hit = self.find_message(item, cx);
                if !rich {
                    if let Some(hit) = &hit {
                        self.reads_item(&item.id);
                        return Some(
                            body.child(message::found(&id, item, p, hit, window, cx))
                                .into_any_element(),
                        );
                    }
                    if let Some(parts) = self.pictured(item, p, window, cx) {
                        return Some(body.children(parts).into_any_element());
                    }
                    let document = self.document(&id, &item.turn_id, text, cx);
                    if !item.completed
                        && self
                            .active_turn()
                            .is_some_and(|turn| turn.id == item.turn_id)
                    {
                        self.conversation.shown.borrow_mut().live_reply =
                            Some(document.entity_id());
                    }
                    let run = self.history.as_ref().and_then(|h| h.text_run(item));
                    body = body.child(message::owned(
                        &id,
                        &document,
                        message::Text::of(&item.text, run),
                        item.completed,
                        self.text_files(item, cx),
                        p,
                        window,
                        cx,
                    ));
                    return Some(body.into_any_element());
                }
                let selection = self.passage_handler(item, cx);
                let workspace = self.summary(cx)?.workspace.clone();
                let workspace = workspace.as_str();
                let cards = self.reply_cards(item, workspace);
                let part = hit
                    .as_ref()
                    .zip(cards.as_ref())
                    .and_then(|(hit, cards)| hit.part(item, cards));
                // A match in the label of a card shows that label as text.
                if let Some(cards) = cards.filter(|_| hit.is_none() || part.is_some()) {
                    let generation = self.generation;
                    let media = self.media.clone();
                    let kept = final_turn
                        .filter(|_| hit.is_none())
                        .map_or(cards.len(), |turn| self.blocks_in_reply(turn, &cards, cx));
                    for (index, block) in cards.iter().enumerate().take(kept) {
                        let node = format!(
                            "{id}-{}-{}-{index}",
                            generation, item.text.text_ref.revision
                        );
                        let audio = matches!(block, Block::Audio { .. });
                        body = body.child(match block {
                            Block::Markdown(text) => {
                                let files = self.message_files(&item.session_id, workspace, cx);
                                let find = part
                                    .as_ref()
                                    .filter(|(at, _)| *at == index)
                                    .map(|(_, hit)| hit);
                                let document = find
                                    .is_none()
                                    .then(|| self.document(&node, &item.turn_id, text, cx));
                                message::reply(
                                    &node,
                                    text,
                                    p,
                                    message::Interactions {
                                        faint: false,
                                        files,
                                        selection: selection.clone(),
                                        find,
                                        document: document.as_ref(),
                                    },
                                    window,
                                    cx,
                                )
                            }
                            Block::Page { label, path } => self.page_link(
                                pages::Page {
                                    tab: key,
                                    generation,
                                    origin: pages::Origin::Reply {
                                        turn: item.turn_id.clone(),
                                        item: item.id.clone(),
                                        reference: item.text.text_ref.clone(),
                                        index,
                                    },
                                    session: item.session_id.clone(),
                                    workspace: workspace.to_owned(),
                                    id: node,
                                    label: label.clone(),
                                    path: path.clone(),
                                },
                                window,
                                cx,
                            ),
                            Block::Audio { label, path } | Block::Image { label, path } => {
                                let session = &item.session_id;
                                let card = media.update(cx, |media, cx| {
                                    media.render_item(
                                        session,
                                        path,
                                        label,
                                        if audio {
                                            crate::media::Card::Audio(&node)
                                        } else {
                                            crate::media::Card::Image(&node)
                                        },
                                        p,
                                        window,
                                        cx,
                                    )
                                });
                                div().id(node).w_full().child(card).into_any_element()
                            }
                            Block::File { label, path } => {
                                let session = item.session_id.clone();
                                let path = path.clone();
                                button(node, label.clone(), p, cx, move |this, w, cx| {
                                    this.file_link(
                                        &session,
                                        links::FileReference::at_path(path.clone()),
                                        w,
                                        cx,
                                    )
                                })
                                .text_color(p.accent)
                                .into_any_element()
                            }
                        });
                    }
                } else {
                    // Settlement keeps the document the reply streamed into.
                    // Find draws its own, with the hit marked.
                    let document = hit
                        .is_none()
                        .then(|| self.document(&id, &item.turn_id, text, cx));
                    let files = text
                        .contains([']', '`'])
                        .then(|| self.message_files(&item.session_id, workspace, cx))
                        .flatten();
                    body = body.child(message::reply(
                        &id,
                        message::Text::of(&item.text, None),
                        p,
                        message::Interactions {
                            faint: false,
                            files,
                            selection,
                            find: hit.as_ref(),
                            document: document.as_ref(),
                        },
                        window,
                        cx,
                    ));
                }
            }
            ItemKind::Notice if item.compaction.is_some() => {
                let compaction = item.compaction.as_ref()?;
                return Some(self.compaction_notice(item, compaction, window, cx));
            }
            ItemKind::Notice if compaction::inline(item) => {
                return self.inline_compaction(item, window, cx);
            }
            ItemKind::Notice if steer::read(item).is_some() => {
                return Some(self.user_bubble(item, window, cx));
            }
            ItemKind::Notice if steer::placed(item) => return None,
            ItemKind::Plan => return self.plan_card(item, &id, window, cx),
            ItemKind::Notice => {
                body = body.child(notices::plain(None, item.text.preview.clone(), p));
                if !item.text.complete {
                    body = self.more_text(item, &item.text, body, window, cx);
                }
            }
            _ => {
                let reasoning = item.kind == ItemKind::Reasoning;
                if reasoning && pref.reasoning == ReasoningDetail::Hidden {
                    return None;
                }
                let fold = self.item_fold(&id, item, pref);
                let open = fold.open;
                let (glyph, label) = match item.kind {
                    ItemKind::Reasoning => ("brain", "Thinking"),
                    ItemKind::Tool | ItemKind::McpToolCall => (work::glyph(item), "Tool call"),
                    ItemKind::WebSearch => ("globe", "Web search"),
                    ItemKind::FileChange => ("pencil", "Changes"),
                    ItemKind::Subagent => ("robot", "Subagent"),
                    _ => ("terminal", "Command"),
                };
                let title = match item.kind {
                    ItemKind::McpToolCall => work::target(item),
                    _ => item.work.as_ref().map(|w| w.title.preview.clone()),
                }
                .filter(|title| !title.is_empty())
                .unwrap_or_else(|| label.to_owned());
                let color = if item
                    .work
                    .as_ref()
                    .is_some_and(|w| w.status == WorkStatus::Failed)
                {
                    p.danger
                } else {
                    p.muted
                };
                if reasoning && item.text.preview.trim().is_empty() {
                    // Its first words draw the line.
                    self.reads_item(&item.id);
                    return None;
                }
                let failed = color == p.danger;
                let line = fold_row::Line {
                    glyph,
                    tint: failed.then_some(color),
                    label: div().child(div().min_w_0().truncate().child(title.clone())),
                    trailing: None,
                    inline: false,
                };
                body = body.gap(px(4.)).child(
                    line.opens(id.clone(), title, fold, p, window, cx)
                        .h(px(28.)),
                );
                if open && reasoning && item.text.complete {
                    let text = &item.text.preview;
                    let document = self.document(&id, &item.turn_id, text, cx);
                    let run = self.history.as_ref().and_then(|h| h.text_run(item));
                    body = body.child(
                        div()
                            .id(format!("output-{key}-{}", item.id))
                            .w_full()
                            .overflow_y_scroll()
                            .max_h(px(320.))
                            .pl(px(24.))
                            .child(message::thought(
                                &id,
                                &document,
                                message::Text::of(&item.text, run),
                                item.completed,
                                self.text_files(item, cx),
                                p,
                                window,
                                cx,
                            )),
                    );
                } else if open {
                    self.reads_item(&item.id);
                    let output = item
                        .work
                        .as_ref()
                        .map(|w| &w.output)
                        .filter(|v| !v.preview.is_empty())
                        .unwrap_or(&item.text);
                    let text = div()
                        .id(format!("output-{key}-{}", item.id))
                        .overflow_y_scroll()
                        .child(output.preview.clone());
                    let preview = column().child(if reasoning {
                        text.max_h(px(320.))
                            .text_size(px(p.ui_size))
                            .line_height(relative(1.5))
                            .text_color(faint(p))
                    } else {
                        text.max_h(px(280.))
                            .px(px(12.))
                            .py(px(8.))
                            .rounded(px(12.))
                            .bg(p.code)
                            .text_size(px(p.code_size))
                            .font_family(crate::scene::mono_font_family(cx))
                    });
                    body = body.child(fold_row::opened().child(if output.complete {
                        preview
                    } else {
                        self.more_text(item, output, preview, window, cx)
                    }));
                }
            }
        }
        Some(body.into_any_element())
    }

    /// Opens the files that a message of this Session names.
    fn text_files(&self, item: &HistoryItem, cx: &ViewCx) -> Option<message::FileLinks> {
        // A text that still grows draws its next words without this row.
        let named = !item.completed || item.text.preview.contains([']', '`']);
        if self.archive.is_some() || !named {
            return None;
        }
        let summary = self.summary(cx).filter(|s| s.id == item.session_id)?;
        self.message_files(&item.session_id, &summary.workspace, cx)
    }

    /// The parts of a finished reply inside the work that shows pictures. Other
    /// links stay links there: only the answer of a Turn brings live cards.
    fn pictured(
        &self,
        item: &HistoryItem,
        p: Palette,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<Vec<AnyElement>> {
        if !item.completed || self.archive.is_some() || !item.text.preview.contains("![") {
            return None;
        }
        let summary = self.summary(cx).filter(|s| s.id == item.session_id)?;
        let workspace = summary.workspace.clone();
        let cards = self
            .reply_cards(item, &workspace)
            .filter(|cards| cards.iter().any(|c| matches!(c, Block::Image { .. })))?;
        let revision = &item.text.text_ref.revision;
        let parts = cards.iter().enumerate().map(|(index, block)| {
            let node = format!("item-{}-{}-{revision}-{index}", self.key, item.id);
            match block {
                Block::Markdown(text) => {
                    let document = self.document(&node, &item.turn_id, text, cx);
                    let files = self.message_files(&item.session_id, &workspace, cx);
                    message::owned(&node, &document, text, true, files, p, window, cx)
                }
                Block::Image { label, path } => {
                    let card = self.media.update(cx, |media, cx| {
                        let card = crate::media::Card::Image(&node);
                        media.render_item(&item.session_id, path, label, card, p, window, cx)
                    });
                    div().id(node).w_full().child(card).into_any_element()
                }
                Block::Page { label, path }
                | Block::Audio { label, path }
                | Block::File { label, path } => {
                    let (session, path) = (item.session_id.clone(), path.clone());
                    button(node, label.clone(), p, cx, move |this, w, cx| {
                        let file = links::FileReference::at_path(path.clone());
                        this.file_link(&session, file, w, cx)
                    })
                    .text_color(p.accent)
                    .into_any_element()
                }
            }
        });
        Some(parts.collect())
    }

    fn item_fold(&self, id: &str, item: &HistoryItem, pref: SessionViewPreferences) -> DetailFold {
        let open = match item.kind {
            ItemKind::Reasoning => pref.reasoning == ReasoningDetail::Open,
            ItemKind::CommandExecution => pref.command_output == ToolDetail::Open,
            _ => pref.tool_calls == ToolDetail::Open || !item.completed,
        };
        self.conversation.detail(id, open)
    }

    fn toggle_detail(&mut self, id: &str, fold: DetailFold, cx: &mut ViewCx) {
        self.yield_find(cx);
        self.conversation.toggle_detail(id, fold);
        cx.notify();
    }

    fn fold(&mut self, id: &str, cx: &mut ViewCx) {
        self.yield_find(cx);
        if id.starts_with("turn-work-") {
            cx.emit(Event::Prune);
        }
        self.toggle_row(id, cx);
    }

    // A background task is no Find hit, so its details leave the match lit.
    fn toggle_row(&mut self, id: &str, cx: &mut ViewCx) {
        if !self.expanded.remove(id) {
            self.expanded.insert(id.to_owned());
        }
        cx.notify();
    }

    fn more_text(
        &self,
        item: &HistoryItem,
        value: &HistoryTextValue,
        preview: Div,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Div {
        let Some(turn) = self.history.as_ref().and_then(|history| {
            history
                .turns
                .iter()
                .find(|turn| turn.id == item.turn_id && turn.session_id == item.session_id)
        }) else {
            return preview;
        };
        let revision = history_page::Revision::Message(
            item.id.clone(),
            value.text_ref.clone(),
            value.byte_length.clone(),
        );
        let Some(scope) = history_page::Scope::new(self, turn, revision) else {
            return preview;
        };
        scope.message(self, value, item.completed, preview, window, cx)
    }
}
#[cfg(test)]
mod scrollbar_tests {
    use super::*;
    use ::core::prelude::v1::test;

    struct Transcript(HistoryScroll);

    impl Render for Transcript {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .relative()
                .size(px(200.))
                .child(
                    list(self.0.list.clone(), |_, _, _| {
                        div().h(px(60.)).into_any_element()
                    })
                    .size_full(),
                )
                // Its own box, as in the conversation: beside a full-height list
                // the bar would otherwise lie below it.
                .child(
                    div()
                        .absolute()
                        .right_0()
                        .top_0()
                        .bottom_0()
                        .w(px(12.))
                        .child(self.0.bar()),
                )
        }
    }

    #[gpui::test]
    fn measuring_a_possible_width_keeps_the_composer_caret_on_its_line(cx: &mut TestAppContext) {
        struct Editor(Entity<TextareaState>);

        impl Render for Editor {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                Textarea::new(&self.0)
            }
        }

        cx.update(gpui_component::init);
        let cx = cx.add_empty_window();
        let field = cx.update(|window, cx| {
            cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(1, 8)
                    .default_value(
                        "İstanbul'da bir küçük yazı, iki satır ve bir emoji 🦀. ".repeat(4),
                    )
            })
        });
        let editor = cx.update(|_, cx| cx.new(|_| Editor(field.clone())));
        let space = |width| {
            size(
                AvailableSpace::Definite(px(width)),
                AvailableSpace::MinContent,
            )
        };
        let lines = |cx: &App| {
            let map = field.read(cx).display_map();
            (map.wrap_row_count(), map.version())
        };
        cx.draw(point(px(0.), px(0.)), space(500.), |_, _| {
            editor.clone().into_any_element()
        });
        let before = cx.update(|_, cx| lines(cx));
        assert!(
            (2..8).contains(&before.0),
            "unexpected initial count: {before:?}"
        );
        // Flex layout probes a narrow column, then gives this field its original width.
        cx.draw(point(px(0.), px(0.)), space(500.), |window, cx| {
            let mut probe = editor.clone().into_any_element();
            let narrow = probe.layout_as_root(space(92.), window, cx);
            assert!(narrow.height > field.read(cx).text_bounds().unwrap().size.height);
            assert_eq!(lines(cx), before, "measuring moved the displayed text");
            editor.clone().into_any_element()
        });
        for width in [120., 640.] {
            cx.draw(point(px(0.), px(0.)), space(width), |_, _| {
                editor.clone().into_any_element()
            });
            field.read_with(cx, |state, _| {
                let rows = state.display_map().wrap_row_count().clamp(1, 8) as f32;
                let height = state.text_bounds().unwrap().size.height;
                let fitted = state.line_height().unwrap() * rows;
                assert!(
                    (height - fitted).abs() <= px(1.),
                    "{height:?} vs {fitted:?}"
                );
            });
        }
    }

    #[cfg(target_os = "macos")]
    #[gpui::test]
    fn a_stationary_cursor_settles_once_after_scrolling_past_text(cx: &mut TestAppContext) {
        struct Rows(ListState);
        impl Render for Rows {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                list(self.0.clone(), |index, _, _| {
                    div()
                        .h(px(50.))
                        .w_full()
                        .when(index % 2 == 0, |row| row.cursor_text())
                        .into_any_element()
                })
                .size(px(100.))
            }
        }
        let rows = ListState::new(8, ListAlignment::Top, px(50.)).measure_all();
        let (_, cx) = cx.add_window_view(|_, _| Rows(rows.clone()));
        let at = point(px(10.), px(10.));
        let scroll = |delta: f32, w: &mut Window, cx: &mut App| {
            w.dispatch_event(
                PlatformInput::Scroll(ScrollEvent {
                    position: at,
                    delta: ScrollDelta::Pixels(point(px(0.), px(-delta))),
                    ..Default::default()
                }),
                cx,
            );
            w.draw(cx).clear(cx);
        };
        cx.update(|w, _| w.activate_window());
        cx.run_until_parked();
        cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            w.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent {
                    position: at,
                    ..Default::default()
                }),
                cx,
            );
        });
        assert_eq!(cx.cursor_style(), CursorStyle::IBeam);
        cx.update(|w, cx| scroll(50., w, cx));
        assert_eq!(rows.logical_scroll_top().item_ix, 1);
        assert_eq!(cx.cursor_style(), CursorStyle::IBeam);
        cx.run_until_parked();
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(60));
        cx.update(|w, cx| scroll(1., w, cx));
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(60));
        cx.run_until_parked();
        assert_eq!(cx.cursor_style(), CursorStyle::IBeam);
        // A key release need not paint a frame. The final shape must still arrive.
        cx.update(|w, cx| {
            w.dispatch_event(
                PlatformInput::KeyUp(KeyUpEvent {
                    keystroke: Keystroke::parse("x").unwrap(),
                }),
                cx,
            );
        });
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(100));
        cx.run_until_parked();
        assert_eq!(cx.cursor_style(), CursorStyle::Arrow);
        cx.update(|w, cx| scroll(50., w, cx));
        assert_eq!(cx.cursor_style(), CursorStyle::Arrow);
        cx.update(|w, cx| {
            w.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent {
                    position: point(px(11.), px(10.)),
                    ..Default::default()
                }),
                cx,
            );
        });
        assert_eq!(cx.cursor_style(), CursorStyle::IBeam);
        cx.update(|w, cx| {
            w.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent {
                    position: at,
                    ..Default::default()
                }),
                cx,
            );
            scroll(50., w, cx);
        });
        assert_eq!(cx.cursor_style(), CursorStyle::IBeam);
        cx.update(|w, cx| {
            w.dispatch_event(
                PlatformInput::MouseDown(MouseDownEvent {
                    position: at,
                    button: MouseButton::Left,
                    ..Default::default()
                }),
                cx,
            );
        });
        assert_eq!(cx.cursor_style(), CursorStyle::Arrow);
    }

    #[gpui::test]
    fn trackpad_events_between_frames_keep_the_reader_in_a_growing_conversation(
        cx: &mut TestAppContext,
    ) {
        let list = ListState::new(10, ListAlignment::Top, px(240.)).measure_all();
        list.set_follow_mode(FollowMode::Tail);
        let (_, cx) = cx.add_window_view(|_, _| {
            Transcript(HistoryScroll {
                list: list.clone(),
                first: 0,
                last: 9,
                newer: false,
                seek: Default::default(),
            })
        });
        let scroll = |delta: f32, w: &mut Window, cx: &mut App| {
            w.dispatch_event(
                PlatformInput::Scroll(ScrollEvent {
                    position: point(px(100.), px(80.)),
                    delta: ScrollDelta::Pixels(point(px(0.), px(delta))),
                    ..Default::default()
                }),
                cx,
            );
        };
        cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            assert!(list.is_following_tail());
            scroll(0.5, w, cx);
            w.draw(cx).clear(cx);
            assert!(
                !list.is_following_tail(),
                "even a fractional step leaves the live tail"
            );
            // A reversal before paint must not throw out the first movement.
            scroll(24., w, cx);
            scroll(-3., w, cx);
            w.draw(cx).clear(cx);
            let before = list.logical_scroll_top();
            assert_eq!(before.item_ix, 6);
            assert_eq!(before.offset_in_item, px(18.5));
            list.splice(10..10, 1);
            w.draw(cx).clear(cx);
            assert_eq!(list.logical_scroll_top(), before);
            assert_eq!(list.is_scrolled_to_end(), Some(false));
            scroll(-500., w, cx);
            // An incoming Turn can arrive between the wheel event and paint.
            list.splice(11..11, 1);
            w.draw(cx).clear(cx);
            assert!(
                list.is_following_tail(),
                "scrolling back to the end resumes following even when the reply grows"
            );
            assert_eq!(
                list.bounds_for_item(11).unwrap().bottom(),
                list.viewport_bounds().bottom(),
                "the new Turn is in sight on that very frame"
            );
        });
    }

    #[gpui::test]
    fn an_unfinished_layout_does_not_scroll_back_to_the_previous_turn(cx: &mut TestAppContext) {
        struct Paged(ListState, std::rc::Rc<std::cell::Cell<Option<f32>>>);
        impl Render for Paged {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let height = self.1.clone();
                list(self.0.clone(), move |index, _, _| {
                    let height = if index == 0 {
                        500.
                    } else {
                        height.get().unwrap_or(20.)
                    };
                    div().h(px(height)).into_any_element()
                })
                .size(px(200.))
            }
        }

        let height = std::rc::Rc::new(std::cell::Cell::new(Some(500.)));
        let list = ListState::new(2, ListAlignment::Top, px(0.));
        let status = height.clone();
        list.set_item_measurement_readiness(move |index, _| index == 0 || status.get().is_some());
        list.set_follow_mode(FollowMode::Tail);
        let (_, cx) = cx.add_window_view(|_, _| Paged(list.clone(), height.clone()));
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            let end = list.logical_scroll_top();
            assert_eq!(end.item_ix, 1);
            assert_eq!(end.offset_in_item, px(300.));
            list.scroll_to(ListOffset {
                item_ix: 0,
                offset_in_item: px(0.),
            });
            window.draw(cx).clear(cx);
            height.set(None);
            list.scroll_to_end();
            window.draw(cx).clear(cx);
            assert_eq!(list.logical_scroll_top(), end);
            assert_eq!(list.is_scrolled_to_end(), None);
            assert!(list.bounds_for_item(1).is_none());
            // Pausing or changing direction does not make the old height final.
            list.pause_following_tail();
            let paused = list.is_scrolled_to_end();
            list.scroll_by(px(-40.));
            window.draw(cx).clear(cx);
            assert_eq!(list.logical_scroll_top().offset_in_item, px(260.));
            // Two deltas before the next paint reach the previous end.
            list.scroll_by(px(20.));
            list.scroll_by(px(20.));
            assert!(!list.is_following_tail());
            assert_eq!(paused, None);
            assert_eq!(list.is_scrolled_to_end(), None);
            list.scroll_by(px(4000.));
            assert_eq!(list.logical_scroll_top(), end);
            height.set(Some(2000.));
            window.draw(cx).clear(cx);
            assert_eq!(list.logical_scroll_top(), end);
            assert!(!list.is_following_tail());
            assert_eq!(list.is_scrolled_to_end(), Some(false));
        });
    }

    #[gpui::test]
    fn removing_a_heading_near_the_bottom_does_not_resume_following(cx: &mut TestAppContext) {
        struct Paged(ListState);

        impl Render for Paged {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let paged = self.0.item_count() > 1;
                list(self.0.clone(), move |index, _, _| {
                    if !paged {
                        return div().h(px(260.)).into_any_element();
                    }
                    if index == 0 {
                        return div().h(px(100.)).into_any_element();
                    }
                    // The heading went to the new first Turn. Its message
                    // had been 10 px above the viewport, 10 px from the tail.
                    canvas(
                        |bounds, window, _| {
                            let mut view = window.content_mask().bounds;
                            view.origin.y = bounds.top() + px(10.);
                            window.request_autoscroll(view);
                        },
                        |_, _, _, _| (),
                    )
                    .h(px(220.))
                    .w_full()
                    .into_any_element()
                })
                .size(px(200.))
            }
        }

        let rows = ListState::new(1, ListAlignment::Top, px(0.));
        rows.set_follow_mode(FollowMode::Tail);
        rows.scroll_to(ListOffset {
            item_ix: 0,
            offset_in_item: px(50.),
        });
        let (_, cx) = cx.add_window_view(|_, _| Paged(rows.clone()));
        cx.update(|w, cx| w.draw(cx).clear(cx));
        assert!(!rows.is_following_tail());
        rows.splice(0..0, 1);
        cx.update(|w, cx| w.draw(cx).clear(cx));
        assert_eq!(
            rows.logical_scroll_top(),
            ListOffset {
                item_ix: 1,
                offset_in_item: px(10.)
            }
        );
        assert!(!rows.is_following_tail());
    }

    #[gpui::test]
    fn dragging_across_unloaded_turns_seeks_only_on_release(cx: &mut TestAppContext) {
        let list = ListState::new(10, ListAlignment::Top, px(0.)).measure_all();
        let seek = std::rc::Rc::new(Seek::default());
        let (_, cx) = cx.add_window_view(|_, _| {
            Transcript(HistoryScroll {
                list: list.clone(),
                first: 0,
                last: 99,
                newer: true,
                seek: seek.clone(),
            })
        });
        cx.update(|w, cx| w.draw(cx).clear(cx));
        let end = point(px(195.), px(199.));
        cx.simulate_mouse_down(
            point(px(195.), px(12.)),
            MouseButton::Left,
            Modifiers::default(),
        );
        assert!(seek.start.get().is_some(), "the press takes the thumb");
        cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
        cx.update(|w, cx| w.draw(cx).clear(cx));
        assert_eq!(seek.released(), None);
        assert_eq!(list.logical_scroll_top().item_ix, 0);
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        assert_eq!(seek.released(), Some(1.));
        assert_eq!(seek.released(), None);
    }
}

#[cfg(test)]
mod final_reply_tests {
    use super::{HistoryItem, TurnOverview, TurnStatus, answer, can_enhance};
    use serde_json::json;

    #[test]
    fn only_the_settled_same_session_message_can_promote_a_page_or_visual() {
        let text = json!({"preview":"[Report](report.html)","complete":true,"byteLength":"21","textRef":{"id":"output","revision":"3"}});
        let mut message: HistoryItem = serde_json::from_value(json!({
            "id":"a","turnId":"t","sessionId":"s","position":1,
            "kind":"assistantMessage","completed":true,"createdAtMs":2,"text":text
        }))
        .unwrap();
        let mut turn: TurnOverview = serde_json::from_value(json!({
            "id":"t","sessionId":"s","position":1,"origin":"user","status":"working",
            "startedAtMs":1,"modelProvider":text,"modelId":text,"runtimeMode":text,
            "itemCount":2,"requestCount":0,"noticeCount":0,"planCount":0,
            "hasUnfinishedContent":false,"hasUnfinishedMessageContent":false
        }))
        .unwrap();
        turn.final_assistant_message = Some(message.clone());
        assert!(!can_enhance("s", &turn, &message));
        turn.status = TurnStatus::Completed;
        assert!(can_enhance("s", &turn, &message));
        assert!(!can_enhance("another", &turn, &message));
        message.child_item_id = Some("child".into());
        assert!(!can_enhance("s", &turn, &message));
        message.child_item_id = None;
        message.text.complete = false;
        assert!(!can_enhance("s", &turn, &message));
        message.text.complete = true;
        message.text.text_ref.revision = "4".into();
        assert!(!can_enhance("s", &turn, &message));
        turn.final_assistant_message = None;
        let items = [message];
        let fallback = answer(&turn, &items).expect("readable fallback");
        assert!(!can_enhance("s", &turn, fallback));
    }
}

#[cfg(test)]
mod detail_tests {
    use super::ConversationState;

    #[test]
    fn changing_detail_defaults_does_not_invert_a_manual_choice() {
        let mut rows = ConversationState::default();
        for initial in [false, true] {
            let row = rows.detail("run", initial);
            assert_eq!(row.open, initial);
            rows.toggle_detail("run", row);
            assert_eq!(rows.detail("run", initial).open, !initial);
            assert_eq!(rows.detail("other", initial).open, initial);
            let changed = rows.detail("run", !initial);
            assert_eq!(changed.open, !initial);
            assert_eq!(rows.detail("other", !initial).open, !initial);
            rows.toggle_detail("run", changed);
            assert_eq!(rows.detail("run", !initial).open, initial);
            rows.toggle_detail("run", rows.detail("run", !initial));
        }
    }
}

#[cfg(test)]
mod gallery_tests {
    use super::{GalleryOrder, HistoryItem, TurnOverview, pane_scene_place, sync_media_order};
    use crate::history::History;
    use crate::scene::Place;
    use serde_json::json;

    fn gallery_history() -> History {
        let preview = "![plot](plot.png)\n\n![plot](plot.png)\n\n![other](other.png)";
        let text = json!({
            "preview": preview,
            "complete": true,
            "byteLength": preview.len().to_string(),
            "textRef": {"id": "field", "revision": "1"}
        });
        let item: HistoryItem = serde_json::from_value(json!({
            "id": "reply", "sessionId": "s", "turnId": "turn", "position": 1,
            "kind": "assistantMessage", "completed": true, "createdAtMs": 1, "text": text
        }))
        .unwrap();
        let mut turn: TurnOverview = serde_json::from_value(json!({
            "id": "turn", "sessionId": "s", "position": 1, "origin": "user",
            "status": "completed", "startedAtMs": 1,
            "modelProvider": text, "modelId": text, "runtimeMode": text,
            "itemCount": 1, "requestCount": 0, "noticeCount": 0, "planCount": 0,
            "hasUnfinishedContent": false, "hasUnfinishedMessageContent": false
        }))
        .unwrap();
        turn.final_assistant_message = Some(item.clone());
        let control = serde_json::from_value(json!({
            "epoch": "engine", "sequence": 15, "sessionId": "s",
            "summary": {
                "id": "s", "title": "Current", "workspace": "/test",
                "provider": "test", "providerInstance": "test",
                "createdAtMs": 0, "lastActivityAtMs": 0, "latestTurnStatus": "completed",
                "latestModelSelection": {"provider": "test", "model": "test"}, "pendingRequests": 0
            },
            "latestTurn": turn, "runtimePresent": true, "pendingRequests": []
        }))
        .unwrap();
        History::fixture(control, turn, item)
    }

    #[test]
    fn gallery_order_reuses_its_paths_and_reorders_only_when_cleared_or_changed() {
        let mut history = gallery_history();
        let mut gallery = GalleryOrder::default();
        let mut cached = None;
        let first_ptr = {
            let (paths, rebuilt) = gallery.paths(&history, "/test");
            assert!(rebuilt);
            assert_eq!(paths, ["plot.png", "other.png"]);
            assert!(sync_media_order(&mut cached, paths, rebuilt));
            paths.as_ptr()
        };
        {
            let (paths, rebuilt) = gallery.paths(&history, "/test");
            assert!(!rebuilt);
            assert_eq!(paths.as_ptr(), first_ptr);
            assert!(!sync_media_order(&mut cached, paths, rebuilt));
        }
        // A cleared media host takes the same paths again, but only once.
        cached = None;
        {
            let (paths, rebuilt) = gallery.paths(&history, "/test");
            assert!(!rebuilt);
            assert!(sync_media_order(&mut cached, paths, rebuilt));
            assert!(!sync_media_order(&mut cached, paths, rebuilt));
        }
        // Invalidating still compares the reply revisions and keeps the paths.
        gallery.invalidate();
        {
            let (paths, rebuilt) = gallery.paths(&history, "/test");
            assert!(!rebuilt);
            assert_eq!(paths.as_ptr(), first_ptr);
        }
        // A new reply revision rebuilds and dedupes its image paths.
        let preview = "![plot](plot.png)\n\n![new](new.png)\n\n![plot](plot.png)";
        for item in std::iter::once(&mut history.items.get_mut("turn").unwrap()[0]).chain(
            history
                .turns
                .iter_mut()
                .filter_map(|turn| turn.final_assistant_message.as_mut()),
        ) {
            item.text.preview = preview.to_owned();
            item.text.text_ref.revision = "2".to_owned();
        }
        gallery.invalidate();
        let (paths, rebuilt) = gallery.paths(&history, "/test");
        assert!(rebuilt);
        assert_eq!(paths, ["plot.png", "new.png"]);
        assert!(sync_media_order(&mut cached, paths, rebuilt));
    }
    #[test]
    fn session_panes_use_the_conversation_scene_place() {
        assert_eq!(
            pane_scene_place(true, 640., true, 608.),
            Place::Conversation {
                room: 640.,
                column: 608.,
                beside: true
            }
        );
        assert_eq!(pane_scene_place(false, 640., false, 608.), Place::Launch);
    }
}
