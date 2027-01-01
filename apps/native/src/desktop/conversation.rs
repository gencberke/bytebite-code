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
mod compaction;
mod delivery;
pub(super) use delivery::Deferred;
mod delivery_check;
pub(super) use delivery_check::receipt_hints;
mod fold;
mod history_page;
mod line;
pub(super) mod loading;
pub(super) use line::{duration, live_clock};
mod message_copy;
pub(super) use message_copy::copy_cancelled;
pub(super) mod navigator;
mod notices;
pub(super) use notices::Attention;
mod outcome;
mod paging;
mod plan;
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
mod turn_files;
mod work;
use line::{faint, timestamp};

#[derive(Default)]
pub(super) struct ConversationState {
    pub(super) inherited: Option<branches::inherited::Reading>,
    details: HashMap<String, bool>,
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
    media_order: Option<Vec<String>>,
    media_source: Option<(String, String)>,
    pub(super) navigator: navigator::State,
    live_turn: Option<String>,
    queue: queue::Tray,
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
            history.turns.iter().filter_map(|turn| {
                let items = history
                    .items
                    .get(&turn.id)
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                answer(turn, items)
                    .filter(|item| can_enhance(&history.control.session_id, turn, item))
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
                    paths: links::cards(&text.preview, workspace)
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

pub(super) const COLUMN: f32 = 736.;

/// Where a pane's scene stands: behind the greeting, or around the transcript column.
pub(super) fn pane_scene_place(session: bool, room: f32) -> Place {
    if session {
        Place::Conversation { room }
    } else {
        Place::Launch
    }
}

// The conversation has its own base step. Reading prose is one pixel
// larger, and code keeps the configured monospace size (main.css).
fn transcript(p: Palette) -> Palette {
    Palette {
        ui_size: p.chat_size,
        chat_size: p.chat_size + 1.,
        ..p
    }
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
    pub(super) fork_pending: bool,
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
            fork_pending: summary.is_some_and(|s| self.branches.pending(&s.id, true).is_some()),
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
                pane_scene_place(false, width),
            ))
            .child(self.tab_content(key, width, window, cx))
    }
}

