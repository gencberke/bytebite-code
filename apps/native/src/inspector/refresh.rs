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

    /// Returning to the window rereads folders. Git status has its own age,
    /// unless a Turn settled unseen. Focus can arrive before visibility.
    pub(super) fn refresh_on_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let stale = std::mem::take(&mut self.tabs.stale);
        if self.loading {
            self.tabs.refresh = true;
        } else if matches!(self.screen.location, Location::Root(Tab::New)) {
            self.read_overview(!stale, window, cx);
        } else {
            let recent = !stale && self.screen.page.git_marks.recent();
            self.reload(window, cx);
            self.tabs.keep_git = recent;
        }
    }

    pub(super) fn keep_git_marks(&mut self, page: &mut Page) {
        self.tabs.keep_git &= page.binding.is_some() && page.binding == self.binding();
        if self.tabs.keep_git {
            page.git_marks = std::mem::take(&mut self.screen.page.git_marks);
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
            if self.tabs.stale {
                self.tabs.stale = false;
                self.refresh_visible(window, cx);
            }
            return;
        }
        if self.screen.document_view.is_none() {
            return;
        }
        let generation = self.generation;
        self.hidden_document = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(HIDDEN_DOCUMENT).await;
            let _ = this.update_in(cx, |view, window, cx| {
                if generation == view.generation && !window.is_visible() {
                    view.release_hidden_document(cx);
                }
            });
        }));
    }

    // The worker holds the whole PDF and each nearby page its pixels. The tab
    // keeps its page, offset and zoom, as it does when it is parked.
    fn release_hidden_document(&mut self, cx: &mut Context<Self>) {
        let selected = self
            .screen
            .document_view
            .as_ref()
            .is_none_or(|(view, _)| view.read(cx).has_selection());
        if self.loading || self.document_expanded || selected {
            return;
        }
        self.invalidate(cx);
        tabs::clear_body(&mut self.screen);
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
                });
            }
            view.update_in(cx, |view, window, cx| {
                view.refresh_on_focus(window, cx);
                assert!(view.loading);
                assert_eq!(view.tabs.keep_git, !unseen);
                view.invalidate(cx);
            });
            cx.simulate_visibility_change(WindowVisibility::Visible);
        }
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
