//! What the reader points at in the whole window: a passage of a reply, the
//! files of a draft, and the glyphs that name all of it.
use super::notices::states::{item, picture, show, value};
use super::*;
use crate::desktop::test_window::{Shown, on_a_window};
// The gpui glob otherwise shadows the standard test attribute.
use ::core::prelude::v1::test;
use serde_json::{Value, json};

impl Shown {
    fn input(&mut self, event: PlatformInput) {
        // As the platform does it, which holds no view.
        AnyWindowHandle::from(self.window)
            .update(&mut self.cx, |_, window, cx| {
                window.dispatch_event(event, cx);
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    fn press(&mut self, position: Point<Pixels>, click_count: usize) {
        self.input(PlatformInput::MouseMove(MouseMoveEvent {
            position,
            ..Default::default()
        }));
        self.input(PlatformInput::MouseDown(MouseDownEvent {
            position,
            click_count,
            ..Default::default()
        }));
        self.input(PlatformInput::MouseUp(MouseUpEvent {
            position,
            click_count,
            ..Default::default()
        }));
        self.settle();
    }

    fn key(&mut self, key: &'static str) {
        let key = Keystroke::parse(key).unwrap();
        AnyWindowHandle::from(self.window)
            .update(&mut self.cx, |_, window, cx| {
                window.dispatch_keystroke(key.clone(), cx);
                // The release of Enter presses the focused control.
                window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: key }), cx);
            })
            .unwrap();
        self.settle();
    }

    fn tab<R>(&mut self, read: impl FnOnce(&Conversation, &App) -> R) -> R {
        self.read(|this, cx| read(this.tabs[&this.state(cx).active].read(cx), cx))
    }

    /// The selected words and the window area of the passage the balloon is beside.
    fn passage(&mut self) -> Option<(String, Bounds<Pixels>)> {
        self.tab(|tab, cx| {
            let (text, bounds) = tab.shown_passage(cx)?;
            Some((text.to_owned(), bounds))
        })
    }

    fn select_word(&mut self) -> (String, Bounds<Pixels>) {
        let view = self.tab(|tab, _| tab.list.viewport_bounds());
        // Down the reading column, where the lines of the reply are.
        for step in 4..40 {
            let at = point(
                view.center().x - px(300.),
                view.top() + px(8. * step as f32),
            );
            self.press(at, 1);
            self.press(at, 2);
            if let Some(passage) = self.passage() {
                return passage;
            }
        }
        picture(self, "no-passage");
        panic!("no word of the reply was under the pointer");
    }
}

#[test]
fn a_selected_passage_has_its_actions_beside_it() {
    let name = "desktop::conversation::pointed::a_selected_passage_has_its_actions_beside_it";
    on_a_window(name, |shown| {
        let text = "Several plain words stand in this line.\n\n".repeat(60);
        let reply = item("reply", "assistantMessage", &text);
        let turn = json!({"status":"completed", "finalAssistantMessage":reply});
        show(shown, turn, json!({}), vec![reply], Value::Null);
        shown.act(|this, _, cx| {
            let active = this.state(cx).active;
            this.tabs[&active].update(cx, |tab, cx| {
                tab.list.scroll_to(ListOffset::default());
                cx.notify();
            });
        });
        let (word, place) = shown.select_word();
        assert!(!word.contains(' ') && word.len() > 2, "{word:?}");
        assert!(
            place.size.height > px(10.) && place.size.width > px(10.),
            "{place:?}"
        );
        picture(shown, "passage");

        // It follows its passage, and goes with it.
        let wheel = |shown: &mut Shown, by: f32| {
            shown.input(PlatformInput::Scroll(ScrollEvent {
                position: place.origin,
                delta: ScrollDelta::Pixels(point(px(0.), px(by))),
                ..Default::default()
            }));
            shown.settle();
        };
        wheel(shown, -20.);
        let (_, moved) = shown.passage().expect("a small scroll closed the actions");
        assert!(
            (moved.top() - place.top() + px(20.)).abs() < px(1.),
            "{place:?} {moved:?}"
        );
        wheel(shown, -900.);
        assert!(
            shown.passage().is_none(),
            "the actions outlived their passage"
        );

        // Tab reaches them, Escape closes them and leaves the message alone.
        shown.act(|this, _, cx| {
            let active = this.state(cx).active;
            this.tabs[&active].update(cx, |tab, cx| {
                tab.list.scroll_to(ListOffset::default());
                cx.notify();
            });
        });
        shown.select_word();
        shown.key("escape");
        assert!(shown.passage().is_none());
        shown.select_word();
        shown.key("tab");
        shown.key("enter");
        assert!(
            shown.tab(|tab, _| tab.editing_passage()),
            "Ask in chat did not open"
        );
        picture(shown, "passage-comment");
        shown.key("escape");
        assert!(!shown.tab(|tab, _| tab.editing_passage()));

        // A press anywhere else closes them too.
        shown.select_word();
        let view = shown.tab(|tab, _| tab.list.viewport_bounds());
        shown.press(point(view.left() + px(4.), view.bottom() + px(4.)), 1);
        assert!(shown.passage().is_none());
    });
}

