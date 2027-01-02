//! A completed reply or explicit Files action can request one confined page.
//! A hidden conversation keeps no child, and a native fallback remains usable
//! when the browser cannot prove isolation on this device.
use super::*;

mod file;
use bytebite_code_native_client::page_recovery as recovery;
pub(super) use file::FileCard;
mod runner;
use gpui_component::WindowExt;
use recovery::{Pending, Recovery};

#[cfg(feature = "driver")]
type Observation = Box<dyn Fn() -> Option<bool>>;

pub(super) struct Cards {
    recovery: Entity<Recovery>,
    entries: HashMap<String, Card>,
    expanded: Option<String>,
    /// A browser view needs a real window. A test shows a card without one.
    #[cfg(all(test, feature = "driver", target_os = "macos"))]
    stand_in: bool,
    #[cfg(feature = "driver")]
    pub(super) driver_starts: usize,
    #[cfg(feature = "driver")]
    observations: std::cell::RefCell<Vec<Observation>>,
}

#[derive(Clone)]
pub(super) struct Page {
    pub tab: TabId,
    pub generation: u64,
    pub session: String,
    pub workspace: String,
    pub origin: Origin,
    pub id: String,
    pub label: String,
    pub path: String,
}

#[derive(Clone)]
pub(super) enum Origin {
    Reply {
        item: String,
        reference: bytebite_code_contracts::HistoryTextRef,
        index: usize,
        turn: String,
    },
    File(file::Selection),
}

struct Card {
    page: Page,
    expand: gpui::FocusHandle,
    stamp: String,
    host: Option<std::rc::Rc<preview::PageHost>>,
    error: Option<String>,
    ready: bool,
    isolated: bool,
    reading: Option<tokio::task::AbortHandle>,
    pending: Option<Pending>,
}

impl Page {
    fn target(&self) -> recovery::Target {
        recovery::target(&self.session, &self.workspace, &self.path)
    }

    fn current(&self, tab: &Conversation, verify_path: bool) -> bool {
        let Origin::Reply { index, .. } = &self.origin else {
            return self.current_file(tab);
        };
        let Some(item) = tab.conversation.current_reply(tab, self) else {
            return false;
        };
        !verify_path
            || matches!(crate::links::blocks(&item.text.preview,&self.workspace).get(*index),
            Some(crate::links::Block::Page{path,..}) if path==&self.path)
    }
}

impl Card {
    fn stop(&mut self) {
        if let Some(task) = self.reading.take() {
            task.abort();
        }
        if let Some(host) = self.host.take() {
            host.hide();
        }
        self.pending = None;
        self.ready = false;
    }
}
impl Drop for Card {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Cards {
    pub(super) fn open(recovery: Recovery, cx: &mut App) -> Entity<Self> {
        let recovery = cx.new(|_| recovery);
        cx.new(|_| Self {
            recovery,
            entries: HashMap::new(),
            expanded: None,
            #[cfg(all(test, feature = "driver", target_os = "macos"))]
            stand_in: false,
            #[cfg(feature = "driver")]
            driver_starts: 0,
            #[cfg(feature = "driver")]
            observations: Default::default(),
        })
    }

    pub(super) fn is_expanded(&self) -> bool {
        self.expanded.is_some()
    }

    /// The expanded card has a page to show in place of the workspace.
    pub(super) fn shows_expanded(&self) -> bool {
        #[cfg(all(test, feature = "driver", target_os = "macos"))]
        if self.stand_in {
            return self.is_expanded();
        }
        self.expanded
            .as_ref()
            .and_then(|key| self.entries.get(key))
            .is_some_and(|card| card.host.is_some())
    }

    #[cfg(target_os = "linux")]
    pub(super) fn receives_keys(&self, window: &Window) -> bool {
        self.entries.values().any(|c| {
            c.host
                .as_ref()
                .is_some_and(|host| host.receives_keys(window))
        })
    }

    pub(super) fn active(&self) -> bool {
        !self.entries.is_empty()
    }

    pub(super) fn retain_current(
        &mut self,
        tabs: &HashMap<TabId, Entity<Conversation>>,
        model: &Model,
        cx: &App,
    ) {
        self.entries.retain(|_, card| {
            model
                .session(&card.page.session)
                .is_some_and(|s| s.archive.is_none() && s.workspace == card.page.workspace)
                && tabs
                    .get(&card.page.tab)
                    .is_some_and(|t| card.page.current(t.read(cx), false))
        });
        self.validate();
    }

