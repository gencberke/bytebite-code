use super::{
    super::{Inspector, Location, Screen, Selection, Tab},
    *,
};
use crate::{appearance::Appearance, inspector::InspectorEvent, theme::Palette};
use bytebite_code_contracts::{
    TurnStatus, WorkspaceChangeKind as Kind, WorkspacePatchAvailability as Availability,
};
use bytebite_code_native_client::delivery::ReviewComment;
use gpui::{AppContext as _, Entity, TestAppContext, VisualTestContext, px, size};
use gpui_component::WindowExt as _;
use sections::Scroll;

fn change(path: &str, patch: String) -> WorkspaceFileChange {
    WorkspaceFileChange {
        path: path.into(),
        layer: Layer::Unstaged,
        change: Kind::Modified,
        additions: 1,
        deletions: 1,
        availability: Availability::Ready,
        patch: Some(patch),
        message: None,
    }
}

pub(super) fn edit(path: &str, text: &str) -> WorkspaceFileChange {
    change(path, format!("@@ -1 +1 @@\n-old\n+{text}\n"))
}

pub(super) fn open(
    files: Vec<WorkspaceFileChange>,
    cx: &mut TestAppContext,
) -> (Entity<Inspector>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        let look = Appearance::new(Palette::new(true, false), cx);
        cx.set_global(look);
    });
    let folder = tempfile::tempdir().unwrap();
    let engine = LocalWorkspace::fixture(folder.path());
    let mut shown = None;
    // Dialogs need the window root of the app.
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| {
            let mut view = Inspector::new(engine, window, cx);
            view.visible = true;
            view.session = Some(Selection {
                id: "session".into(),
                workspace: "workspace".into(),
                archived: false,
                status: TurnStatus::Completed,
            });
            view.tabs.show_changes();
            view.screen = Screen::new(Location::Root(Tab::Changes));
            view
        });
        shown = Some(view.clone());
        gpui_component::Root::new(view, window, cx)
    });
    let view = shown.unwrap();
    cx.simulate_resize(size(px(480.), px(600.)));
    read(&view, files, cx);
    (view, cx)
}

fn read(view: &Entity<Inspector>, files: Vec<WorkspaceFileChange>, cx: &mut VisualTestContext) {
    view.update(cx, |view, cx| {
        view.install_page(Listing::new(files, false).page());
        view.compare_comment(cx);
        cx.notify();
    });
    cx.run_until_parked();
}

/// The added comment, as the draft gets it.
fn submit(view: &Entity<Inspector>, cx: &mut VisualTestContext) -> (String, String) {
    let sent = std::rc::Rc::new(std::cell::RefCell::new(None));
    let heard = sent.clone();
    let listening = cx.update(|_, cx| {
        cx.subscribe(view, move |_, event: &InspectorEvent, _| {
            if let InspectorEvent::Comment { comment, .. } = event {
                *heard.borrow_mut() = Some(comment.clone());
            }
        })
    });
    let editor = view.read_with(cx, |view, _| view.editor.clone().unwrap());
    editor.update(cx, |editor, cx| editor.submit(cx));
    drop(listening);
    match sent.borrow_mut().take() {
        Some(ReviewComment::Diff { diff, label, .. }) => (label, diff),
        _ => panic!("the comment was not added"),
    }
}

fn write(view: &Entity<Inspector>, text: &'static str, cx: &mut VisualTestContext) {
    let editor = view.read_with(cx, |view, _| view.editor.clone().unwrap());
    let input = editor.read_with(cx, |editor, _| editor.input().clone());
    input.update_in(cx, |input, window, cx| input.set_value(text, window, cx));
}

