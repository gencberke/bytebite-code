//! A file that a card of the chat opened, over the whole window. It has an
//! inspector of its own, so the side panel keeps its tabs and the conversation
//! its place. The file can move on into the side panel, with a video playing.
use super::*;
use crate::inspector::HtmlFile;

pub(super) struct FileViewer {
    view: Entity<Inspector>,
    shown: Option<Shown>,
}

struct Shown {
    tab: TabId,
    generation: u64,
    session: String,
    /// Where the focus goes back to.
    card: WeakFocusHandle,
    /// The live page was started since the file opened or the window came back.
    started: bool,
}

impl FileViewer {
    pub(super) fn new(host: &Host, window: &mut Window, cx: &mut Cx) -> Self {
        let engine = host.workspace.clone();
        let view = cx.new(|cx| Inspector::over_window(engine, window, cx));
        cx.observe_in(&view, window, |this, _, window, cx| {
            this.start_viewer_page(window, cx);
        })
        .detach();
        cx.subscribe_in(
            &view,
            window,
            |this, _, event: &InspectorEvent, window, cx| match event {
                InspectorEvent::Close => this.close_file_viewer(window, cx),
                InspectorEvent::Aside => this.move_file_aside(window, cx),
                InspectorEvent::PreviewHtml(file) => this.preview_viewer_page(file, window, cx),
                InspectorEvent::OpenEditor {
                    session_id,
                    path,
                    line,
                    column,
                } => this.open_editor(
                    session_id,
                    path.clone(),
                    *line,
                    *column,
                    EditorOrigin::Conversation,
                    cx,
                ),
                _ => {}
            },
        )
        .detach();
        Self { view, shown: None }
    }

    #[cfg(all(test, feature = "driver"))]
    pub(super) fn read_from(
        &self,
        engine: bytebite_code_native_client::workspace_access::LocalWorkspace,
        cx: &mut App,
    ) {
        self.view.update(cx, |view, _| view.read_from(engine));
    }

    pub(super) fn is_open(&self) -> bool {
        self.shown.is_some()
    }

    /// The open viewer, when it is the one with this id.
    pub(super) fn panel(&self, id: EntityId) -> Option<&Entity<Inspector>> {
        (self.is_open() && self.view.entity_id() == id).then_some(&self.view)
    }

    #[cfg(feature = "driver")]
    pub(super) fn driver_state(&self, cx: &App) -> Option<serde_json::Value> {
        (self.is_open()).then(|| self.view.read(cx).driver_state(cx))
    }

    pub(super) fn element(&self) -> Option<AnyElement> {
        // It covers the window and takes no room from it.
        self.is_open().then(|| {
            div()
                .absolute()
                .inset_0()
                .child(self.view.clone())
                .into_any_element()
        })
    }
}

impl Desktop {
    /// Files open in the editor for a user who chose that, and from an archive.
    pub(super) fn open_file_viewer(
        &mut self,
        key: TabId,
        session: &str,
        path: String,
        card: WeakFocusHandle,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        let in_editor = self
            .model
            .read(cx)
            .setting("general.fileLinkTarget")
            .and_then(|v| v.as_str())
            == Some("editor");
        if in_editor || self.tab(key, cx).is_some_and(|tab| tab.archive.is_some()) {
            let reference = crate::links::FileReference::at_path(path);
            self.file_link(key, session, reference, window, cx);
            return;
        }
        if self.state(cx).covered()
            || self.pages_covered(window, cx)
            || self.pages.read(cx).is_expanded()
            || !self.state(cx).visible_tabs(&self.tabs).any(|k| k == key)
        {
            return;
        }
        let shown = self.tab(key, cx);
        let Some(generation) = shown
            .filter(|tab| tab.session.as_deref() == Some(session))
            .map(|tab| tab.generation)
        else {
            return;
        };
        self.activate(key, window, cx);
        // A browser view would stand over the file.
        self.pages.update(cx, |pages, _| pages.cover());
        self.suggestions.update(cx, |list, cx| list.hide(cx));
        self.escape = None;
        // Its first page may be what a card is reading right now.
        self.tabs[&key].update(cx, |tab, cx| tab.hold_previews(true, cx));
        let model = self.model.clone();
        let opened = self.file_viewer.view.update(cx, |view, cx| {
            view.cover(&model, session, &path, window, cx)
        });
        if opened {
            self.file_viewer.shown = Some(Shown {
                tab: key,
                generation,
                session: session.to_owned(),
                card,
                started: false,
            });
        } else {
            self.tabs[&key].update(cx, |tab, cx| tab.hold_previews(false, cx));
        }
        cx.notify();
    }