    fn fail(&mut self, key: &str, stamp: &str, error: String) {
        let Some(card) = self.get_mut(key, stamp) else {
            return;
        };
        if card.error.is_some() {
            return;
        }
        card.stop();
        card.error = Some(error);
        if self.expanded.as_deref() == Some(key) {
            self.expanded = None;
        }
    }

    #[cfg(feature = "driver")]
    pub(super) fn missing_reply_retry(&self, key: TabId) -> Option<String> {
        let mut cards = self.entries.values();
        let card = cards.next()?;
        (cards.next().is_none()
            && card.page.tab == key
            && !card.page.is_file()
            && card.isolated
            && card.error.is_some())
        .then(|| format!("run-{}", card.page.id))
    }

    #[cfg(feature = "driver")]
    pub(super) fn evidence(&self) -> serde_json::Value {
        let mut attached = 0;
        let mut observers = self.observations.borrow_mut();
        observers.retain(|inspect| match inspect() {
            Some(visible) => {
                if visible {
                    attached += 1;
                }
                true
            }
            None => false,
        });
        serde_json::json!({
            "hosts":self.entries.values().filter(|card|card.host.is_some()).count(), "children":observers.len(), "shown":attached,
            "ready":self.entries.values().filter(|card|card.ready).count(),
            "failed":self.entries.values().filter(|card|card.error.is_some()).count(),
            "reading":self.entries.values().filter(|card|card.reading.is_some()).count(),
            "recovery_notes":self.entries.values().filter(|card|card.pending.is_some()).count(),
            "expanded":self.expanded.is_some()
        })
    }
    pub(super) fn clear(&mut self) {
        self.entries.clear();
        self.expanded = None;
    }
    pub(super) fn remove_tab(&mut self, key: TabId) {
        self.entries.retain(|_, card| card.page.tab != key);
        self.validate();
    }
    pub(super) fn retain_tabs(&mut self, tabs: &[TabId]) {
        self.entries.retain(|_, card| tabs.contains(&card.page.tab));
        self.validate();
    }
    /// Close this conversation's pages that left its viewport.
    fn prune(&mut self, tab: &Conversation) -> bool {
        let before = self.entries.len();
        let expanded = self.expanded.as_ref();
        self.entries.retain(|id, card| {
            if card.page.tab != tab.key {
                return true;
            }
            if !card.page.current(tab, false) {
                return false;
            }
            if expanded == Some(id) || card.error.is_some() {
                return true;
            }
            let Origin::Reply { turn, .. } = &card.page.origin else {
                return true;
            };
            let Some(index) = tab
                .history
                .as_ref()
                .and_then(|h| h.turns.iter().position(|t| &t.id == turn))
            else {
                return false;
            };
            tab.list
                .bounds_for_item(index)
                .is_some_and(|b| !b.intersect(&tab.list.viewport_bounds()).is_empty())
        });
        self.validate();
        self.entries.len() != before
    }
    fn remove(&mut self, key: &str) {
        self.entries.remove(key);
        self.validate();
    }
    fn validate(&mut self) {
        if self
            .expanded
            .as_ref()
            .is_some_and(|id| !self.entries.contains_key(id))
        {
            self.expanded = None;
        }
    }
    pub(super) fn collapse(&mut self) -> bool {
        self.expanded.take().is_some()
    }
    fn live(&self) -> usize {
        // Reserve a slot before launching a child, including while its native
        // constructor is processing platform events.
        self.entries
            .values()
            .filter(|card| card.error.is_none())
            .count()
    }

    fn get(&self, key: &str, stamp: &str) -> Option<&Card> {
        self.entries.get(key).filter(|card| card.stamp == stamp)
    }

    fn get_mut(&mut self, key: &str, stamp: &str) -> Option<&mut Card> {
        self.entries.get_mut(key).filter(|card| card.stamp == stamp)
    }

    pub(super) fn cover(&mut self) {
        self.entries
            .retain(|_, card| card.error.is_some() && !card.page.is_file());
        self.expanded = None;
    }
}

impl Desktop {
    pub(super) fn pages_covered(&self, window: &mut Window, cx: &mut Cx) -> bool {
        self.expanded_preview(cx) || self.page_obscured(window, cx)
    }