/// A field draws itself. The foot makes room for its lines, but not at each
/// phase of the caret.
pub(super) fn watch_growth(
    field: &Entity<TextareaState>,
    foot: EntityId,
    cx: &mut Cx,
) -> gpui::Subscription {
    let mut last = field.read(cx).text().len();
    cx.observe(field, move |_, field, cx| {
        let now = field.read(cx).text().len();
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
}

impl Conversation {
    pub(super) fn draw_body(
        &mut self,
        &width: &f32,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> AnyElement {
        if self.archive.is_some() {
            self.archive_timeline(cx)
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
    fn transcript_body(&self, width: f32, window: &mut Window, cx: &mut ViewCx) -> Div {
        self.begin_frame(window, cx);
        self.watch_parts(cx);
        self.conversation.parts.borrow_mut().begin(width);
        self.conversation.rows.borrow_mut().begin(rows::Look {
            width,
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
        let mut area = column().size_full().min_h_0().relative();
        #[cfg(feature = "driver")]
        {
            self.transcript_renders
                .set(self.transcript_renders.get() + 1);
            acceptance::visible::start_transcript(self.key, window, cx);
        }
        let timeline = list(self.list.clone(), move |index, window, cx| {
            weak.update(cx, |this, cx| this.turn_part(index, window, cx))
                .unwrap_or_else(|_| div().into_any_element())
        })
        .w_full()
        .flex_1()
        .min_h_0();
        if let Some(nav) = self.turn_navigator(history, width, window, cx) {
            let right = (width - COLUMN - 48.).clamp(12., 48.);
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
        area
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
        if self.tabs[&key].read(cx).archive.is_some() {
            return column()
                .size_full()
                .child(self.tab_content(key, width, window, cx));
        }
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

            if reload
                || !tab
                    .list
                    .is_scrolled_to_end()
                    .unwrap_or_else(|| tab.list.is_following_tail())
            {
                let generation = tab.generation;
                area = area.child(
                    row()
                        .absolute()
                        .bottom(px(6.))
                        .w_full()
                        .justify_center()
                        .child(
                            icon(
                                format!("latest-{key}"),
                                "Jump to latest",
                                "arrow-down",
                                p,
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
                                    if reload {
                                        this.tabs[&key].update(cx, |tab, cx| tab.load(w, cx));
                                    } else if let Some(view) = this.tabs.get(&key) {
                                        view.update(cx, |tab, _| {
                                            tab.cancel_turn_jump();
                                            tab.conversation.navigator.begin(false);
                                            tab.list.set_follow_mode(FollowMode::Tail);
                                            tab.list.scroll_to_end();
                                        });

                                        cx.notify();
                                    }
                                },
                            )
                            .bg(p.panel)
                            .border_1()
                            .border_color(p.border)
                            .rounded_full()
                            .shadow_sm(),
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
        let foot = Foot { key, width };
        let style = StyleRefinement::default()
            .w_full()
            .max_w(px(COLUMN + 24.))
            .flex_shrink_0();
        let foot = Region::mount(&self.tabs[&key].read(cx).foot, foot, style, window, cx);
        let tab = self.tabs[&key].read(cx);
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
                    .pt(px(32.))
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
        let &Foot { key, width } = foot;
        if !self.tabs.contains_key(&key) {
            return Empty.into_any_element();
        }
        let p = Palette::current(cx);
        self.watch_second_field(key, window, cx);
        self.tabs[&key]
            .clone()
            .update(cx, |tab, cx| tab.sync_composer_hint(window, cx));
        let request = self.tabs[&key].update(cx, |tab, cx| tab.request_card(window, cx));
        let mut foot = column().w_full().px(px(12.)).gap(px(6.)).pb(px(12.));
        foot = foot.children(self.tabs[&key].update(cx, |tab, cx| tab.session_notices(cx)));
        if let Some(request) = request {
            foot = foot.child(request);
        }
        let selection = self.tabs[&key].update(cx, |tab, cx| tab.selection_controls(cx));
        let side = self.side_composer(key, p, cx);
        let suggesting = self.state(cx).active == key && self.suggestions.read(cx).is_open();
        // Nothing may come between the queue and the composer it sits on.
        let attached = side.is_none() && !suggesting;
        let tallest = window.viewport_size().height * 0.5;
        let mut queue = self.tabs[&key].update(cx, |tab, cx| tab.queue_view(attached, tallest, cx));
        let apart = if attached { None } else { queue.take() };
        let composer = side.unwrap_or_else(|| {
            self.tabs[&key].update(cx, |tab, cx| tab.composer(width < 470., queue, cx))
        });
        let tab = self.tabs[&key].read(cx);
        if let Some(reason) = self.tab(key, cx).and_then(|t| t.continuation_block(cx)) {
            foot = foot.child(caption(reason.to_owned(), p).text_color(p.warning));
        }
        foot = foot.children(apart);
        if suggesting {
            foot = foot.child(self.suggestions.clone());
        }
        if let Some(bar) = selection {
            foot = foot.child(bar);
        }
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
    fn workspace_notice(&self, p: Palette, _: &App) -> Option<Div> {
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
        Some(
            row()
                .w_full()
                .max_w(px(COLUMN))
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
                            gpui_component::tooltip::Tooltip::new(path.clone())
                                .max_w(px(COLUMN))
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
        let mut body = column()
            .w_full()
            .max_w(px(COLUMN))
            .gap(px(12.))
            .text_size(px(p.chat_size))
            .line_height(relative(1.6));
        if index == 0 && h.before.is_some() {
            body = body.child(row().justify_center().child(button(
                format!("earlier-{key}"),
                if self.paging {
                    "Loading…"
                } else {
                    "Load earlier messages"
                },
                p,
                cx,
                |this, w, cx| this.older(w, cx),
            )));
        }
        // Scroll with the loaded window, after its paging control and before lineage.
        if index == 0
            && let Some(notice) = self.workspace_notice(p, cx)
        {
            body = body.child(notice.mb(px(12.)));
        }
        if index == 0
            && turn.position == 0
            && h.before.is_none()
            && let Some(inherited) = self.inherited_view(p, window, cx)
        {
            body = body.child(inherited);
        }
        if turn.origin == bytebite_code_contracts::TurnOrigin::Provider
            && let Some(task_id) = turn.background_task_id.clone()
            && let Some(session_id) = self.session.clone()
            && session_id == h.control.summary.id
        {
            if let Some(task) = h.tasks.headers().iter().find(|t| t.id == task_id) {
                body = body.children(self.task_end_line(task, window, cx));
            } else {
                body = body.child(
                    button(
                        format!("background-task-{key}-{}", turn.id),
                        "View background task",
                        p,
                        cx,
                        move |_, _, cx| {
                            cx.emit(Event::ShowTask(session_id.clone(), task_id.clone()))
                        },
                    )
                    .self_start(),
                );
            }
        }
        if index == 0 && h.limited {
            body = body.child(caption(
                "Only part of this history is loaded. Search to jump to an earlier message.",
                p,
            ));
        }
        if let Some(day) = line::day_label(h, index) {
            body = body.child(
                row()
                    .w_full()
                    .justify_center()
                    .child(caption(day, p).text_color(faint(p))),
            );
        }
        let items = h.items.get(&turn.id).map(Vec::as_slice).unwrap_or_default();
        let user = turn
            .user_message
            .as_ref()
            .map(|first| items.iter().find(|i| i.id == first.id).unwrap_or(first))
            .or_else(|| items.iter().find(|i| i.kind == ItemKind::UserMessage));
        if let Some(message) = user {
            body = body.child(self.user_bubble(message, window, cx));
        }
        if user.is_none()
            && turn.origin == bytebite_code_contracts::TurnOrigin::Provider
            && let Some(tasks) = turn.delegated_task_ids.as_deref()
            && let Some(lines) = self.child_delivery(h, &turn.id, tasks, cx)
        {
            body = body.child(lines);
        } else if let Some(notice) = &turn.opening_notice
            && let notice = items.iter().find(|i| i.id == notice.id).unwrap_or(notice)
            && let Some(compaction) = &notice.compaction
        {
            body = body.child(self.compaction_notice(notice, compaction, window, cx));
        } else if let Some(notice) = &turn.opening_notice {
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
            body = body.child(self.turn_line(turn, fold, expanded, window, cx));
        }
        if (live || expanded) && !automatic {
            let mut work = column().w_full().gap(px(4.));
            if let Some(cursor) = h.item_before.get(&turn.id) {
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
            let mut offset = 0;
            while offset < items.len() {
                let item = &items[offset];
                if let Some(tasks) = jobs
                    .get(item.id.as_str())
                    .filter(|_| background::standalone(item))
                {
                    for task in tasks {
                        work = work.child(self.background_row(task, window, cx));
                    }
                    offset += 1;
                    continue;
                }
                if item.kind == ItemKind::FileChange
                    && item.work.is_some()
                    && item.child_item_id.is_none()
                {
                    offset += 1;
                    work = work.children(self.row(
                        h,
                        index,
                        offset - 1..offset,
                        pref,
                        seen,
                        window,
                        cx,
                    ));
                    continue;
                }
                if work::tool(item) {
                    if represented(item) {
                        offset += 1;
                        continue;
                    }
                    let start = offset;
                    while offset < items.len()
                        && work::tool(&items[offset])
                        && !represented(&items[offset])
                        && (offset == start || !jobs.contains_key(items[offset].id.as_str()))
                    {
                        offset += 1;
                    }
                    work = work.children(self.row(h, index, start..offset, pref, seen, window, cx));
                    continue;
                }
                offset += 1;
                if user.is_some_and(|u| u.id == item.id)
                    || item.child_item_id.is_some()
                    || item.kind == ItemKind::Plan
                    || (item.kind == ItemKind::Notice && !steer::placed(item))
                    || final_message.is_some_and(|last| last.id == item.id)
                {
                    continue;
                }
                if item.kind == ItemKind::Notice
                    && let Some(lines) = self.child_report(h, item, cx)
                {
                    work = work.child(lines);
                    continue;
                }
                if item.kind == ItemKind::Subagent
                    && let Some(row) = h.child_line(&item.id)
                {
                    if h.current_child(&item.id) && (live || row.state.is_terminal()) {
                        work = work.children(self.child_row(h, &item.id, children::Line::Work, cx));
                    }
                    continue;
                }
                let hidden = pref.reasoning == ReasoningDetail::Hidden;
                let row = match item.kind {
                    ItemKind::Reasoning if hidden => None,
                    ItemKind::AssistantMessage
                    | ItemKind::Reasoning
                    | ItemKind::WebSearch
                    | ItemKind::CommandExecution => {
                        self.row(h, index, offset - 1..offset, pref, seen, window, cx)
                    }
                    _ => self.item(item, pref, window, cx),
                };
                work = work.children(row);
            }
            let requests = h
                .requests
                .get(&turn.id)
                .map(Vec::as_slice)
                .unwrap_or_default();
            if h.request_count(turn) > 0 {
                work = work.child(self.history_receipts(turn, requests, window, cx));
            }
            if let Some(tasks) = turn.progress.as_ref().and_then(|p| p.tasks.as_ref()) {
                for step in &tasks.steps {
                    use bytebite_code_contracts::TaskStatus::*;
                    let glyph = match step.status {
                        Completed => "circle-check",
                        InProgress => "circle-dot",
                        Pending => "circle",
                    };
                    work = work.child(
                        row()
                            .gap(px(6.))
                            .child(mark(glyph, 14., faint(p)))
                            .child(caption(step.text.clone(), p)),
                    );
                }
            }
            if !live
                && turn.changes.is_some()
                && !matches!(
                    &turn.changes,
                    Some(bytebite_code_contracts::TurnChanges::Measured { .. })
                )
            {
                work = work.child(
                    button(
                        format!("show-changes-{key}-{}", turn.id),
                        "View changes",
                        p,
                        cx,
                        move |_, _, cx| cx.emit(Event::Changes),
                    )
                    .self_start(),
                );
            }
            body = body.child(work);
        }
        if !live {
            body = body.children(self.kept_children(h, &turn.id, cx));
        }
        for item in items.iter().filter(|i| {
            matches!(i.kind, ItemKind::Notice | ItemKind::Plan)
                && i.child_item_id.is_none()
                && !(i.kind == ItemKind::Notice && steer::placed(i))
                && !turn.opening_notice.as_ref().is_some_and(|n| n.id == i.id)
        }) {
            if let Some(lines) = item
                .delegated_task_ids
                .as_deref()
                .and_then(|tasks| self.child_delivery(h, &item.id, tasks, cx))
            {
                body = body.child(lines);
            } else if let Some(el) = self.item(item, pref, window, cx) {
                body = body.child(el);
            }
        }
        let recovery = self.recovery_notice(turn, window, cx);
        let told = turn.limit.is_some() && recovery.is_some();
        body = body.children(recovery);
        body = body.children(outcome::unsaved_message(turn, p));
        if !told && !compaction::tells_outcome(turn, items) {
            body = body.children(self.failure_notice(turn, true, window, cx));
        }
        if let Some(last) = final_message
            && let Some(reply) = self.in_place(last, window, cx, |window, cx| {
                self.render_item(last, pref, Some(turn), window, cx)
            })
        {
            let actions = self.reply_footer(last, window, cx);
            let actions =
                actions.when_some(self.quote_reply(last, cx), |row, button| row.child(button));
            body = body.child(
                column()
                    .group("reply")
                    .w_full()
                    .gap(px(4.))
                    .child(reply)
                    .child(
                        actions.child(
                            self.turn_branches(turn, p, cx)
                                .opacity(0.)
                                .group_hover("reply", |s| s.opacity(1.)),
                        ),
                    ),
            );
        } else if !live {
            body = body.child(self.turn_branches(turn, p, cx));
        }
        if !live {
            body = self.append_turn_changes(body, turn, width, cx);
        }
        column()
            .id(self.turn_name(&turn.id))
            .w_full()
            .items_center()
            .px(px(12.))
            .pt(px(if index == 0 { 32. } else { 0. }))
            .pb(px(if index + 1 == h.turns.len() { 40. } else { 24. }))
            .child(
                body.children(self.standalone_task_ends(turn, window, cx))
                    .children(self.archive_wait_line(Some(index), cx)),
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

    fn user_bubble(&self, item: &HistoryItem, window: &mut Window, cx: &mut ViewCx) -> AnyElement {
        let key = self.key;
        let p = transcript(Palette::current(cx));
        let uid = format!("user-{key}-{}", item.id);
        let steer = steer::read(item);
        let text = steer
            .as_ref()
            .map_or(item.text.preview.as_str(), |steer| steer.words);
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
        if !item.text.complete {
            let preview = column().child(text.to_owned());
            inner = inner.child(self.more_text(item, &item.text, preview, window, cx));
        } else if !text.is_empty() {
            let content = div();
            let content = if let Some(hit) = &hit {
                content.child(message::found(&uid, item, p, hit, window, cx))
            } else if text.contains(['*', '`', '[', '\n', '_']) {
                let document = self.document(&uid, &item.turn_id, text, cx);
                let text = match &steer {
                    Some(steer) => steer.words.into(),
                    None => message::Text::of(&item.text, None),
                };
                content.child(message::owned(&uid, &document, text, true, p, window, cx))
            } else {
                content.child(text.to_owned())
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
        if sent || !skills.is_empty() || !text.is_empty() || !item.text.complete {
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
        if !skills.is_empty() || !text.is_empty() || !item.text.complete {
            actions = actions.child(
                self.message_copy(item, "Copy message", skills, window, cx)
                    .opacity(0.)
                    .group_hover("user-message", |s| s.opacity(1.))
                    .focus(|s| s.opacity(1.)),
            );
        }
        root.child(
            actions.child(
                div()
                    .opacity(0.)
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
                    let document = self.document(&id, &item.turn_id, text, cx);
                    let run = self.history.as_ref().and_then(|h| h.text_run(item));
                    body = body.child(message::owned(
                        &id,
                        &document,
                        message::Text::of(&item.text, run),
                        item.completed,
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
                    for (index, block) in cards.iter().enumerate() {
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
                        .contains(']')
                        .then(|| self.message_files(&item.session_id, workspace, cx))
                        .flatten();
                    body = body.child(message::reply(
                        &id,
                        message::Text::of(&item.text, None),
                        p,
                        message::Interactions {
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
                return Some(compaction::inline_notice(p));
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
                    ItemKind::Tool | ItemKind::McpToolCall => ("wrench", "Tool call"),
                    ItemKind::WebSearch => ("globe", "Web search"),
                    ItemKind::FileChange => ("file-pen", "Changes"),
                    ItemKind::Subagent => ("users", "Subagent"),
                    _ => ("terminal", "Command"),
                };
                let title = item
                    .work
                    .as_ref()
                    .map(|w| w.title.preview.as_str())
                    .filter(|v| !v.is_empty())
                    .unwrap_or(label);
                let color = if item
                    .work
                    .as_ref()
                    .is_some_and(|w| w.status == WorkStatus::Failed)
                {
                    p.danger
                } else {
                    p.muted
                };
                body = body.child(
                    action(id.clone(), title.to_owned(), p, cx, move |this, _, cx| {
                        this.toggle_detail(&id, fold, cx)
                    })
                    .gap(px(7.))
                    .w_full()
                    .px(px(4.))
                    .text_size(px(p.ui_size - 1.))
                    .text_color(color)
                    .child(mark(glyph, 14., color))
                    .child(div().truncate().min_w_0().child(title.to_owned()))
                    .child(mark(
                        if open {
                            "chevron-down"
                        } else {
                            "chevron-right"
                        },
                        12.,
                        p.muted,
                    )),
                );
                if open {
                    self.reads_item(&item.id);
                    let output = item
                        .work
                        .as_ref()
                        .map(|w| &w.output)
                        .filter(|v| !v.preview.is_empty())
                        .unwrap_or(&item.text);
                    let preview = column().child(
                        div()
                            .id(format!("output-{key}-{}", item.id))
                            .overflow_y_scroll()
                            .max_h(px(280.))
                            .px(px(12.))
                            .py(px(9.))
                            .rounded(px(8.))
                            .bg(p.code)
                            .text_size(px(p.code_size))
                            .font_family(crate::scene::mono_font_family(cx))
                            .child(output.preview.clone()),
                    );
                    body = body.child(if output.complete {
                        preview
                    } else {
                        self.more_text(item, output, preview, window, cx)
                    });
                }
            }
        }
        Some(body.into_any_element())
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
        scope.message(self, value, preview, window, cx)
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
            pane_scene_place(true, 640.),
            Place::Conversation { room: 640. }
        );
        assert_eq!(pane_scene_place(false, 640.), Place::Launch);
    }
}
