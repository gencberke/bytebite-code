//! The panel in a window without a screen. Set `BYTEBITE_CODE_NOTICE_PICTURES`
//! to a folder to keep a picture of each state.
use super::{
    changes::{self, FileChange, Place},
    source::{Source, tests::change},
    *,
};
use crate::appearance::Appearance;
use bytebite_code_contracts::WorkspaceChangeKind as Kind;
use bytebite_code_native_client::delivery::ReviewComment;
use gpui::{HeadlessAppContext, Keystroke, WindowHandle, px};
use gpui_component::Root;
use std::sync::Arc;

#[path = "../icons.rs"]
mod icons;

struct Shown {
    cx: HeadlessAppContext,
    window: WindowHandle<Root>,
    view: Entity<Inspector>,
    _folder: tempfile::TempDir,
}

/// What the desktop paints behind the panel.
struct Ground(Entity<Inspector>);

impl Render for Ground {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(cx);
        gpui::div()
            .size_full()
            .bg(p.panel)
            .text_color(p.foreground)
            .child(self.0.clone())
    }
}

impl Shown {
    fn open(dark: bool) -> Self {
        let text = gpui_platform_apple::AppleTextSystem::new();
        let mut cx = HeadlessAppContext::with_platform(
            Arc::new(text),
            Arc::new(icons::DesktopIcons),
            gpui_platform::current_headless_renderer,
        );
        cx.allow_parking();
        cx.update(|cx| {
            gpui_component::init(cx);
            let p = Palette::new(dark, false);
            gpui_component::Theme::update(cx, |theme| {
                theme.colors.foreground = p.foreground;
                theme.colors.muted_foreground = p.muted;
            });
            let look = Appearance::new(p, cx);
            cx.set_global(look);
        });
        let folder = tempfile::tempdir().unwrap();
        let engine = LocalWorkspace::fixture(folder.path());
        let mut shown = None;
        let window = cx
            .open_window(gpui::size(px(520.), px(640.)), |window, cx| {
                let view = cx.new(|cx| {
                    let mut view = Inspector::new(engine, window, cx);
                    view.visible = true;
                    view.session = Some(Selection {
                        id: "session".into(),
                        workspace: "workspace".into(),
                        archived: false,
                        status: TurnStatus::Completed,
                    });
                    view
                });
                shown = Some(view.clone());
                let ground = cx.new(|_| Ground(view));
                cx.new(|cx| Root::new(ground, window, cx))
            })
            .unwrap();
        let mut shown = Self {
            cx,
            window,
            view: shown.unwrap(),
            _folder: folder,
        };
        shown.act(|_, window, _| window.activate_window());
        shown
    }

    fn act<R>(
        &mut self,
        act: impl FnOnce(&mut Inspector, &mut Window, &mut Context<Inspector>) -> R,
    ) -> R {
        let view = self.view.clone();
        let result = self
            .window
            .update(&mut self.cx, |_, window, cx| {
                view.update(cx, |view, cx| {
                    let result = act(view, window, cx);
                    cx.notify();
                    result
                })
            })
            .unwrap();
        self.cx.run_until_parked();
        result
    }