    /// The same for the page of a file that is itself over the window.
    pub(super) fn page_obscured(&self, window: &mut Window, cx: &mut Cx) -> bool {
        !window.is_visible()
            || self.closing()
            || self.state(cx).covered()
            || self.state(cx).peeking()
            || self.attachment_open(cx)
            || self.state(cx).popover.is_some()
            || window.has_active_dialog(cx)
            || self.state(cx).visible_tabs(&self.tabs).any(|key| {
                self.tab(key, cx)
                    .is_some_and(|tab| tab.media.read(cx).gallery_open())
            })
    }

    fn page_wanted(&self, page: &Page, window: &mut Window, cx: &mut Cx, verify: bool) -> bool {
        let covered = if self.in_file_viewer(page) {
            self.page_obscured(window, cx)
        } else {
            self.pages_covered(window, cx)
        };
        !covered
            && (!page.is_file() || (window.is_window_active() && self.file_selected(page, cx)))
            && self
                .state(cx)
                .visible_tabs(&self.tabs)
                .any(|key| key == page.tab)
            && self
                .pages
                .read(cx)
                .expanded
                .as_ref()
                .is_none_or(|id| id == &page.id)
            && self.summary(page.tab, cx).is_some_and(|s| {
                s.id == page.session && s.archive.is_none() && s.workspace == page.workspace
            })
            && self
                .tab(page.tab, cx)
                .is_some_and(|tab| page.current(tab, verify))
    }

    pub(super) fn prune_pages(&mut self, key: TabId, cx: &mut Cx) {
        let Some(view) = self.tabs.get(&key) else {
            self.pages.update(cx, |pages, _| pages.remove_tab(key));
            return;
        };
        let pruned = self
            .pages
            .update(cx, |pages, cx| pages.prune(view.read(cx)));
        if pruned {
            cx.notify();
        }
    }

    pub(super) fn inspect(&mut self, key: TabId, path: String, window: &mut Window, cx: &mut Cx) {
        if self.tab(key, cx).is_none_or(|t| t.session.is_none())
            || !self.state(cx).visible_tabs(&self.tabs).any(|t| t == key)
        {
            return;
        }
        self.activate(key, window, cx);
        self.show_inspector = true;
        self.sync_surface(window, cx);
        self.inspector
            .update(cx, |panel, cx| panel.open_file(path, window, cx));
    }

    pub(super) fn page_visibility(
        &mut self,
        page: Page,
        visible: bool,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if visible {
            self.start_page(page, false, window, cx);
        } else if self.pages.read(cx).expanded.as_ref() != Some(&page.id)
            && self
                .pages
                .read(cx)
                .entries
                .get(&page.id)
                .is_some_and(|card| card.error.is_none())
            && self
                .pages
                .update(cx, |pages, _| pages.entries.remove(&page.id))
                .is_some()
        {
            cx.notify();
        }
    }
    pub(super) fn page_source(&mut self, page: &Page, w: &mut Window, cx: &mut Cx) {
        if self.page_wanted(page, w, cx, true) {
            self.file_link(
                page.tab,
                &page.session,
                crate::links::FileReference::at_path(page.path.clone()),
                w,
                cx,
            );
        }
    }
}
impl Conversation {
    fn watch_card(&self, page: Page, mounted: bool, cx: &conversation::ViewCx) -> impl IntoElement {
        let weak = cx.weak_entity();
        canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                let visible = window.is_visible()
                    && !bounds.intersect(&window.content_mask().bounds).is_empty();
                if visible == mounted {
                    return;
                }
                window.defer(cx, move |_, cx| {
                    let _ = weak.update(cx, |_, cx| {
                        cx.emit(conversation::Event::PageVisibility(page, visible))
                    });
                });
            },
        )
        .absolute()
        .inset_0()
        .size_full()
    }
}
impl Desktop {
    pub(super) fn return_from_page(&mut self, window: &mut Window, cx: &mut Cx) -> bool {
        let Some(id) = self.pages.update(cx, |pages, _| pages.expanded.take()) else {
            return false;
        };
        let card = self
            .pages
            .read(cx)
            .entries
            .get(&id)
            .filter(|card| card.ready);
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        if let Some(host) = card.and_then(|card| card.host.as_ref()) {
            host.focus_parent();
        }
        let shown = card.map(|card| (card.page.tab, card.page.is_file()));
        match shown {
            Some((key, false)) => {
                // The workbench was unmounted while expanded. Its next layout
                // can replace this chat entirely, or omit the original Turn.
                self.prune_pages(key, cx);
                let expand = self.pages.read(cx).entries.get(&id);
                let expand = expand.map(|card| card.expand.clone());
                if let Some(expand) = expand
                    && !self.panel_covers_chat(key, window, cx)
                {
                    expand.focus(window, cx);
                } else {
                    self.focus.focus(window, cx);
                }
            }
            Some(_)
                if self
                    .inspector
                    .update(cx, |panel, cx| panel.focus_page_expansion(&id, window, cx)) => {}
            _ => self.focus_editor(window, cx),
        }
        cx.notify();
        true
    }

