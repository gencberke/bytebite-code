//! Focus and settled Turns ask whether the open file changed before touching it.
//! An unchanged preview keeps its player, page, selection and renderer.
use super::*;
use crate::media::revision;
use bytebite_code_contracts::WorkspaceFileContent as Content;
use gpui::WindowVisibility;
use std::time::Duration;

/// Long enough that switching away and back never reopens a document.
const HIDDEN_DOCUMENT: Duration = Duration::from_secs(30);

pub(super) struct FileCheck {
    // A trigger during the check can belong to a write after it.
    again: bool,
    // Showing the window started or joined it. Its activation follows.
    returned: bool,
    _task: Task<()>,
}

impl Inspector {
    /// Compare the painted revision with the file, without reading its body.
    /// False when there is no checked page to keep.
    pub(super) fn check_file(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let page = &self.screen.page;
        if self.error.is_some()
            || !page.checked
            || !matches!(self.screen.location, Location::File { .. })
        {
            return false;
        }
        let (Some(session), Some(revision)) = (&self.session, page.revision.clone()) else {
            return false;
        };
        if let Some(check) = &mut self.file_check {
            check.again = true;
            return true;
        }
        let (engine, id) = (self.engine.clone(), session.id.clone());
        let workspace = std::path::PathBuf::from(&session.workspace);
        let path = page.title.clone();
        let generation = self.generation;
        let task = cx.spawn_in(window, async move |this, cx| {
            let executor = cx.background_executor().clone();
            let mut answer = revision::check(&engine, id, path, revision, &executor).await;
            // A removed folder is an answer. A claimed one is still there.
            if matches!(answer, Err(Content::WorkspaceUnavailable))
                && executor
                    .spawn(async move { matches!(workspace.try_exists(), Ok(false)) })
                    .await
            {
                answer = Err(Content::Missing);
            }
            let _ = this.update_in(cx, |view, window, cx| {
                if generation == view.generation && view.visible {
                    view.file_checked(answer, window, cx);
                }
            });
        });
        self.file_check = Some(FileCheck {
            again: false,
            returned: false,
            _task: task,
        });
        true
    }

    /// Only an answer about this revision may stop a player or replace the page.
    fn file_checked(
        &mut self,
        answer: Result<(), Content>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let again = self.file_check.take().is_some_and(|check| check.again);
        if answer.is_err_and(|answer| !revision::inconclusive(&answer)) {
            self.reload(window, cx);
            return;
        }
        // Desktop closes a covered or inactive page on its own.
        if self.html.is_some() && self.html_frame(cx).is_none() {
            self.close_html(cx);
        }
        if again {
            self.check_file(window, cx);
        }
    }

