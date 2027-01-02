//! The inspector owns the source selection. The desktop owns all child
//! browsers, timeouts, recovery records and the shared concurrency limit.
use super::*;
use crate::inspector::{HtmlFile, HtmlFrame};

#[derive(Clone)]
pub(in crate::desktop) struct Selection {
    panel: EntityId,
    epoch: String,
    pub(super) target: HtmlFile,
}

impl Page {
    pub(super) fn is_file(&self) -> bool {
        matches!(self.origin, Origin::File(_))
    }

    pub(super) fn current_file(&self, tab: &Conversation) -> bool {
        let Origin::File(file) = &self.origin else {
            return false;
        };
        self.session == file.target.session
            && self.workspace == file.target.workspace
            && self.path == file.target.path
            && self.generation == tab.generation
            && tab.session.as_ref() == Some(&self.session)
            && tab.opening.is_none()
            && tab.archive.is_none()
            && tab.history.as_ref().is_some_and(|history| {
                let control = &history.control;
                control.session_id == self.session
                    && control.summary.id == self.session
                    && control.summary.workspace == self.workspace
                    && control.summary.archive.is_none()
            })
    }
}

/// What the right panel shows of the page that runs in it.
#[derive(Clone, PartialEq)]
pub(in crate::desktop) struct FileCard {
    ready: bool,
    error: Option<String>,
    host: Option<*const preview::PageHost>,
    expanded: bool,
}

impl Cards {
    pub(in crate::desktop) fn file_card(&self, key: &str) -> Option<FileCard> {
        let card = self.entries.get(key)?;
        Some(FileCard {
            ready: card.ready,
            error: card.error.clone(),
            host: card.host.as_ref().map(std::rc::Rc::as_ptr),
            expanded: self.is_expanded(),
        })
    }

    pub(in crate::desktop) fn close_files(&mut self) -> bool {
        let before = self.entries.len();
        self.entries.retain(|_, card| !card.page.is_file());
        self.validate();
        before != self.entries.len()
    }

    // A narrow inspector covers the conversation. Release running hosts,
    // but keep each failure attached to its reply until an explicit Retry.
    pub(in crate::desktop) fn cover_replies(&mut self, key: TabId) {
        self.entries
            .retain(|_, card| card.page.tab != key || card.page.is_file() || card.error.is_some());
        self.validate();
    }
}

impl Desktop {
    /// The side panel or the viewer over the window, while it shows a file.
    fn file_panel(&self, id: EntityId) -> Option<&Entity<Inspector>> {
        self.file_viewer.panel(id).or_else(|| {
            (self.show_inspector && self.inspector.entity_id() == id).then_some(&self.inspector)
        })
    }

    pub(super) fn in_file_viewer(&self, page: &Page) -> bool {
        matches!(&page.origin, Origin::File(file) if self.file_viewer.panel(file.panel).is_some())
    }

    pub(super) fn file_selected(&self, page: &Page, cx: &App) -> bool {
        let Origin::File(file) = &page.origin else {
            return false;
        };
        self.state(cx).active == page.tab
            && self.submissions.read(cx).online
            && self.model.read(cx).snapshot.epoch == file.epoch
            && self.file_panel(file.panel).is_some_and(|panel| {
                let panel = panel.read(cx);
                panel.html_id() == Some(page.id.as_str())
                    && panel.html_target().as_ref() == Some(&file.target)
            })
    }

    /// The side panel took this running page over from the viewer.
    pub(in crate::desktop) fn follow_page(&mut self, id: &str, cx: &mut Cx) {
        let panel = self.inspector.read(cx);
        let (holds, target) = (panel.html_id() == Some(id), panel.html_target());
        let owner = self.inspector.entity_id();
        self.pages.update(cx, |pages, _| {
            if let Some(card) = pages.entries.get_mut(id)
                && let Origin::File(file) = &mut card.page.origin
                && let Some(target) = target.filter(|_| holds)
            {
                file.panel = owner;
                file.target = target;
            }
        });
    }

    pub(super) fn watch_file(
        &self,
        file: &Selection,
        cx: &mut Cx,
    ) -> Option<(
        crate::media::VideoPlayback,
        async_channel::Receiver<()>,
        u64,
    )> {
        let panel = self.file_panel(file.panel)?.clone();
        panel.update(cx, |panel, _| panel.watch_video(&file.target))
    }

    pub(in crate::desktop) fn prune_file_pages(&mut self, cx: &mut Cx) {
        let stale = self.pages.read(cx).entries.iter().find_map(|(id, card)| {
            (card.page.is_file() && !self.file_selected(&card.page, cx)).then(|| id.clone())
        });
        if let Some(id) = stale {
            self.pages.update(cx, |pages, _| pages.remove(&id));
            cx.notify();
        }
    }

    pub(in crate::desktop) fn preview_file(
        &mut self,
        file: &HtmlFile,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if self.show_inspector && !self.pages_covered(window, cx) {
            let panel = self.inspector.clone();
            self.preview_file_in(&panel, file, window, cx);
        }
    }

