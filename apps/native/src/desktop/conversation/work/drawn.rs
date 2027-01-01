//! A settled Turn in the whole window: its patch, its tables and recordings,
//! and the same Turn in an archive. `notices::states::picture` keeps pictures.
use super::super::notices::states::{item, picture, show, value};
use super::*;
use crate::desktop::test_window::{Shown, on_a_window};
// The gpui glob otherwise shadows the standard test attribute.
use ::core::prelude::v1::test;
use bytebite_code_native_client::workspace_access::LocalArchiveEntry;
use serde_json::{Value, json};

fn input(shown: &mut Shown, event: PlatformInput) {
    AnyWindowHandle::from(shown.window)
        .update(&mut shown.cx, |_, window, cx| {
            window.dispatch_event(event, cx);
        })
        .unwrap();
    shown.settle();
}

fn on_tab<R>(
    shown: &mut Shown,
    act: impl FnOnce(&mut Conversation, &mut Window, &mut ViewCx) -> R,
) -> R {
    let mut result = None;
    shown.act(|this, window, cx| {
        let active = this.state(cx).active;
        result = Some(this.tabs[&active].update(cx, |tab, cx| {
            cx.notify();
            act(tab, window, cx)
        }));
    });
    result.unwrap()
}

/// A picture in each theme, which ends in the light one.
fn pictures(shown: &mut Shown, name: &str) {
    for mode in ["dark", "light"] {
        shown.event(json!({
            "kind":"settingChanged", "setting":{"key":"appearance", "value":{"mode":mode}}
        }));
        picture(shown, &format!("{name}-{mode}"));
    }
}

/// Opens Find on the first match in the reply, as its search does.
fn find(shown: &mut Shown, query: &str) {
    shown.act(|this, window, cx| {
        this.show_search(true, window, cx);
        let epoch = this.model.read(cx).snapshot.epoch.clone();
        let found = json!({
            "epoch":epoch, "sequence":1, "sessionId":"one", "query":query, "totalMatches":1,
            "target":{
                "turnId":"turn", "position":{"itemId":"reply", "occurrence":0},
                "textRef":{"id":"reply", "revision":"1"}, "index":0
            }
        });
        let found = serde_json::from_value(found).unwrap();
        let search = this.search.clone().unwrap();
        search.update(cx, |search, cx| search.reveal_hit(&found, window, cx));
        this.sync_surface(window, cx);
        cx.notify();
    });
    // The mark waits for the next frame, which this window only has on request.
    let window = shown.window;
    let frame = window.update(&mut shown.cx, |_, window, cx| {
        window.simulate_next_frame(cx)
    });
    assert!(frame.unwrap() > 0);
    shown.settle();
}

/// Find opened in each theme, which ends open in the light one.
fn pictures_of_find(shown: &mut Shown, query: &str, name: &str) {
    for mode in ["dark", "light"] {
        shown.act(|this, window, cx| this.close_search(window, cx));
        shown.event(json!({
            "kind":"settingChanged", "setting":{"key":"appearance", "value":{"mode":mode}}
        }));
        find(shown, query);
        picture(shown, &format!("{name}-{mode}"));
    }
}

fn open_work(shown: &mut Shown) {
    on_tab(shown, |tab, _, _| {
        let fold = disclosure(tab.key, "turn");
        tab.expanded.insert(fold);
    });
}

fn patch(lines: usize) -> String {
    let old = lines / 2;
    let mut text = format!("@@ -1,3 +1,{} @@\n fn main() {{\n", old + 2);
    for at in 0..old {
        text += &format!("+    let value_{at} = {at};\n");
    }
    text += " }\n";
    text += &format!("@@ -900,{old} +900,1 @@\n");
    for at in 0..old {
        text += &format!("-    drop(value_{at});\n");
    }
    text + " }\n"
}