    fn key(&mut self, key: &'static str) {
        let key = Keystroke::parse(key).unwrap();
        let window = self.window.into();
        self.cx
            .update_window(window, move |_, window, cx| {
                window.dispatch_keystroke(key, cx)
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    fn file(&mut self, page: Page) {
        let path = page.title.clone();
        self.act(|view, _, _| {
            view.screen = Screen::new(Location::File {
                path,
                line: None,
                column: None,
                end_line: None,
            });
            view.install_page(page);
        });
    }

    fn picture(&mut self, name: &str) {
        if let Some(folder) = std::env::var_os("BYTEBITE_CODE_NOTICE_PICTURES") {
            for _ in 0..3 {
                self.act(|_, _, _| ());
            }
            let image = self.cx.capture_screenshot(self.window.into()).unwrap();
            let path = std::path::PathBuf::from(folder).join(format!("{name}.png"));
            image.save(path).unwrap();
        }
    }
}

const PATCH: &str = "@@ -2,4 +2,5 @@\n export function clampWidth(value: number) {\n\
-  return Math.min(value, 480)\n+  const widest = Math.round(window.innerWidth * 0.6)\n\
+  return Math.min(Math.max(value, 280), widest)\n }\n \n";

fn code() -> Page {
    let mut page = Page::new("apps/desktop/src/components/side-panels.ts");
    let rest: String = (0..60)
        .map(|at| format!("export const step{at} = clampWidth({at})\n"))
        .collect();
    let text = format!(
        "import {{ widths }} from './widths'\nexport function clampWidth(value: number) {{\n  \
         const widest = Math.round(window.innerWidth * 0.6)\n  \
         return Math.min(Math.max(value, 280), widest)\n}}\n\n\
         // The panel remembers its width for every session, also after the window was closed\n{rest}"
    );
    let count = text.lines().count() as u32;
    let source = Source::new(&page.title, text.into(), (1, count), false, None);
    page.source = Some(Arc::new(source));
    page.code = true;
    page.checked = true;
    page.with_change(FileChange {
        additions: 2,
        ..change(PATCH)
    })
}

fn rows(name: &str, rows: &[&[&str]]) -> Page {
    let mut page = Page::new(name);
    page.checked = true;
    for (at, row) in rows.iter().enumerate() {
        page.table_row(at.to_string(), row.iter().map(|v| v.to_string()).collect());
    }
    page
}

#[test]
fn the_changed_list_opens_a_file_with_its_changes_in_sight() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _guard = runtime.enter();
    for (name, dark) in [("dark", true), ("light", false)] {
        let mut shown = Shown::open(dark);
        shown.act(|view, window, cx| {
            view.tabs.show_files();
            view.screen = Screen::new(Location::Root(Tab::Files));
            view.install_listing(Ok(changes::tests::listing_of(&[
                ("apps/desktop/src/side-panels.ts", Kind::Modified, 34, 12),
                ("apps/desktop/src/widths.ts", Kind::Added, 18, 0),
                ("apps/desktop/src/old-panel.tsx", Kind::Deleted, 0, 96),
                ("docs/specs/workspace-files.md", Kind::Modified, 6, 2),
                ("package.json", Kind::Modified, 1, 1),
            ])));
            view.refresh_file_search(window, cx);
            view.narrow_files(true, window, cx);
            // The fixture's engine has no such session to read.
            view.task = None;
            view.loading = false;
            view.error = None;
        });
        shown.picture(&format!("files-changed-{name}"));
        shown.act(|view, window, cx| view.changed_focus.focus(window, cx));
        for key in ["down", "down", "down", "home", "down"] {
            shown.key(key);
        }
        shown.picture(&format!("files-changed-keys-{name}"));
        shown.key("enter");
        shown.act(|view, _, _| {
            let Location::File { path, .. } = &view.screen.location else {
                panic!("no file opened");
            };
            assert_eq!(path, "apps/desktop/src/side-panels.ts");
            assert!(view.screen.show_changes, "its changes are the reason");
            assert!(view.next_changed_file().is_some());
        });
    }
}

#[test]
fn the_end_of_a_long_changed_list_comes_into_sight() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _guard = runtime.enter();
    let mut shown = Shown::open(true);
    let paths: Vec<_> = (0..100).map(|at| format!("src/{at:03}/file.ts")).collect();
    shown.act(|view, window, cx| {
        view.tabs.show_files();
        view.screen = Screen::new(Location::Root(Tab::Files));
        let files: Vec<_> = (paths.iter())
            .map(|path| (path.as_str(), Kind::Modified, 1, 1))
            .collect();
        view.install_listing(Ok(changes::tests::listing_of(&files)));
        view.narrow_files(true, window, cx);
        view.changed_focus.focus(window, cx);
    });
    shown.key("end");
    shown.act(|_, _, _| ());
    assert!(shown.act(|view, _, _| view.tabs.changed.focused_in_sight()));
}

#[test]
fn chosen_lines_take_a_comment_that_follows_them() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _guard = runtime.enter();
    for (name, dark) in [("dark", true), ("light", false)] {
        let mut shown = Shown::open(dark);
        shown.file(code());
        let plain = shown.act(|view, _, _| view.screen.rows());
        shown.picture(&format!("code-{name}"));
        shown.act(|view, _, cx| view.toggle_changes_shown(cx));
        assert_eq!(shown.act(|view, _, _| view.screen.rows()), plain + 1);
        shown.picture(&format!("code-changes-{name}"));

        // The removed line and the two that came for it.
        shown.act(|view, window, cx| view.lines_focus.focus(window, cx));
        let choose = ["home", "down", "down", "shift-down", "shift-down", "enter"];
        for key in choose {
            shown.key(key);
        }
        // Escape closes an empty comment and returns to the lines.
        shown.key("escape");
        assert!(shown.act(|view, _, cx| view.comment_here(cx).is_none()));
        assert!(shown.act(|view, window, _| view.lines_focus.is_focused(window)));
        for key in choose {
            shown.key(key);
        }
        let editor = shown.act(|view, _, cx| view.comment_here(cx).expect("no comment opened"));
        assert_eq!(editor.1, Place { from: 2, to: 4 });
        let input = editor
            .0
            .read_with(&shown.cx, |editor, _| editor.input().clone());
        shown.act(|_, window, cx| {
            input.update(cx, |input, cx| {
                input.set_value("Keep the old limit.", window, cx)
            })
        });
        shown.picture(&format!("code-comment-{name}"));

        // The file grows above the lines while the comment is being written.
        shown.act(|view, _, cx| {
            let old = view.screen.page.source.clone().unwrap();
            let text = format!("// first\n{}", old.text);
            let patch = format!(
                "@@ -0,0 +1 @@\n+// first\n{}",
                PATCH.replace("+2,5", "+3,5")
            );
            let last = old.last_number().unwrap() + 1;
            let source = Source::new(
                &view.screen.page.title,
                text.into(),
                (1, last),
                false,
                Some(&change(&patch)),
            );
            assert!(source.changed(), "the patch belongs to this text");
            view.screen.page.source = Some(Arc::new(source));
            view.place_comment(cx);
        });
        let (editor, place) = shown.act(|view, _, cx| view.comment_here(cx).unwrap());
        assert_eq!(place, Place { from: 3, to: 5 });
        let outdated = shown.act(|_, _, cx| editor.read(cx).outdated());
        assert!(!outdated, "the same lines moved down by one");

        // Then the lines themselves are written anew.
        shown.act(|view, _, cx| {
            let text = "import { widths } from './widths'\nexport const widest = 480\n";
            let source = Source::new(&view.screen.page.title, text.into(), (1, 2), false, None);
            view.screen.page.source = Some(Arc::new(source));
            view.place_comment(cx);
        });
        assert!(shown.act(|_, _, cx| editor.read(cx).outdated()));
        shown.picture(&format!("code-comment-outdated-{name}"));

        let sent = std::rc::Rc::new(std::cell::RefCell::new(None));
        let heard = sent.clone();
        let view = shown.view.clone();
        let _listening = shown.cx.update(|cx| {
            cx.subscribe(&view, move |_, event: &InspectorEvent, _| {
                if let InspectorEvent::Comment { comment, .. } = event {
                    *heard.borrow_mut() = Some(comment.clone());
                }
            })
        });
        // The editor asks the panel whether the draft can take it.
        (shown.cx).update(|cx| editor.update(cx, |editor, cx| editor.submit(cx)));
        let Some(ReviewComment::Diff { diff, .. }) = sent.borrow_mut().take() else {
            panic!("the comment was not added");
        };
        // As it was quoted, before the file grew.
        assert!(diff.starts_with("@@ -3,1 +3,2 @@\n-  return Math.min(value, 480)\n+"));
    }
}