#[gpui::test]
fn folds_selection_and_an_open_comment_survive_a_refresh(cx: &mut TestAppContext) {
    let files = vec![edit("a", "one"), edit("b", "one"), edit("c", "one")];
    let (view, cx) = open(files, cx);
    view.update_in(cx, |view, window, cx| {
        assert_eq!(view.screen.changes.bodies.len(), 3, "every file opens");
        view.screen.changes.toggle(0);
        view.press_line(1, 0, false, window, cx);
        view.press_line(1, 1, true, window, cx);
        view.comment_on_line(1, 1, window, cx);
        view.press_line(2, 1, false, window, cx);
    });
    write(&view, "Check this", cx);
    // Another file moves every row and the commented lines change.
    let files = vec![
        edit("0", "one"),
        edit("a", "two"),
        edit("b", "two"),
        edit("c", "one"),
    ];
    read(&view, files, cx);
    view.update(cx, |view, _| {
        let changes = &view.screen.changes;
        assert!(changes.expanded(0));
        assert!(!changes.expanded(1));
        assert!(
            !changes.bodies.contains_key(&1),
            "a folded diff is not kept"
        );
        assert!(changes.bodies[&2].range.is_none());
        assert!(changes.bodies[&3].range.is_some(), "its patch is the same");
    });
    let (label, diff) = submit(&view, cx);
    assert_eq!(label, "−1–+1");
    assert_eq!(diff, "@@ -1,1 +1,1 @@\n-old\n+one");
}

#[gpui::test]
fn a_comment_outside_the_selection_takes_its_own_line(cx: &mut TestAppContext) {
    let (view, cx) = open(vec![edit("a", "one")], cx);
    view.update_in(cx, |view, window, cx| {
        view.press_line(0, 0, false, window, cx);
        view.comment_on_line(0, 1, window, cx);
    });
    write(&view, "Here", cx);
    assert_eq!(submit(&view, cx).0, "+1");
}