    /// The caller knows that nothing lies over this panel.
    pub(in crate::desktop) fn preview_file_in(
        &mut self,
        panel: &Entity<Inspector>,
        file: &HtmlFile,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if !self.submissions.read(cx).online
            || !window.is_window_active()
            || self.pages.read(cx).is_expanded()
            || panel.read(cx).html_target().as_ref() != Some(file)
        {
            return;
        }
        let Some(tab) = self.tab(self.state(cx).active, cx) else {
            return;
        };
        let page = Page {
            tab: self.state(cx).active,
            generation: tab.generation,
            session: file.session.clone(),
            workspace: file.workspace.clone(),
            path: file.path.clone(),
            label: file.path.clone(),
            id: format!("file-{}", id()),
            origin: Origin::File(Selection {
                panel: panel.entity_id(),
                epoch: self.model.read(cx).snapshot.epoch.clone(),
                target: file.clone(),
            }),
        };
        if !page.current_file(tab)
            || !self.summary(self.state(cx).active, cx).is_some_and(|s| {
                s.id == file.session && s.workspace == file.workspace && s.archive.is_none()
            })
        {
            return;
        }
        self.prune_file_pages(cx);
        // A double click must not replace a pending or running attempt.
        if self
            .pages
            .read(cx)
            .entries
            .values()
            .any(|card| card.page.is_file() && card.error.is_none())
        {
            return;
        }
        if self.pages.read(cx).live() >= 2 {
            self.notices.show(
                "Two pages are already open. Scroll one out of view first.".into(),
                cx,
            );
            cx.notify();
            return;
        }
        self.pages.update(cx, |pages, _| pages.close_files());
        let weak = cx.weak_entity();
        let key = page.id.clone();
        panel.update(cx, |panel, cx| {
            panel.mount_html(
                key.clone(),
                move |cx| {
                    let owner = weak.upgrade()?;
                    let pages = owner.read(cx).pages.read(cx);
                    let card = pages.entries.get(&key)?;
                    Some(HtmlFrame {
                        ready: card.ready,
                        error: card.error.clone(),
                        host: if pages.is_expanded() {
                            None
                        } else {
                            card.host.as_ref().map(|host| host.element())
                        },
                    })
                },
                cx,
            );
        });
        self.start_page(page, true, window, cx);
    }

    pub(in crate::desktop) fn expand_file(&mut self, key: &str, window: &mut Window, cx: &mut Cx) {
        let Some(card) = self.pages.read(cx).entries.get(key) else {
            return;
        };
        if card.ready && card.page.is_file() {
            let page = card.page.clone();
            self.activate_card(&page, window, cx);
        }
    }
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
impl Desktop {
    /// Expands the HTML file in the right panel, without a browser view.
    pub(in crate::desktop) fn expand_stand_in(&mut self, cx: &mut Cx) -> String {
        let file = self.inspector.read(cx).html_target().unwrap();
        let key = "file-stand-in".to_owned();
        let active = self.state(cx).active;
        let card = Card {
            page: Page {
                tab: active,
                generation: self.tab(active, cx).unwrap().generation,
                session: file.session.clone(),
                workspace: file.workspace.clone(),
                path: file.path.clone(),
                label: file.path.clone(),
                id: key.clone(),
                origin: Origin::File(Selection {
                    panel: self.inspector.entity_id(),
                    epoch: self.model.read(cx).snapshot.epoch.clone(),
                    target: file,
                }),
            },
            expand: cx.focus_handle(),
            stamp: String::new(),
            host: None,
            error: None,
            ready: true,
            isolated: true,
            reading: None,
            pending: None,
        };
        self.inspector
            .update(cx, |panel, cx| panel.mount_html(key.clone(), |_| None, cx));
        self.pages.update(cx, |pages, _| {
            pages.entries.insert(key.clone(), card);
            pages.expanded = Some(key.clone());
            pages.stand_in = true;
        });
        cx.notify();
        key
    }
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod tests {
    use super::super::super::test_window::on_a_window;
    use core::prelude::v1::test;
    use serde_json::json;

    #[test]
    fn an_update_behind_an_expanded_page_leaves_it_open() {
        let name = "desktop::pages::file::tests::an_update_behind_an_expanded_page_leaves_it_open";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            shown.act(|this, window, cx| {
                this.show_inspector = true;
                this.sync_surface(window, cx);
            });
            let mut page = String::new();
            shown.act(|this, _, cx| {
                this.inspector.update(cx, |panel, cx| {
                    panel.show_read_html("report.html", "<p>Report</p>", cx)
                });
                page = this.expand_stand_in(cx);
            });
            assert!(shown.read(|this, cx| this.workspace_hidden(cx)));
            shown.event(json!({
                "kind":"settingChanged","setting":{"key":"sendWithModifier","value":true}
            }));
            shown.read(|this, cx| {
                assert!(this.pages.read(cx).shows_expanded(), "the page closed");
                let panel = this.inspector.read(cx);
                assert_eq!(panel.html_id(), Some(page.as_str()));
                assert!(panel.html_target().is_some(), "the panel lost its file");
            });
            shown.act(|this, window, cx| assert!(this.return_from_page(window, cx)));
            assert!(shown.read(|this, cx| this.inspector.read(cx).html_target().is_some()));
        });
    }
}