#[test]
fn each_type_of_file_has_its_own_view() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _guard = runtime.enter();
    for (name, dark) in [("dark", true), ("light", false)] {
        let mut shown = Shown::open(dark);
        shown.file(rows(
            "reports/usage.csv",
            &[
                &["month", "sessions", "tokens", "change"],
                &["January", "1,204", "18,240,112", "4.2%"],
                &["February", "1,377", "20,018,554", "9.7%"],
                &["March", "1,102", "16,774,901", "−16.2%"],
            ],
        ));
        shown.act(|view, _, _| assert!(view.screen.page.table.is_some()));
        shown.picture(&format!("table-{name}"));

        let mut page = Page::new("docs/specs/workspace-files.md");
        let text = "# Workspace files\n\nFiles shows the folder of a session and `reads` what \
            is in it. A file opens **by its type**.\n\n## Changed files\n\n- The list names what \
            is not committed.\n- A row opens the file.\n\n### Limits\n\n> Large files open in \
            parts.\n\n```ts\nconst limit = 2_000\n```\n\n| Type | View |\n| --- | --- |\n\
            | Code | Lines |\n| CSV | Table |\n";
        page.markdown = Some(text.into());
        page.source = Some(Arc::new(Source::new(
            &page.title,
            text.into(),
            (1, text.lines().count() as u32),
            false,
            None,
        )));
        page.code = true;
        page.checked = true;
        shown.file(page);
        shown.act(|view, _, _| assert!(view.screen.reads_markdown()));
        shown.picture(&format!("markdown-{name}"));
        // Its source is where its changed lines are.
        shown.act(|view, _, cx| view.toggle_changes_shown(cx));
        shown.act(|view, _, _| assert!(!view.screen.reads_markdown()));
        shown.picture(&format!("markdown-source-{name}"));

        let mut gone = Page::new("src/gone.rs");
        gone.deleted = true;
        gone.checked = true;
        gone.message("Deleted from the workspace.");
        shown.file(gone.with_change(change("@@ -1,2 +0,0 @@\n-fn main() {\n-}\n")));
        shown.act(|view, _, _| {
            assert_eq!(view.screen.rows(), 2, "a deleted file is its removed lines");
        });
        shown.picture(&format!("deleted-{name}"));
    }
}