#[gpui::test]
fn leaving_changes_keeps_the_comment_and_coming_back_shows_it(cx: &mut TestAppContext) {
    let (view, cx) = open(vec![edit("a", "one")], cx);
    view.update_in(cx, |view, window, cx| {
        view.press_line(0, 1, false, window, cx);
        view.comment_on_line(0, 1, window, cx);
    });
    cx.run_until_parked();
    write(&view, "Keep me", cx);
    let show = |visible, cx: &mut VisualTestContext| {
        view.update(cx, |view, cx| {
            view.visible = visible;
            cx.notify();
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.has_active_dialog(cx))
    };
    assert!(show(true, cx));
    assert!(!show(false, cx));
    assert!(show(true, cx));
    view.update_in(cx, |view, window, cx| {
        let editor = view.editor.clone().unwrap();
        assert_eq!(editor.read(cx).input().read(cx).value(), "Keep me");
        view.cancel_comment(window, cx);
        assert!(!window.has_active_dialog(cx));
        assert!(view.screen.changes.bodies[&0].focus.is_focused(window));
    });
}

#[gpui::test]
fn the_place_moves_to_the_next_file_when_the_top_one_is_gone(cx: &mut TestAppContext) {
    let names = ["a", "b", "c", "d", "e", "f", "g", "h"];
    let files = |skip: &str| {
        let names = names.iter().filter(|name| **name != skip);
        names.map(|name| edit(name, "one")).collect::<Vec<_>>()
    };
    let (view, cx) = open(files(""), cx);
    cx.simulate_resize(size(px(480.), px(200.)));
    let top = |cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| {
            let top = view.screen.changes.list.as_ref().unwrap();
            match view.screen.changes.items[top.logical_scroll_top().item_ix] {
                sections::Item::File(index) => view.screen.page.changes.files[index].path.clone(),
                _ => String::new(),
            }
        })
    };
    view.update(cx, |view, cx| {
        let list = view.screen.changes.list.as_ref().unwrap();
        // The summary and the layer heading come first.
        list.scroll_to(gpui::ListOffset {
            item_ix: 4,
            offset_in_item: px(5.),
        });
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(top(cx), "c");
    read(&view, files("c"), cx);
    assert_eq!(top(cx), "d");
}

#[gpui::test]
fn tab_reaches_a_file_below_the_fold(cx: &mut TestAppContext) {
    let files = (0..40).map(|n| edit(&format!("{n:02}"), "one")).collect();
    let (view, cx) = open(files, cx);
    let reached = |cx: &mut VisualTestContext| {
        view.update_in(cx, |view, window, cx| {
            let last = view.screen.changes.focus(39).unwrap();
            last.contains_focused(window, cx)
        })
    };
    for _ in 0..400 {
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
        if reached(cx) {
            return;
        }
    }
    panic!("the last file never got the focus");
}

#[gpui::test]
fn numbers_select_lines_and_code_selects_text(cx: &mut TestAppContext) {
    let (view, cx) = open(vec![edit("a", "one two three")], cx);
    let (frame, range) = (
        view.read_with(cx, |view, _| view.screen.changes.bodies[&0].frame.get()),
        |cx: &mut VisualTestContext| {
            view.read_with(cx, |view, _| view.screen.changes.bodies[&0].range.is_some())
        },
    );
    let drag = |from: f32, to: f32, cx: &mut VisualTestContext| {
        let at = |x| frame.origin + gpui::point(px(x), px(12.));
        let none = gpui::Modifiers::default();
        cx.simulate_mouse_down(at(from), gpui::MouseButton::Left, none);
        cx.simulate_mouse_move(at(to), gpui::MouseButton::Left, none);
        cx.simulate_mouse_up(at(to), gpui::MouseButton::Left, none);
        cx.run_until_parked();
        cx.update(gpui_base::TextSelection::selected_text)
    };
    let text = drag(70., 200., cx);
    assert!(
        "old".contains(text.trim()) && !text.trim().is_empty(),
        "{text:?}"
    );
    assert!(!range(cx), "code never selects lines");
    // Right of the comment button, which has its own press.
    assert_eq!(drag(30., 200., cx), "");
    assert!(range(cx));
}

#[gpui::test]
fn a_large_read_builds_only_what_is_in_sight(cx: &mut TestAppContext) {
    let long: String = (0..5_000).map(|n| format!("+line {n}\n")).collect();
    let patch = format!("@@ -0,0 +1,5000 @@\n{long}");
    let files = (0..150)
        .map(|n| change(&format!("file-{n:03}"), patch.clone()))
        .collect();
    let (view, cx) = open(files, cx);
    view.update(cx, |view, cx| {
        let bodies = &view.screen.changes.bodies;
        assert!((1..6).contains(&bodies.len()), "{} diffs", bodies.len());
        let Scroll::Wrapped(list) = &bodies[&0].scroll else {
            panic!("a long wrapped diff scrolls in its box");
        };
        assert!(list.bounds_for_item(0).is_some());
        assert!(
            list.bounds_for_item(60).is_none(),
            "an unseen row was built"
        );
        view.hide_panel(cx);
        assert!(view.screen.changes.bodies.is_empty());
    });
}

#[gpui::test]
fn the_wheel_moves_a_diff_first_and_the_list_from_its_edge(cx: &mut TestAppContext) {
    let long: String = (0..60).map(|n| format!("+line {n}\n")).collect();
    let patch = format!("@@ -0,0 +1,60 @@\n{long}");
    let files = (0..9)
        .map(|n| change(&format!("file-{n}"), patch.clone()))
        .collect();
    let (view, cx) = open(files, cx);
    for wrap in [true, false] {
        view.update(cx, |view, cx| {
            view.screen.wrap = wrap;
            view.screen.changes.rewrap(wrap);
            cx.notify();
        });
        cx.run_until_parked();
        let wheel = |down: f32, cx: &mut VisualTestContext| {
            cx.simulate_event(gpui::ScrollEvent {
                position: gpui::point(px(240.), px(300.)),
                delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-down))),
                ..Default::default()
            });
            cx.run_until_parked();
            view.read_with(cx, |view, _| {
                let changes = &view.screen.changes;
                let list = changes.list.as_ref().unwrap();
                (
                    changes.bodies[&0].scroll.top(60),
                    list.scroll_px_offset_for_scrollbar().y,
                )
            })
        };
        let (row, list) = wheel(160., cx);
        assert!(row > 0 && list == px(0.), "wrap {wrap}: {row} {list:?}");
        // The rest of this diff, then past its end.
        wheel(5_000., cx);
        wheel(5_000., cx);
        let (_, list) = wheel(40., cx);
        assert!(list < px(0.), "wrap {wrap}: the list is stuck");
        wheel(-5_000., cx);
        wheel(-5_000., cx);
    }
}

#[gpui::test]
fn copy_diff_takes_the_whole_patch(cx: &mut TestAppContext) {
    let (view, cx) = open(vec![edit("file", "new")], cx);
    view.update(cx, |view, cx| {
        view.copy_diff(0, cx);
        assert!(matches!(view.copied, Some((_, true, _))));
    });
    let text = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(text.as_deref(), Some("@@ -1 +1 @@\n-old\n+new\n"));
}