    fn focus_video(&self, id: &str, _window: &mut Window, cx: &mut Cx) {
        let host = self.pages.read(cx).entries.get(id).filter(
            |card| matches!(&card.page.origin, Origin::File(file) if file.target.is_video()),
        );
        if let Some(host) = host.and_then(|card| card.host.clone()) {
            #[cfg(any(target_os = "windows", target_os = "macos"))]
            host.focus_video();
            #[cfg(target_os = "linux")]
            host.focus_video(_window, cx);
        }
    }

    /// Space plays what the card was clicked for.
    fn focus_viewer_video(&self, id: &str, window: &mut Window, cx: &mut Cx) {
        let pages = self.pages.read(cx);
        if pages
            .entries
            .get(id)
            .is_some_and(|card| self.in_file_viewer(&card.page))
        {
            self.focus_video(id, window, cx);
        }
    }

    pub(super) fn activate_card(&mut self, page: &Page, window: &mut Window, cx: &mut Cx) {
        if !self.page_wanted(page, window, cx, true) {
            return;
        }
        if self
            .pages
            .read(cx)
            .entries
            .get(&page.id)
            .is_some_and(|card| card.ready)
        {
            self.pages.update(cx, |pages, _| {
                pages
                    .entries
                    .retain(|id, card| id == &page.id || card.error.is_some());
                pages.expanded = Some(page.id.clone());
            });
            self.escape = None;
            self.focus.focus(window, cx);
            self.focus_video(&page.id, window, cx);
        } else if !self
            .pages
            .read(cx)
            .entries
            .get(&page.id)
            .is_some_and(|card| card.error.is_none())
        {
            if self.pages.read(cx).live() >= 2 {
                self.notices.show(
                    "Two pages are already open. Scroll one out of view or open the source.".into(),
                    cx,
                );
                cx.notify();
                return;
            }
            // Run and Retry unmount immediately. Keep shortcuts on the
            // window without moving focus again when the async read ends.
            self.focus.focus(window, cx);
            self.pages
                .update(cx, |pages, _| pages.entries.remove(&page.id));
            self.start_page(page.clone(), true, window, cx);
        }
        cx.notify();
    }
}
impl Conversation {
    pub(super) fn page_link(
        &self,
        page: Page,
        window: &Window,
        cx: &conversation::ViewCx,
    ) -> AnyElement {
        let p = Palette::current(cx);
        let pages = self.pages.read(cx);
        let card = pages.entries.get(&page.id);

        let id = page.id.clone();
        let held = card.is_none() && pages.recovery.read(cx).held(&page.target());
        let ready = card.is_some_and(|card| card.ready);
        let error = card.and_then(|c| c.error.as_ref());
        let available = preview::SUPPORTED && (card.is_some() || pages.live() < 2);
        let fallback = card.is_some_and(|c| c.error.is_some() && !c.isolated);
        let selected = page.clone();
        let source = page.clone();
        let link = button(
            format!("page-{id}"),
            page.label.clone(),
            p,
            cx,
            move |_, _, cx| {
                cx.emit(if available && !fallback {
                    conversation::Event::ActivatePage(selected.clone())
                } else {
                    conversation::Event::PageSource(selected.clone())
                })
            },
        )
        .text_color(p.accent)
        .text_size(px(p.ui_size - 2.))
        .font_weight(FontWeight::MEDIUM)
        .px_0()
        .h(px(24.))
        .min_w_0()
        .flex_shrink(1.)
        .truncate();
        let status = if held {
            Some("Stopped the app last time")
        } else {
            error.map(String::as_str)
        };
        let mut top = row()
            .w_full()
            .h(px(32.))
            .flex_none()
            .gap(px(8.))
            .pl(px(12.))
            .pr(px(4.))
            .text_size(px(p.ui_size - 2.))
            .text_color(p.chat_faint())
            .child(mark("globe", 14., p.chat_faint()))
            .child(link)
            .when_some(status, |top, text| {
                top.child(div().min_w_0().truncate().child(text.to_owned()))
            })
            .child(fill())
            .child(
                icon(
                    format!("source-{id}"),
                    format!("Open source of {}", page.label),
                    "code-square-slash",
                    p,
                    cx,
                    move |_, _, cx| cx.emit(conversation::Event::PageSource(source.clone())),
                )
                .size(px(24.)),
            );
        if ready || held || error.is_some() {
            let action = page.clone();
            let label = if held {
                "Run"
            } else if error.is_some() {
                "Retry"
            } else {
                "Expand"
            };
            let expand = button(
                format!("{}-{id}", if ready { "expand" } else { "run" }),
                label,
                p,
                cx,
                move |_, _, cx| cx.emit(conversation::Event::ActivatePage(action.clone())),
            )
            .aria_label(format!("{label} {}", page.label))
            .h(px(24.))
            .px(px(8.))
            .text_size(px(p.ui_size - 2.))
            .when_some(card.filter(|c| c.ready), |b, c| b.track_focus(&c.expand));
            #[cfg(feature = "driver")]
            let expand = expand.when(ready, |b| b.key_context("DriverExpandReply"));
            top = top.child(expand);
        }
        let mut body = column()
            .w_full()
            .rounded(px(12.))
            .bg(p.code)
            .overflow_hidden()
            .relative()
            .child(top);
        if !held && error.is_none() && preview::SUPPORTED {
            let height = (window.viewport_size().height.as_f32() - 224.).clamp(148., 480.) - 36.;
            let mut view = div()
                .mx(px(4.))
                .mb(px(4.))
                .rounded(px(6.))
                .h(px(height))
                .bg(p.background)
                .relative()
                .overflow_hidden();
            if !available {
                view = view.child(
                    caption(
                        "Two pages are open. Scroll one out of view or open the source.",
                        p,
                    )
                    .p(px(12.)),
                );
            } else if !ready {
                view = view.child(caption("Opening page…", p).p(px(12.)));
            }
            if !pages.is_expanded()
                && self.state(cx).popover.is_none()
                && let Some(host) = card
                    // Initialization has exclusive access until the card is ready.
                    .filter(|c| c.ready)
                    .and_then(|c| c.host.as_ref())
            {
                view = view.child(div().absolute().inset_0().size_full().child(host.element()));
            }
            body = body.child(view);
        }
        if !held
            && error.is_none()
            && !pages.is_expanded()
            && self.state(cx).popover.is_none()
            && available
        {
            body = body.child(self.watch_card(page, card.is_some(), cx));
        }
        body.into_any_element()
    }
}
impl Desktop {
    /// A page of a reply over the window, in the dress of an opened file.
    pub(super) fn expanded_page(&self, window: &Window, cx: &Cx) -> Option<Div> {
        use crate::media::viewer;
        let pages = self.pages.read(cx);
        let card = pages.entries.get(pages.expanded.as_ref()?)?;
        let own = Palette::current(cx);
        let p = viewer::palette(own);
        let host = card.host.as_ref()?;
        let label = &card.page.label;
        let name = label.rsplit('/').next().unwrap_or(label).to_owned();
        let kind = match crate::links::file_kind(&name).0 {
            "File" => "Interactive preview",
            kind => kind,
        };
        let weak = cx.weak_entity();
        let close = viewer::round_button("restore-card", "Close", "x", p, move |window, cx| {
            let _ = weak.update(cx, |this, cx| this.return_from_page(window, cx));
        });
        Some(
            column()
                .absolute()
                .inset_0()
                .size_full()
                .px(px(16.))
                .pb(px(16.))
                .bg(viewer::scrim(own))
                .occlude()
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .w_full()
                        .h(px(viewer::BAND))
                        .child(
                            viewer::name(name, kind, 1, p)
                                .absolute()
                                .top_0()
                                .left_0()
                                .right_0()
                                .px(px(112.))
                                .pt(px(12.)),
                        )
                        .child(
                            close
                                .absolute()
                                .top(px(12.))
                                .right(px(bytebite_code_native::window_frame::room(window))),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .flex_1()
                        .min_h_0()
                        .rounded(px(12.))
                        .overflow_hidden()
                        .bg(own.popover)
                        .child(host.element()),
                ),
        )
    }
}