#[test]
fn a_subagent_page_draws_its_messages_and_its_calls() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _guard = runtime.enter();
    for dark in [false, true] {
        let mut shown = Shown::open(dark);
        for (name, conversation) in [("report", false), ("conversation", true)] {
            shown.act(|view, _, _| {
                let detail = session::Detail::Agent {
                    epoch: "epoch".into(),
                    item: "child".into(),
                };
                view.screen = Screen::new(Location::Detail(detail));
                view.install_page(session::report::tests::sample(conversation));
            });
            // A brief that is higher than its fold is known after a frame.
            shown.act(|_, _, _| ());
            shown.act(|view, _, _| {
                let folds = session::report::tests::folds_its_brief(&view.screen.reading);
                assert_eq!(folds, !conversation);
            });
            shown.picture(&format!("subagent-{name}-{dark}"));
            shown.act(|view, _, cx| {
                view.toggle_reading("run-a", cx);
                view.toggle_reading("call-a", cx);
                // A later read keeps what the reader opened.
                view.install_page(session::report::tests::sample(conversation));
            });
            shown.picture(&format!("subagent-{name}-open-{dark}"));
        }
    }
}

#[test]
fn a_long_file_builds_only_the_lines_in_sight() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _guard = runtime.enter();
    let mut shown = Shown::open(true);
    let mut page = Page::new("src/long.rs");
    let text = "let wide = 1;\n".repeat(20_000);
    let source = Source::new(&page.title, text.into(), (1, 20_000), false, None);
    page.source = Some(Arc::new(source));
    page.code = true;
    page.checked = true;
    shown.file(page);
    shown.act(|view, window, cx| {
        view.lines_focus.focus(window, cx);
    });
    shown.key("end");
    shown.act(|view, _, _| {
        let list = view.screen.wrapped.as_ref().expect("long lines wrap");
        assert!(list.logical_scroll_top().item_ix > 19_900);
        let drawn = (0..20_000)
            .filter(|row| list.bounds_for_item(*row).is_some())
            .count();
        assert!(drawn < 200, "{drawn} lines were built");
    });
}