#[test]
fn a_long_patch_is_one_list_that_lays_out_what_is_in_sight() {
    let name = "desktop::conversation::work::drawn::a_long_patch_is_one_list_that_lays_out_what_is_in_sight";
    on_a_window(name, |shown| {
        for (name, lines) in [("short", 6), ("long", 400)] {
            let mut change = item("change", "fileChange", "");
            change["work"] = json!({
                "title":value("Edit", "title"), "output":value("", "output"),
                "status":"succeeded", "changeCount":1, "outputDroppedBytes":0
            });
            let reply = item("reply", "assistantMessage", "Done.");
            let turn = json!({"status":"completed", "finalAssistantMessage":reply});
            show(shown, turn, json!({}), vec![change, reply], Value::Null);
            on_tab(shown, |tab, _, _| {
                let history = tab.history.as_mut().unwrap();
                let change = history.items["turn"][0].clone();
                let first = Target::Files(HistoryWindow::First);
                let read = history.tool_request(&change, first).unwrap();
                let page = json!({
                    "epoch":history.control.epoch, "sequence":history.control.sequence, "sessionId":"one",
                    "parentId":"change", "collectionRevision":null, "beforeCursor":null,
                    "afterCursor":null, "hasOlder":false, "hasNewer":false, "entries":[{
                        "id":"file", "position":0, "path":value("src/main.rs", "path"),
                        "change":value("update", "kind"), "diff":value(&patch(lines), "diff")
                    }]
                });
                let page = tools::Loaded::Files(serde_json::from_value(page).unwrap());
                history.install_tool(&read, page).unwrap();
                let id = format!("patch-{}-change-file", tab.key);
                tab.conversation.details.insert(id, true);
                tab.conversation.runs.set("turn", 0..=9, Some(true));
            });
            diff::DRAWN.take();
            open_work(shown);
            pictures(shown, &format!("patch-{name}"));
            let rows = diff::DRAWN.take();
            let place = diff::SHOWN.with_borrow(|open| open.as_ref().unwrap().place());
            assert!(place.size.height <= px(336.), "{place:?}");
            if lines < 20 {
                // Both hunks, and the gap between them.
                assert_eq!(rows.len(), lines + 3, "{rows:?}");
                continue;
            }
            assert!(!rows.is_empty() && rows.len() < 120, "{}", rows.len());
            input(
                shown,
                PlatformInput::Scroll(ScrollEvent {
                    position: place.center(),
                    delta: ScrollDelta::Pixels(point(px(0.), px(-100_000.))),
                    ..Default::default()
                }),
            );
            pictures(shown, "patch-end");
            let rows = diff::DRAWN.take();
            assert!(rows.contains(&(lines + 2)), "{:?}", rows.last());
        }
    });
}

const EDITED: &str = "@@ -13,5 +13,4 @@
   applyColors(root, value[`${mode}Colors`] ?? colorTheme(value.colorTheme)[mode], value.contrast, mode)
-  if (value.providerColors) delete root.dataset.providerColors
-  else root.dataset.providerColors = 'off'
+  setOrClear(root, 'providerColors', value.providerColors ? undefined : 'off')
   // Translucent surfaces need an unpainted page behind them. Every surface reads it from the root.
@@ -21,1 +21,7 @@
\x20
+/** Absent means the default, so a stylesheet never has to name it. */
+function setOrClear(root: HTMLElement, name: string, value?: string) {
+  if (value === undefined) delete root.dataset[name]
+  else root.dataset[name] = value
+}
+
";