    fn release_previews(&self, tab: TabId, cx: &mut Cx) {
        if let Some(view) = self.tabs.get(&tab) {
            view.update(cx, |tab, cx| tab.hold_previews(false, cx));
        }
    }

    pub(super) fn close_file_viewer(&mut self, window: &mut Window, cx: &mut Cx) {
        let Some(shown) = self.file_viewer.shown.take() else {
            return;
        };
        self.file_viewer
            .view
            .update(cx, |view, cx| view.uncover(cx));
        self.prune_file_pages(cx);
        self.release_previews(shown.tab, cx);
        match shown.card.upgrade().filter(|card| card.is_rendered(window)) {
            Some(card) => card.focus(window, cx),
            None => self.focus_editor(window, cx),
        }
        cx.notify();
    }

    /// The side panel takes the file where it stands. The draft gets the keys.
    pub(super) fn move_file_aside(&mut self, window: &mut Window, cx: &mut Cx) {
        if !self.file_viewer_holds(window, cx) {
            return;
        }
        // The panel opens below the viewer and restores its tabs first.
        self.show_inspector = true;
        self.sync_surface(window, cx);
        let view = self.file_viewer.view.clone();
        let running = view.read(cx).html_id().map(str::to_owned);
        let Some(moved) = view.update(cx, |view, cx| view.leave_window(cx)) else {
            return;
        };
        let continues = self
            .inspector
            .update(cx, |panel, cx| panel.receive(moved, window, cx));
        if continues && let Some(id) = running {
            self.follow_page(&id, cx);
        }
        if let Some(shown) = self.file_viewer.shown.take() {
            self.release_previews(shown.tab, cx);
        }
        self.prune_file_pages(cx);
        self.focus_editor(window, cx);
        cx.notify();
    }

    /// Another Session, page or dialog took the place of its conversation.
    fn file_viewer_holds(&self, window: &mut Window, cx: &mut Cx) -> bool {
        self.file_viewer.shown.as_ref().is_some_and(|shown| {
            self.state(cx).active == shown.tab
                && self.submissions.read(cx).online
                && self.tab(shown.tab, cx).is_some_and(|tab| {
                    tab.generation == shown.generation
                        && tab.session.as_ref() == Some(&shown.session)
                        && tab.archive.is_none()
                })
        }) && !self.page_obscured(window, cx)
    }

    pub(super) fn sync_file_viewer(&mut self, window: &mut Window, cx: &mut Cx) {
        if !self.file_viewer.is_open() {
            return;
        }
        // A hidden window only pauses it.
        if window.is_visible() && !self.file_viewer_holds(window, cx) {
            self.close_file_viewer(window, cx);
        }
    }

    /// A window that comes back shows its player again, still paused.
    pub(super) fn resume_viewer_page(&mut self, window: &mut Window, cx: &mut Cx) {
        let video = self
            .file_viewer
            .view
            .read(cx)
            .html_target()
            .is_some_and(|file| file.is_video());
        if let Some(shown) = self.file_viewer.shown.as_mut().filter(|_| video) {
            shown.started = false;
            self.start_viewer_page(window, cx);
        }
    }

    /// The click on the card already asked for the video or the page.
    fn start_viewer_page(&mut self, window: &mut Window, cx: &mut Cx) {
        if self.file_viewer.shown.as_ref().is_none_or(|s| s.started) {
            return;
        }
        let Some(file) = self.file_viewer.view.read(cx).html_target() else {
            return;
        };
        if let Some(shown) = &mut self.file_viewer.shown {
            shown.started = true;
        }
        self.preview_viewer_page(&file, window, cx);
    }

    fn preview_viewer_page(&mut self, file: &HtmlFile, window: &mut Window, cx: &mut Cx) {
        if self.file_viewer.is_open() && !self.page_obscured(window, cx) {
            let view = self.file_viewer.view.clone();
            self.preview_file_in(&view, file, window, cx);
        }
    }

    /// Escape reaches the viewer even when nothing in it has the focus.
    pub(super) fn escape_file_viewer(&mut self, window: &mut Window, cx: &mut Cx) -> bool {
        if !self.file_viewer.is_open() || self.file_viewer.view.read(cx).has_focus(window, cx) {
            return false;
        }
        self.close_file_viewer(window, cx);
        true
    }
}