    /// Activation can arrive before the window is presented. Wait for the
    /// visibility change rather than reading while still hidden.
    pub(super) fn refresh_on_activation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !window.is_visible() {
            return;
        }
        // Showing the window has just started this read. One return, one read.
        let checking = self
            .file_check
            .as_mut()
            .is_some_and(|check| std::mem::take(&mut check.returned));
        let reading = self.loading && self.tabs.returned == Some(self.generation);
        if (checking || reading) && !self.tabs.stale {
            return;
        }
        self.refresh_on_return(window, cx);
    }

    pub(super) fn keep_git_marks(&mut self, page: &mut Page) {
        self.tabs.keep_git &= page.binding.is_some() && page.binding == self.binding();
        if self.tabs.keep_git {
            page.git_marks = std::mem::take(&mut self.screen.page.git_marks);
        }
    }

    /// Returning to the window rereads folders. Git status has its own age,
    /// unless a Turn settled unseen.
    fn refresh_on_return(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let stale = std::mem::take(&mut self.tabs.stale);
        // The task watch reads its own pages again on every return.
        if !self.visible || self.side_selected() || self.shows_tasks() {
            return;
        }
        if self.loading {
            // These did not queue an extra read on focus; stale work still
            // has to survive the in-flight read.
            if stale
                || !matches!(
                    self.screen.location,
                    Location::Root(Tab::Changes) | Location::Diff(_) | Location::Detail(_)
                )
            {
                self.tabs.refresh = true;
            }
            return;
        }
        if matches!(self.screen.location, Location::Root(Tab::New)) {
            self.read_overview(!stale, window, cx);
        } else if matches!(self.screen.location, Location::Root(Tab::Files)) {
            let recent = !stale && self.screen.page.git_marks.recent();
            self.reload(window, cx);
            self.tabs.keep_git = recent;
        } else if matches!(self.screen.location, Location::File { .. }) {
            self.refresh_visible(window, cx);
        } else if matches!(
            self.screen.location,
            Location::Root(Tab::Changes) | Location::Diff(_)
        ) {
            let list = if matches!(self.screen.location, Location::Diff(_)) {
                self.back.last()
            } else {
                Some(&self.screen)
            };
            let read = stale
                || self.error.is_some()
                || list
                    .and_then(|s| s.page.changes_read_at)
                    .is_none_or(|at| at.elapsed() >= Self::CHANGES_FRESH_FOR);
            if read {
                self.reload(window, cx);
            }
        } else if stale && matches!(self.screen.location, Location::Detail(_)) {
            self.reload(window, cx);
        }
    }

    pub(super) fn preview_visibility(
        &mut self,
        visibility: WindowVisibility,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.hidden_document = None;
        if !self.visible || self.side_selected() {
            return;
        }
        if visibility == WindowVisibility::Visible {
            self.refresh_on_return(window, cx);
            self.tabs.returned = self.loading.then_some(self.generation);
            if let Some(check) = &mut self.file_check {
                check.returned = true;
            }
            return;
        }
        self.sync_hidden_document(window, cx);
    }

    /// A PDF can finish loading or reloading after the window hid. Arm the
    /// release timer for whatever document is present now.
    pub(super) fn sync_hidden_document(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hidden_document = None;
        if window.is_visible()
            || !self.visible
            || self.side_selected()
            || !self.hidden_document_present()
        {
            return;
        }
        self.arm_hidden_document(window, cx);
    }

    fn hidden_document_present(&self) -> bool {
        self.screen.document_view.is_some()
            || self
                .screen
                .page
                .document
                .as_ref()
                .is_some_and(|doc| doc.holds_worker())
            || (self.screen.page.document.is_some()
                && matches!(&self.screen.location, Location::File { path, .. }
                    if path.to_ascii_lowercase().ends_with(".pdf")))
    }

    fn arm_hidden_document(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hidden_document = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(HIDDEN_DOCUMENT).await;
            let _ = this.update_in(cx, |view, window, cx| {
                if !window.is_visible() {
                    view.release_hidden_document(window, cx);
                }
            });
        }));
    }

    // The worker holds the whole PDF and each nearby page its pixels. The tab
    // keeps its page, offset and zoom, as it does when it is parked.
    fn release_hidden_document(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hidden_document = None;
        if window.is_visible()
            || !self.visible
            || self.side_selected()
            || !self.hidden_document_present()
        {
            return;
        }
        if self.loading {
            self.arm_hidden_document(window, cx);
            return;
        }
        let selected = self
            .screen
            .document_view
            .as_ref()
            .is_some_and(|(view, _)| view.read(cx).has_selection());
        if selected {
            return;
        }
        let expanded = self.document_expanded;
        self.invalidate(cx);
        tabs::clear_body(&mut self.screen);
        // An expanded file keeps its place until the return reads it again.
        self.document_expanded = expanded;
        self.rereading = expanded;
        self.tabs.stale = true;
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualTestContext};

    fn open<'a>(
        folder: &std::path::Path,
        location: Location,
        cx: &'a mut TestAppContext,
    ) -> (Entity<Inspector>, &'a mut VisualTestContext) {
        cx.update(gpui_component::init);
        let engine = LocalWorkspace::fixture(folder);
        // The reads matter here, not the panel it draws.
        let cx = cx.add_empty_window();
        let view = cx.update(|window, cx| cx.new(|cx| Inspector::new(engine, window, cx)));
        view.update(cx, |view, _| {
            view.visible = true;
            view.session = Some(Selection {
                id: "session".into(),
                workspace: folder.to_string_lossy().into_owned(),
                archived: false,
                status: TurnStatus::Completed,
            });
            view.screen = Screen::new(location);
        });
        (view, cx)
    }

    fn file(path: &str) -> Location {
        Location::File {
            path: path.into(),
            line: None,
            end_line: None,
            column: None,
        }
    }

    fn page(path: &str) -> Page {
        Page {
            title: path.into(),
            checked: true,
            binding: Some("binding".into()),
            revision: Some("first".into()),
            ..Default::default()
        }
    }

    // The engine answers from its own threads.
    fn settle(
        view: &Entity<Inspector>,
        cx: &mut VisualTestContext,
        done: impl Fn(&Inspector) -> bool,
    ) {
        for _ in 0..400 {
            cx.executor().advance_clock(Duration::from_secs(1));
            cx.run_until_parked();
            if view.read_with(cx, |view, _| done(view)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the inspector did not settle");
    }

    #[gpui::test]
    fn a_settled_turn_and_focus_check_every_kind_of_open_file(cx: &mut TestAppContext) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        cx.executor().allow_parking();
        let folder = tempfile::tempdir().unwrap();
        let (view, cx) = open(folder.path(), file("clip.mp3"), cx);
        let pages: [fn(&mut Page); 3] = [
            |page| page.code = true,
            |page| page.audio = true,
            |page| {
                let image = gpui::Image::from_bytes(gpui::ImageFormat::Png, vec![0]);
                page.image = Some(picture::Picture::encoded(image));
            },
        ];
        for kind in pages {
            view.update_in(cx, |view, window, cx| {
                view.screen.page = page("clip.mp3");
                kind(&mut view.screen.page);
                let generation = view.generation;
                view.refresh_changes_if(|_| true, window, cx);
                assert!(view.file_check.take().is_some());

                // Focus uses the same check, and a second trigger joins it.
                view.refresh_visible(window, cx);
                view.refresh_visible(window, cx);
                assert!(view.file_check.as_ref().is_some_and(|check| check.again));
                view.file_checked(Ok(()), window, cx);
                assert!(view.file_check.take().is_some_and(|check| !check.again));
                assert!(!view.loading && view.generation == generation);

                view.file_checked(Err(Content::StaleCursor), window, cx);
                assert!(view.loading && view.rereading);
                view.invalidate(cx);
            });
        }
    }

    #[gpui::test]
    fn one_return_checks_an_open_file_once(cx: &mut TestAppContext) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        cx.executor().allow_parking();
        let folder = tempfile::tempdir().unwrap();
        let (view, cx) = open(folder.path(), file("clip.mp3"), cx);
        view.update(cx, |view, _| view.screen.page = page("clip.mp3"));
        view.update_in(cx, |view, window, cx| {
            view.preview_visibility(WindowVisibility::Visible, window, cx);
            let again = |view: &Inspector| view.file_check.as_ref().unwrap().again;
            view.refresh_on_activation(window, cx);
            assert!(!again(view), "the activation of this return checked again");
            // The reader left and came back during a slow check.
            view.refresh_on_activation(window, cx);
            assert!(again(view));
            view.invalidate(cx);
        });
    }

    #[gpui::test]
    fn recent_git_marks_also_answer_for_a_folder_opened_later(cx: &mut TestAppContext) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        cx.executor().allow_parking();
        let folder = tempfile::tempdir().unwrap();
        let (view, cx) = open(folder.path(), Location::Root(Tab::Files), cx);
        view.update_in(cx, |view, window, cx| {
            view.screen.page.binding = Some("binding".into());
            view.run(window, cx, async { Ok::<_, String>(()) }, |_, ()| {});
            view.tabs.keep_git = true;
        });
        settle(&view, cx, |view| !view.loading);
        // A folder read starts Git only while this is empty.
        view.read_with(cx, |view, _| assert!(view.git_read.is_some()));
    }

    #[gpui::test]
    fn a_hidden_panel_reads_its_subagents_once_when_it_returns(cx: &mut TestAppContext) {
        use bytebite_code_contracts::{EngineEvent, EngineUpdate, HistoryWindow};
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        cx.executor().allow_parking();
        let folder = tempfile::tempdir().unwrap();
        let text = serde_json::json!({
            "preview": "test", "complete": true, "byteLength": "4",
            "textRef": {"id": "field", "revision": "1"}
        });
        let turn = serde_json::from_value(serde_json::json!({
            "id": "turn", "sessionId": "child", "position": 1, "origin": "user",
            "status": "completed", "startedAtMs": 1, "modelProvider": text, "modelId": text,
            "runtimeMode": text, "itemCount": 1, "requestCount": 0, "noticeCount": 0,
            "planCount": 0, "hasUnfinishedContent": false, "hasUnfinishedMessageContent": false
        }))
        .unwrap();
        let finished = [EngineEvent {
            sequence: 1,
            update: EngineUpdate::TurnChanged {
                session_id: "child".into(),
                turn: Box::new(turn),
            },
        }];
        let child = session::Child {
            epoch: "epoch".into(),
            parent: "session".into(),
            item: "item".into(),
            task: "task".into(),
            session: "child".into(),
            position: 1,
        };
        let report = Location::Detail(session::Detail::Child(child, HistoryWindow::Latest));
        let (view, cx) = open(folder.path(), report, cx);
        cx.simulate_visibility_change(WindowVisibility::Hidden);
        view.update_in(cx, |view, window, cx| {
            view.child_updates(&finished, window, cx);
            view.child_updates(&finished, window, cx);
            assert!(!view.loading, "a hidden panel read a report");
        });
        cx.simulate_visibility_change(WindowVisibility::Visible);
        view.update_in(cx, |view, window, cx| {
            view.refresh_on_activation(window, cx);
            assert!(view.loading && !view.tabs.refresh, "one return reads once");
            view.invalidate(cx);
            view.screen = Screen::new(Location::Root(Tab::Session));
        });
        // The list reads on every return, and that is its only read.
        cx.simulate_visibility_change(WindowVisibility::Hidden);
        cx.simulate_visibility_change(WindowVisibility::Visible);
        view.update(cx, |view, cx| {
            assert!(view.loading && !view.tabs.refresh, "one return reads once");
            view.invalidate(cx);
        });
    }

    #[gpui::test]
    fn a_refused_check_keeps_the_page_until_its_folder_is_gone(cx: &mut TestAppContext) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        cx.executor().allow_parking();
        let folder = tempfile::tempdir().unwrap();
        // This engine has no such Session, so it refuses as it does during a
        // branch switch.
        let (view, cx) = open(folder.path(), file("clip.mp3"), cx);
        let generation = view.update_in(cx, |view, window, cx| {
            view.screen.page = page("clip.mp3");
            view.refresh_visible(window, cx);
            view.generation
        });
        settle(&view, cx, |view| view.file_check.is_none());
        view.read_with(cx, |view, _| {
            assert!(!view.loading && view.error.is_none());
            assert_eq!(view.generation, generation);
            assert!(view.screen.page.checked);
        });

        folder.close().unwrap();
        view.update_in(cx, |view, window, cx| view.refresh_visible(window, cx));
        settle(&view, cx, |view| view.error.is_some());
    }

    #[gpui::test]
    fn focus_before_visibility_reads_the_git_state_of_an_unseen_turn(cx: &mut TestAppContext) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        cx.executor().allow_parking();
        let folder = tempfile::tempdir().unwrap();
        let (view, cx) = open(folder.path(), Location::Root(Tab::Files), cx);
        for unseen in [false, true] {
            view.update(cx, |view, cx| {
                view.invalidate(cx);
                view.screen.page.git_marks = files::GitMarks::from_changes(Vec::new());
            });
            if unseen {
                cx.simulate_visibility_change(WindowVisibility::Hidden);
                view.update_in(cx, |view, window, cx| {
                    view.refresh_changes_if(|_| true, window, cx);
                    assert!(!view.loading, "a hidden window reads nothing");
                    view.refresh_on_activation(window, cx);
                    assert!(!view.loading, "focus before visibility waits");
                    assert!(view.tabs.stale);
                });
                cx.simulate_visibility_change(WindowVisibility::Visible);
            } else {
                view.update_in(cx, |view, window, cx| {
                    view.refresh_on_activation(window, cx)
                });
            }
            view.read_with(cx, |view, _| {
                assert!(view.loading);
                assert_eq!(view.tabs.keep_git, !unseen);
            });
            if unseen {
                view.update_in(cx, |view, window, cx| {
                    view.refresh_on_activation(window, cx);
                    assert!(!view.tabs.refresh, "one return reads once");
                });
            }
            view.update(cx, |view, cx| view.invalidate(cx));
        }
    }

    fn pdf_page() -> Page {
        use crate::inspector::document::Position;
        use bytebite_code_contracts::{
            WorkspaceFileContent, WorkspaceFileRead, WorkspacePreviewFormat,
        };
        let read = WorkspaceFileRead {
            session_id: "session".into(),
            path: "paper.pdf".into(),
            workspace_binding: Some("root".into()),
            revision: Some("one".into()),
            size_bytes: Some(2048),
            content: WorkspaceFileContent::Preview {
                format: WorkspacePreviewFormat::Pdf,
            },
        };
        let document = Position::first(read, WorkspacePreviewFormat::Pdf).unwrap();
        Page {
            title: "paper.pdf".into(),
            checked: true,
            document: Some(document),
            ..Default::default()
        }
    }

    #[gpui::test]
    fn focus_before_visibility_waits_and_a_visible_return_consumes_stale_once(
        cx: &mut TestAppContext,
    ) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        cx.executor().allow_parking();
        let folder = tempfile::tempdir().unwrap();
        let (view, cx) = open(folder.path(), file("clip.mp3"), cx);
        cx.simulate_visibility_change(WindowVisibility::Hidden);
        view.update(cx, |view, _| view.tabs.stale = true);
        view.update_in(cx, |view, window, cx| {
            assert!(!window.is_visible());
            view.refresh_on_activation(window, cx);
            assert!(!view.loading, "a hidden activation reads nothing");
            assert!(view.tabs.stale, "visibility still owns the stale return");
            assert_eq!(view.generation, 0);
        });
        cx.simulate_visibility_change(WindowVisibility::Visible);
        view.read_with(cx, |view, _| {
            assert!(view.loading);
            assert!(!view.tabs.stale);
            assert!(!view.tabs.refresh);
            assert_eq!(view.generation, 1, "the return starts one read");
        });
        view.update(cx, |view, cx| view.invalidate(cx));
    }

    #[gpui::test]
    fn a_visible_return_consumes_stale_for_every_refreshable_panel(cx: &mut TestAppContext) {
        use bytebite_code_contracts::{
            WorkspaceChangeKind as Change, WorkspaceChangeLayer as Layer, WorkspaceFileChange,
            WorkspacePatchAvailability as Availability,
        };
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        cx.executor().allow_parking();
        let folder = tempfile::tempdir().unwrap();
        let diff = Location::Diff(Arc::new(WorkspaceFileChange {
            path: "src/lib.rs".into(),
            layer: Layer::Unstaged,
            change: Change::Modified,
            additions: 1,
            deletions: 0,
            availability: Availability::Ready,
            patch: None,
            message: None,
        }));
        let locations = [
            file("src/lib.rs"),
            Location::Root(Tab::New),
            Location::Root(Tab::Files),
            Location::Root(Tab::Changes),
            diff,
        ];
        let (view, cx) = open(folder.path(), file("src/lib.rs"), cx);
        for location in locations {
            let loading = matches!(location, Location::Root(Tab::New));
            view.update(cx, |view, cx| {
                view.invalidate(cx);
                view.screen = Screen::new(location);
                view.tabs.stale = true;
                view.loading = loading;
            });
            view.update_in(cx, |view, window, cx| {
                view.refresh_on_activation(window, cx);
                assert!(!view.tabs.stale);
                view.invalidate(cx);
            });
        }
    }

    #[gpui::test]
    fn a_pdf_installed_while_hidden_releases_its_worker_after_the_hidden_delay(
        cx: &mut TestAppContext,
    ) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        cx.executor().allow_parking();
        let folder = tempfile::tempdir().unwrap();
        let (view, cx) = open(folder.path(), file("paper.pdf"), cx);
        cx.simulate_visibility_change(WindowVisibility::Hidden);
        view.update_in(cx, |view, window, cx| {
            assert!(!window.is_visible());
            view.run(
                window,
                cx,
                async { Ok::<_, String>(pdf_page()) },
                |view, page| view.install_page(page),
            );
        });
        settle(&view, cx, |view| !view.loading);
        view.update(cx, |view, _| {
            assert!(view.screen.page.document.is_some());
            assert!(view.hidden_document.is_some());
            view.document_expanded = true;
        });
        cx.run_until_parked();
        cx.executor()
            .advance_clock(HIDDEN_DOCUMENT + Duration::from_secs(1));
        cx.run_until_parked();
        view.read_with(cx, |view, _| {
            assert!(view.screen.page.document.is_none());
            assert!(view.tabs.stale);
            assert!(view.expanded_file(), "the file left its full size");
        });
        cx.simulate_visibility_change(WindowVisibility::Visible);
        view.update(cx, |view, cx| {
            assert!(view.loading && view.expanded_file());
            view.invalidate(cx);
        });
    }

    #[gpui::test]
    fn a_hidden_pdf_rearms_the_release_while_loading(cx: &mut TestAppContext) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        cx.executor().allow_parking();
        let folder = tempfile::tempdir().unwrap();
        let (view, cx) = open(folder.path(), file("paper.pdf"), cx);
        view.update(cx, |view, _| view.screen.page = pdf_page());
        cx.simulate_visibility_change(WindowVisibility::Hidden);
        view.update(cx, |view, _| view.loading = true);
        cx.run_until_parked();
        cx.executor()
            .advance_clock(HIDDEN_DOCUMENT + Duration::from_secs(1));
        cx.run_until_parked();
        view.read_with(cx, |view, _| {
            assert!(view.screen.page.document.is_some());
            assert!(view.hidden_document.is_some());
        });
        cx.run_until_parked();
        view.update(cx, |view, _| view.loading = false);
        cx.executor()
            .advance_clock(HIDDEN_DOCUMENT + Duration::from_secs(1));
        cx.run_until_parked();
        view.read_with(cx, |view, _| {
            assert!(view.screen.page.document.is_none());
            assert!(view.tabs.stale);
        });
    }

    #[test]
    fn a_reread_keeps_the_painted_text_and_the_line_the_reader_reached() {
        let mut screen = Screen::new(Location::File {
            path: "notes.txt".into(),
            line: None,
            end_line: None,
            column: None,
        });
        screen.page.code = true;
        for line in 1..=9 {
            screen.page.source_line("text", line.to_string());
        }
        screen.prepare_read();
        assert_eq!(screen.page.rows.len(), 9);
        // The reader moves on while the new text is being read.
        screen.scroll.scroll_to_item(6, gpui::ScrollStrategy::Top);
        screen.release_wrapped();
        screen.remember_source_anchor();
        assert_eq!(screen.source_anchor, Some(7));
    }
}