/// The Turn of the approved picture, folded and then open.
#[test]
fn edits_fold_into_the_run_and_open_to_their_own_lines() {
    let name =
        "desktop::conversation::work::drawn::edits_fold_into_the_run_and_open_to_their_own_lines";
    on_a_window(name, |shown| {
        let files = [
            (
                "root",
                "apps/desktop/src/app/appearance-root.ts",
                "update",
                EDITED,
            ),
            (
                "test",
                "apps/desktop/tests/appearance-root.test.ts",
                "add",
                "import {\n}\n",
            ),
            (
                "css",
                "apps/desktop/src/styles/main.css",
                "update",
                "@@ -4,1 +4,1 @@\n-a\n+b\n",
            ),
        ];
        let call = |id: &str, kind: &str, title: &str, position: u32, action: Value| {
            let mut call = item(id, kind, "");
            call["position"] = json!(position);
            call["work"] = json!({
                "title":value(title, &format!("title-{id}")), "output":value("", &format!("o-{id}")),
                "status":"succeeded", "outputDroppedBytes":0, "action":action,
                "changeCount":u32::from(kind == "fileChange"),
                "lines":(kind == "fileChange").then(|| match id {
                    "root" => json!({"additions":7, "deletions":2}),
                    "test" => json!({"additions":32, "deletions":0}),
                    _ => json!({"additions":2, "deletions":5}),
                })
            });
            call
        };
        let user = item(
            "user",
            "userMessage",
            "A default should not leave an attribute on the root element. Fix it and add a test.",
        );
        let read = json!({"kind":"read", "target":"appearance-root.ts", "path":files[0].1});
        let mut items = vec![user.clone(), call("read", "tool", "Read", 2, read)];
        for (at, (id, path, ..)) in files.iter().enumerate() {
            let action = json!({"kind":"edit", "target":path, "path":path});
            items.push(call(id, "fileChange", "Edit", 3 + at as u32, action));
        }
        let ran = json!({
            "kind":"command", "target":"pnpm check --quick", "exitCode":0, "durationMs":41000
        });
        items.push(call(
            "check",
            "commandExecution",
            "pnpm check --quick",
            6,
            ran,
        ));
        let mut reply = item(
            "reply",
            "assistantMessage",
            "Defaults no longer leave an attribute behind. One helper in `appearance-root.ts` now sets or clears each one, and a new test covers it.",
        );
        reply["position"] = json!(7);
        items.push(reply.clone());
        let turn = json!({
            "status":"completed", "userMessage":user, "finalAssistantMessage":reply,
            "changes":{"status":"measured", "fileCount":3, "additions":41, "deletions":7, "kind":"edited"}
        });
        show(shown, turn, json!({}), items, Value::Null);
        on_tab(shown, |tab, _, _| {
            let history = tab.history.as_mut().unwrap();
            for (id, path, kind, diff) in files {
                let change = history.items["turn"]
                    .iter()
                    .find(|i| i.id == id)
                    .unwrap()
                    .clone();
                let first = Target::Files(HistoryWindow::First);
                let read = history.tool_request(&change, first).unwrap();
                let page = json!({
                    "epoch":history.control.epoch, "sequence":history.control.sequence, "sessionId":"one",
                    "parentId":id, "collectionRevision":null, "beforeCursor":null,
                    "afterCursor":null, "hasOlder":false, "hasNewer":false, "entries":[{
                        "id":"file", "position":0, "path":value(path, "path"),
                        "change":value(kind, "kind"), "diff":value(diff, "diff")
                    }]
                });
                let page = tools::Loaded::Files(serde_json::from_value(page).unwrap());
                history.install_tool(&read, page).unwrap();
            }
        });
        open_work(shown);
        pictures(shown, "edits-folded");
        diff::DRAWN.take();
        on_tab(shown, |tab, _, _| {
            tab.conversation.runs.set("turn", 2..=6, Some(true));
            let id = format!("patch-{}-root-file", tab.key);
            tab.conversation.details.insert(id, true);
        });
        pictures(shown, "edits-open");
        // Both parts of the patch and the gap between them.
        assert_eq!(diff::DRAWN.take().len(), 13);
        // Find reads every row and a selection keeps the rows it spans.
        pictures_of_find(shown, "helper", "edits-found");
        shown.act(|this, window, cx| this.close_search(window, cx));
        let box_ = diff::SHOWN.with_borrow(|open| open.as_ref().unwrap().place());
        let (from, to) = (
            box_.origin + point(px(60.), px(90.)),
            box_.origin + point(px(400.), px(290.)),
        );
        input(
            shown,
            PlatformInput::MouseDown(MouseDownEvent {
                position: from,
                click_count: 1,
                ..Default::default()
            }),
        );
        input(
            shown,
            PlatformInput::MouseMove(MouseMoveEvent {
                position: to,
                pressed_button: Some(MouseButton::Left),
                ..Default::default()
            }),
        );
        input(
            shown,
            PlatformInput::MouseUp(MouseUpEvent {
                position: to,
                click_count: 1,
                ..Default::default()
            }),
        );
        pictures(shown, "edits-selected");
        let text = AnyWindowHandle::from(shown.window)
            .update(&mut shown.cx, |_, window, cx| {
                gpui_base::TextSelection::selected_text(window, cx)
            })
            .unwrap();
        // A line that wraps is copied as the one line that it is.
        assert!(
            text.contains("unpainted page behind them. Every surface reads it from the root.\n"),
            "{text}"
        );
    });
}