#[test]
fn a_draft_file_opens_its_preview_by_pointer_and_by_key() {
    let name =
        "desktop::conversation::pointed::a_draft_file_opens_its_preview_by_pointer_and_by_key";
    on_a_window(name, |shown| {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(240, 120, image::Rgba([200, 40, 40, 255]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        for (file, bytes, expected) in [
            ("Chart.png", png.into_inner(), "image"),
            ("Notes.txt", b"Some notes.".to_vec(), "text"),
        ] {
            shown.act(|this, _, cx| {
                let active = this.state(cx).active;
                this.tabs[&active].update(cx, |tab, cx| {
                    let session = tab.session.clone();
                    let mut ready = tab.workspace.prepare_files(session.as_deref());
                    ready.clipboard(file, bytes).unwrap();
                    tab.draft.attachment_ids.clear();
                    for meta in ready.adopt() {
                        let (id, meta) = edits::DraftFile::prepared(meta);
                        tab.draft_files.insert(id.clone(), meta);
                        tab.draft.attachment_ids.push(id);
                    }
                    tab.changed(cx);
                });
            });
            picture(shown, &format!("draft-{expected}"));
            let content = |shown: &mut Shown| {
                for _ in 0..20 {
                    let content = shown.read(|this, cx| this.attachment_content(cx));
                    if content.is_some_and(|content| content != "loading") {
                        return content;
                    }
                    shown.settle();
                }
                None
            };
            // Down the left of the composer, where the files are.
            for step in 0..30 {
                let at = point(px(355.), px(380. + 6. * step as f32));
                shown.press(at, 1);
                if shown.read(|this, cx| this.attachment_open(cx)) {
                    break;
                }
            }
            assert_eq!(content(shown), Some(expected), "a click on {file}");
            picture(shown, &format!("preview-{expected}"));
            shown.key("escape");
            assert!(!shown.read(|this, cx| this.attachment_open(cx)));
            // Closing returns to the tile, which Enter opens again.
            shown.key("enter");
            assert_eq!(content(shown), Some(expected), "Enter on {file}");
            shown.key("escape");
        }
    });
}

#[test]
fn the_desktop_draws_only_approved_glyphs() {
    // The asset source of a test stops at any other glyph.
    let name = "desktop::conversation::pointed::the_desktop_draws_only_approved_glyphs";
    on_a_window(name, |shown| {
        let call = |id: &str, kind: &str, action: Value, status: &str| {
            let mut call = item(id, kind, "{\"query\":\"open bugs\"}");
            call["work"] = json!({
                "title":value("linear.list_issues", "title"), "output":value("", "output"),
                "status":status, "changeCount":0, "outputDroppedBytes":0, "action":action
            });
            call
        };
        let action = |kind: &str| json!({"kind":kind, "target":"src/main.rs"});
        let reply = |id: &str| item(id, "assistantMessage", "Then this.");
        let mut items = Vec::new();
        for (index, kind) in [
            "command", "read", "list", "search", "edit", "create", "web", "mcp",
        ]
        .into_iter()
        .enumerate()
        {
            items.push(call(
                &format!("call-{index}"),
                "tool",
                action(kind),
                "succeeded",
            ));
            items.push(reply(&format!("reply-{index}")));
        }
        items.push(call("named", "mcpToolCall", Value::Null, "failed"));
        items.push(call("other", "tool", Value::Null, "succeeded"));
        items.push(reply("last"));
        let mut turn = json!({"status":"completed"});
        turn["progress"] = json!({"tasks":{"steps":[
            {"id":"1", "text":"One", "status":"completed"}, {"id":"2", "text":"Two", "status":"inProgress"},
            {"id":"3", "text":"Three", "status":"pending"}
        ]}});
        show(shown, turn, json!({}), items, Value::Null);
        shown.act(|this, _, cx| {
            let active = this.state(cx).active;
            this.tabs[&active].update(cx, |tab, cx| {
                // The work of a settled Turn is behind its line.
                let fold = disclosure(tab.key, "turn");
                tab.expanded.insert(fold);
                cx.notify();
            });
        });
        picture(shown, "glyphs-work");
        for (at, menu) in [
            Popover::Activity,
            Popover::Session("one".into()),
            Popover::Shortcuts,
        ]
        .into_iter()
        .enumerate()
        {
            let close = menu.clone();
            shown.act(move |this, window, cx| this.toggle(menu, window, cx));
            picture(shown, &format!("glyphs-menu-{at}"));
            shown.act(move |this, window, cx| this.toggle(close, window, cx));
        }
        for _ in 0..2 {
            shown.act(|this, window, cx| this.toggle_details(window, cx));
            picture(shown, "glyphs-details");
        }
        shown
            .window
            .update(&mut shown.cx, |_, window, cx| {
                window.dispatch_action(Box::new(crate::Search), cx)
            })
            .unwrap();
        shown.settle();
        assert!(shown.read(|this, _| this.search.is_some()));
        picture(shown, "glyphs-palette");
    });
}