#[test]
fn a_reply_draws_its_tables_and_recordings() {
    let name = "desktop::conversation::work::drawn::a_reply_draws_its_tables_and_recordings";
    on_a_window(name, |shown| {
        let head = (0..12)
            .map(|at| format!(" Column {at} "))
            .collect::<Vec<_>>();
        let cells = (0..12)
            .map(|at| format!(" Value {at} "))
            .collect::<Vec<_>>();
        let text = format!(
            "The results:\n\n|{}|\n|{}|\n|{}|\n\n> | Small | Table |\n> | --- | --- |\n> | a | b |\n\n[clip](sounds/clip.wav)\n",
            head.join("|"),
            ["---"; 12].join("|"),
            cells.join("|")
        );
        let reply = item("reply", "assistantMessage", &text);
        let turn = json!({"status":"completed", "finalAssistantMessage":reply});
        show(shown, turn, json!({}), vec![reply], Value::Null);
        pictures(shown, "reply");
        // The pointer on the speaker opens its volume, and off it closes that.
        let speaker = point(px(673.), px(512.));
        for (at, place) in [speaker, point(px(673.), px(620.))].into_iter().enumerate() {
            let event = PlatformInput::MouseMove(MouseMoveEvent {
                position: place,
                ..Default::default()
            });
            input(shown, event);
            pictures(shown, &format!("reply-pointed-{at}"));
        }
        for event in [
            PlatformInput::MouseDown(MouseDownEvent {
                position: point(px(380.), px(195.)),
                click_count: 2,
                ..Default::default()
            }),
            PlatformInput::MouseUp(MouseUpEvent {
                position: point(px(380.), px(195.)),
                click_count: 2,
                ..Default::default()
            }),
        ] {
            input(shown, event);
        }
        pictures(shown, "reply-selected");
        shown.read(|_, cx| {
            let theme = gpui_component::Theme::global(cx);
            // Plain selectable text and every field take this color.
            assert_eq!(
                theme.colors.selection,
                Palette::current(cx).diff_selection()
            );
        });
        pictures_of_find(shown, "results", "reply-found");
        shown.act(|this, window, cx| this.close_search(window, cx));
        let renders = |shown: &mut Shown| {
            shown.read(|this, cx| {
                let tab = this.tabs[&this.state(cx).active].read(cx);
                tab.body.read(cx).renders
            })
        };
        // Find closes with a movement of its own.
        for _ in 0..6 {
            shown.settle();
        }
        let before = renders(shown);
        shown.settle();
        assert_eq!(renders(shown), before, "a settled reply asks for frames");
    });
}

#[test]
fn an_archive_reads_as_the_transcript_does() {
    let name = "desktop::conversation::work::drawn::an_archive_reads_as_the_transcript_does";
    on_a_window(name, |shown| {
        let user = item("user", "userMessage", "Run the checks.");
        let mut call = item("call", "commandExecution", "");
        call["work"] = json!({
            "title":value("pnpm check --quick", "title"), "output":value("All passed.", "out"),
            "status":"succeeded", "changeCount":0, "outputDroppedBytes":0
        });
        let text = format!("They **pass**.\n\n{}", "A line.\n\n".repeat(30));
        let reply = item("reply", "assistantMessage", &text);
        let turn = json!({
            "status":"completed", "userMessage":user, "finalAssistantMessage":reply,
            "changes":{
                "status":"measured", "fileCount":2, "additions":3, "deletions":1,
                "kind":"edited", "files":[{"path":"docs/report.pdf", "size":2048}]
            },
            "progress":{"tasks":{"explanation":null, "steps":[
                {"id":"1", "text":"Run the checks", "status":"completed"},
                {"id":"2", "text":"Report", "status":"pending"}
            ]}}
        });
        let summary = json!({"archive":{"archivedAtMs":5.0, "reason":"manual"}});
        show(shown, turn, summary, vec![user, call, reply], Value::Null);
        on_tab(shown, |tab, _, cx| {
            tab.services.model.update(cx, |model, _| {
                let mode = bytebite_code_contracts::PermissionLevel::ReadOnly.mode();
                let check = json!({
                    "providerInstance":"codex", "provider":"codex",
                    "capabilities":bytebite_code_contracts::ProviderCapabilities::default(),
                    "checkRequired":true, "checking":false, "availability":null,
                    "lastSuccessfulCatalog":null, "error":null, "workModeCatalog":{
                        "defaultModes":{"runtimeMode":mode.id, "interactionMode":"default"},
                        "runtimeModes":[mode], "supportsPlan":false
                    }
                });
                let check = serde_json::from_value(check).unwrap();
                model.snapshot.provider_checks.push(check);
            });
            tab.archive = Some(LocalArchiveEntry {
                details: serde_json::from_value(json!({
                    "sessionId":"one", "providerConversationReference":null, "title":"One",
                    "projectId":null, "projectName":null, "workspace":"/test",
                    "archivedAtMs":5.0, "reason":"manual"
                }))
                .unwrap(),
                epoch: tab.services.model.read(cx).snapshot.epoch.clone(),
                observed: 0,
            });
        });
        pictures(shown, "archive");
        open_work(shown);
        pictures(shown, "archive-open");
        // The reply is drawn as in the transcript, which notes its state.
        let (key, rows) = on_tab(shown, |tab, _, _| {
            let parts = tab.conversation.parts.borrow();
            let rows: Vec<_> = parts.states.keys().cloned().collect();
            (tab.key, rows)
        });
        assert!(rows.contains(&format!("item-{key}-reply")), "{rows:?}");
        on_tab(shown, |tab, _, _| tab.list.scroll_to_end());
        pictures(shown, "archive-end");
        on_tab(shown, |tab, _, _| {
            tab.list.set_follow_mode(FollowMode::Normal);
            tab.list.scroll_to(ListOffset::default());
        });
        // The marks beside an archive lead to its Turns.
        assert!(on_tab(shown, |tab, _, cx| {
            let history = tab.history.as_ref().unwrap();
            let target = navigator::Destination::of(history, &history.turns[0]);
            target.valid(tab, tab.generation, cx)
        }));
        // Find marks its match in an archive too.
        pictures_of_find(shown, "they", "archive-found");
        assert!(on_tab(shown, |tab, _, cx| tab.find_hit(cx).is_some()));
        shown.act(|this, window, cx| this.close_search(window, cx));
        // A menu or another surface does not parse the shown archive again.
        let documents = |tab: &mut Conversation, _: &mut Window, _: &mut ViewCx| {
            tab.conversation.shown.borrow().documents()
        };
        let before = on_tab(shown, documents);
        assert!(!before.is_empty());
        shown.act(|this, window, cx| this.sync_surface(window, cx));
        assert_eq!(on_tab(shown, documents), before);
        // Restored, it starts from none of them.
        let left = on_tab(shown, |tab, _, cx| {
            let submissions = tab.services.submissions.clone();
            tab.set_archive(None, &submissions, cx);
            tab.conversation.shown.borrow().documents()
        });
        assert!(left.is_empty());
    });
}
