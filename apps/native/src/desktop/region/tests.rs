//! The whole window, drawn headless with real text and Metal. The engine is
//! an isolated store without a provider, and the events are made here.
// The glob would also import GPUI's own test attribute.
use super::super::*;
use core::prelude::v1::test;
use gpui::{HeadlessAppContext, WindowHandle};
use gpui_component::Root;
use serde_json::json;

const CHILD: &str = "BYTEBITE_CODE_REGION_TEST";
/// Work that has not begun keeps its clock at zero, whatever the time is.
const LATER: f64 = 4e12;
const FIRST: &str = "The first line of a reply.";

struct Shown {
    cx: HeadlessAppContext,
    window: WindowHandle<Root>,
    desktop: Entity<Desktop>,
    /// The streamed text of each item, and its revision.
    texts: HashMap<&'static str, (String, usize)>,
}

fn value(text: &str, revision: usize) -> serde_json::Value {
    json!({
        "preview":text, "complete":true, "byteLength":text.len().to_string(),
        "textRef":{"id":"field","revision":revision.to_string()}
    })
}

fn summary(id: &str, title: &str) -> serde_json::Value {
    json!({
        "id":id,"title":title,"workspace":"/test","provider":"codex","providerInstance":"codex",
        "createdAtMs":1,"lastActivityAtMs":1,"latestTurnStatus":"working",
        "latestModelSelection":{"provider":"codex","model":"test"},"pendingRequests":0
    })
}

fn turn(session: &str) -> serde_json::Value {
    let text = value("test", 1);
    json!({
        "id":"turn","sessionId":session,"position":1,
        "origin":"user","status":"working","startedAtMs":LATER,
        "modelProvider":text,"modelId":text,"runtimeMode":text,
        "itemCount":1,"requestCount":0,"noticeCount":0,"planCount":0,
        "hasUnfinishedContent":true,"hasUnfinishedMessageContent":true
    })
}

impl Shown {
    fn open() -> Self {
        let (host, messages) = Host::open_or_activate("test").unwrap().unwrap();
        // The host keeps panics in its own store.
        std::panic::set_hook(Box::new(|panic| eprintln!("{panic}")));
        let stream = host.connect().unwrap();
        let remote = Remote::new(&host);
        let layout = WindowLayout::load(&host.device_preferences());
        let text = gpui_platform_apple::AppleTextSystem::new();
        let mut cx = HeadlessAppContext::with_platform(
            Arc::new(text),
            Arc::new(crate::icons::DesktopIcons),
            gpui_platform::current_headless_renderer,
        );
        cx.allow_parking();
        cx.update(gpui_component::init);
        let mut desktop = None;
        let window = cx
            .open_window(size(px(1200.), px(800.)), |window, cx| {
                let view = cx.new(|cx| {
                    Desktop::new(Arc::new(host), messages, remote, stream, layout, window, cx)
                });
                desktop = Some(view.clone());
                cx.new(|cx| Desktop::root(view, window, cx))
            })
            .unwrap();
        let mut shown = Self {
            cx,
            window,
            desktop: desktop.unwrap(),
            texts: HashMap::from([("reply", (FIRST.into(), 1)), ("plan", (FIRST.into(), 1))]),
        };
        shown.settle();
        // Nothing moves on its own between two pictures.
        shown.event(json!({
            "kind":"settingChanged",
            "setting":{"key":"appearance","value":{"motion":"reduced","mode":"light"}}
        }));
        shown.event(json!({"kind":"sessionChanged","session":summary("one", "First Session")}));
        shown.act(|this, _, cx| {
            this.window_state
                .update(cx, |state, _| state.setup_pending = false)
        });
        shown.show_session("one");
        // The first look at a Session restores its saved panel.
        shown.act(|this, window, cx| {
            window.activate_window();
            this.sync_surface(window, cx);
        });
        shown
    }

    /// Turns the shown draft into a Session. The engine has no record of it.
    fn show_session(&mut self, id: &'static str) {
        self.act(|this, _, cx| {
            let snapshot = &this.model.read(cx).snapshot;
            let history = History::fixture(
                serde_json::from_value(json!({
                    "epoch":snapshot.epoch,"sequence":snapshot.sequence,"sessionId":id,
                    "summary":summary(id, "First Session"),
                    "latestTurn":turn(id),"runtimePresent":true,"pendingRequests":[]
                }))
                .unwrap(),
                serde_json::from_value(turn(id)).unwrap(),
                serde_json::from_value(json!({
                    "id":"reply","sessionId":id,"turnId":"turn","position":1,
                    "kind":"assistantMessage","completed":false,"createdAtMs":1,
                    "text":value(FIRST, 1)
                }))
                .unwrap(),
            );
            let active = this.state(cx).active;
            this.tabs[&active].update(cx, |tab, cx| {
                tab.session = Some(id.into());
                tab.list.reset(1);
                tab.list.set_follow_mode(FollowMode::Tail);
                tab.history = Some(history);
                cx.notify();
            });
            cx.notify();
        });
    }

    fn settle(&mut self) {
        for _ in 0..12 {
            self.cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(5));
            self.cx.advance_clock(Duration::from_millis(60));
        }
        self.cx.run_until_parked();
    }

    fn act(&mut self, act: impl FnOnce(&mut Desktop, &mut Window, &mut Cx)) {
        let desktop = self.desktop.clone();
        self.window
            .update(&mut self.cx, |_, window, cx| {
                desktop.update(cx, |this, cx| act(this, window, cx))
            })
            .unwrap();
        self.settle();
    }

    fn event(&mut self, update: serde_json::Value) {
        let update: EngineUpdate = serde_json::from_value(update).unwrap();
        self.act(|this, window, cx| {
            // The engine can send its first snapshot again, which is older
            // than the events of a test.
            let tab = this.tabs[&this.state(cx).active].read(cx);
            let read = tab.history.as_ref().map_or(0, |h| h.control.sequence);
            let sequence = this.model.read(cx).snapshot.sequence.max(read) + 1;
            this.apply(vec![EngineEvent { sequence, update }], window, cx);
        });
    }

    fn stream(&mut self, item: &'static str, fragment: &str) {
        let (text, revision) = self.texts.get_mut(item).unwrap();
        text.push_str(fragment);
        *revision += 1;
        let update = json!({
            "kind":"contentAppended","sessionId":"one","itemId":item,"field":"text",
            "previousRevision":(*revision - 1).to_string(),"value":value(text, *revision),
            "fragment":fragment,"trimStartBytes":0,"outputDroppedBytes":null
        });
        self.event(update);
    }

    fn finish_turn(&mut self) {
        let mut settled = turn("one");
        settled["status"] = json!("completed");
        settled["settledAtMs"] = json!(LATER);
        self.event(json!({"kind":"turnChanged","sessionId":"one","turn":settled}));
        let mut idle = summary("one", "Another title");
        idle["latestTurnStatus"] = json!("completed");
        self.event(json!({"kind":"sessionChanged","session":idle}));
    }

    fn point_at(&mut self, position: Point<Pixels>) {
        self.window
            .update(&mut self.cx, |_, window, cx| {
                window.dispatch_event(
                    PlatformInput::MouseMove(MouseMoveEvent {
                        position,
                        ..Default::default()
                    }),
                    cx,
                )
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    /// How often each region was drawn, and the transcript last.
    fn renders(&mut self) -> (Vec<(&'static str, u64)>, u64) {
        let desktop = self.desktop.clone();
        self.cx.update(|cx| {
            let this = desktop.read(cx);
            let rail = this.sidebar.read(cx);
            let tab = this.tabs[&this.state(cx).active].read(cx);
            (
                vec![
                    ("navigation bar", this.bar.read(cx).renders),
                    ("tab strip", this.strips[0].region.read(cx).renders),
                    ("status", this.status.read(cx).renders),
                    ("sidebar head", rail.head.read(cx).renders),
                    ("archive tray", rail.tray.read(cx).renders),
                    ("foot", tab.foot.read(cx).renders),
                    ("inspector", this.inspector.read(cx).renders),
                ],
                tab.body.read(cx).renders,
            )
        })
    }

    fn read<R>(&mut self, read: impl FnOnce(&Desktop, &App) -> R) -> R {
        let desktop = self.desktop.clone();
        self.cx.update(|cx| read(desktop.read(cx), cx))
    }

    /// Compares what the window kept with a frame that draws everything.
    fn matches_a_full_frame(&mut self, change: &str) {
        let window = self.window.into();
        let kept = self.cx.capture_screenshot(window).unwrap();
        self.window
            .update(&mut self.cx, |_, window, _| window.refresh())
            .unwrap();
        self.cx.run_until_parked();
        let full = self.cx.capture_screenshot(window).unwrap();
        if let Some(folder) = std::env::var_os("BYTEBITE_CODE_REGION_PICTURES") {
            let folder = std::path::PathBuf::from(folder);
            let _ = kept.save(folder.join(format!("{change}-kept.png")));
            let _ = full.save(folder.join(format!("{change}-full.png")));
        }
        if kept != full {
            let different: Vec<_> = kept
                .enumerate_pixels()
                .zip(full.pixels())
                .filter(|((_, _, a), b)| a != b)
                .map(|((x, y, _), _)| (x, y))
                .collect();
            let x = different.iter().map(|p| p.0);
            let y = different.iter().map(|p| p.1);
            panic!(
                "{change}: {} pixels are out of date in x {}..{} y {}..{}",
                different.len(),
                x.clone().min().unwrap(),
                x.max().unwrap(),
                y.clone().min().unwrap(),
                y.max().unwrap()
            );
        }
    }
}

/// The host takes its store and its provider from the environment, and trusts
/// only a peer beside its own executable.
fn in_child(name: &str) {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let exe = bin.join("native");
    let this = std::env::current_exe().unwrap();
    std::fs::hard_link(&this, &exe)
        .or_else(|_| std::fs::copy(&this, &exe).map(drop))
        .unwrap();
    let peer = bin.join("bytebite-code-scripted-codex");
    std::fs::File::create_new(&peer).unwrap();
    let output = std::process::Command::new(exe)
        .args(["--exact", "--nocapture", "--test-threads=1", name])
        .env(CHILD, "1")
        .env("BYTEBITE_CODE_DATA_DIR", root.path().join("store"))
        .env("BYTEBITE_CODE_CODEX_EXECUTABLE", peer)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{text}");
    assert!(text.contains("1 passed"), "{text}");
}

fn child(run: impl FnOnce(&mut Shown)) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let _guard = runtime.enter();
    run(&mut Shown::open());
}

#[test]
fn streamed_text_draws_only_the_transcript() {
    if std::env::var_os(CHILD).is_none() {
        return in_child("desktop::region::tests::streamed_text_draws_only_the_transcript");
    }
    child(|shown| {
        shown.act(|this, window, cx| {
            this.show_inspector = true;
            this.sync_surface(window, cx);
        });
        // A plan is drawn by its row, and a reply draws itself.
        shown.event(json!({"kind":"itemChanged","sessionId":"one","item":{
            "id":"plan","sessionId":"one","turnId":"turn","position":2,
            "kind":"plan","completed":false,"createdAtMs":1,"text":value(FIRST, 1)
        }}));
        shown.stream("reply", " It goes on.");
        // The caret stands still after a while.
        for _ in 0..10 {
            shown.settle();
        }
        let frames = shown.read(|this, _| this.render_count);
        let (before, transcript) = shown.renders();
        assert!(before.iter().all(|(_, renders)| *renders > 0), "{before:?}");
        for step in 0..30 {
            let item = if step % 3 == 0 { "plan" } else { "reply" };
            shown.stream(item, " And one more sentence that wraps the line.");
        }
        let (after, streamed) = shown.renders();
        assert_eq!(before, after);
        assert!(streamed >= transcript + 30, "{streamed} after {transcript}");
        assert!(shown.read(|this, _| this.render_count) >= frames + 30);
        shown.matches_a_full_frame("streamed text");
    });
}

#[test]
fn scrolling_up_during_a_reply_keeps_the_text_under_the_pointer() {
    if std::env::var_os(CHILD).is_none() {
        return in_child(
            "desktop::region::tests::scrolling_up_during_a_reply_keeps_the_text_under_the_pointer",
        );
    }
    child(|shown| {
        let list = shown.read(|this, cx| this.tabs[&this.state(cx).active].read(cx).list.clone());
        let lines: String = (0..48)
            .map(|i| format!("\n\nLine {i} of the reply."))
            .collect();
        shown.stream("reply", &lines);
        shown.act(|this, _, cx| {
            let active = this.state(cx).active;
            this.tabs[&active].update(cx, |tab, cx| {
                tab.history.as_mut().unwrap().before = Some(crate::history::Boundary::Latest);
                tab.changed(cx);
            });
        });
        let position = list.viewport_bounds().center();
        shown.point_at(position);
        let mut top = list.bounds_for_item(0).unwrap().top();
        assert!(list.is_following_tail() && top < list.viewport_bounds().top() - px(400.));
        for (step, deltas) in [[0.5, 0.], [28., -2.], [89., 60.], [17., -4.]]
            .into_iter()
            .enumerate()
        {
            AnyWindowHandle::from(shown.window)
                .update(&mut shown.cx, |_, window, cx| {
                    for delta in deltas {
                        if delta != 0. {
                            window.dispatch_event(
                                PlatformInput::Scroll(ScrollEvent {
                                    position,
                                    delta: ScrollDelta::Pixels(point(px(0.), px(delta))),
                                    ..Default::default()
                                }),
                                cx,
                            );
                            top += px(delta);
                        }
                    }
                    window.draw(cx).clear(cx);
                })
                .unwrap();
            assert!(!list.is_following_tail(), "reattached at step {step}");
            shown.stream("reply", "\n\nNew material arrives while reading.");
            assert_eq!(
                list.bounds_for_item(0).unwrap().top(),
                top,
                "jumped at step {step}"
            );
            assert!(!list.is_following_tail());
            shown.read(|this, cx| {
                let tab = this.tabs[&this.state(cx).active].read(cx);
                assert!(
                    tab.paging.is_none() && tab.conversation.older_failed.is_none(),
                    "requested earlier history several screens from the top"
                );
            });
        }
        shown.matches_a_full_frame("reading a streaming reply");
    });
}

#[test]
fn a_page_above_the_reader_does_not_leave_a_phantom_heading() {
    if std::env::var_os(CHILD).is_none() {
        return in_child(
            "desktop::region::tests::a_page_above_the_reader_does_not_leave_a_phantom_heading",
        );
    }
    child(|shown| {
        shown.stream("reply", &"\n\nA line of the live reply.".repeat(45));
        let list = shown.read(|this, cx| this.tabs[&this.state(cx).active].read(cx).list.clone());
        let prepend = |h: &mut History, position: u32| {
            h.before = Some(crate::history::Boundary::Latest);
            let mut prior = h.turns[0].clone();
            prior.id = format!("prior-{position}");
            prior.position = position;
            prior.status = TurnStatus::Completed;
            prior.user_message = Some(
                serde_json::from_value(json!({
                    "id":format!("message-{position}"),"sessionId":"one","turnId":prior.id,
                    "position":1,"kind":"userMessage","completed":true,"createdAtMs":1,
                    "text":value("The previous question.", 1)
                }))
                .unwrap(),
            );
            h.try_prepend(h.older_fixture(prior), h.turns.len())
                .unwrap();
        };
        shown.act(|this, _, cx| {
            this.tabs[&this.state(cx).active].update(cx, |tab, cx| {
                tab.update_history(|h| {
                    h.turns[0].position = 2;
                    h.control.latest_turn.as_mut().unwrap().position = 2;
                    prepend(h, 1);
                    h.before = Some(crate::history::Boundary::Latest);
                });
                tab.list.scroll_to(ListOffset {
                    item_ix: 1,
                    offset_in_item: px(8.),
                });
                tab.changed(cx);
            });
        });
        // The first question has been measured just above the viewport.
        // Move its heading back another page, then wheel across the boundary.
        let top = list.bounds_for_item(1).unwrap().top();
        shown.act(|this, _, cx| {
            this.tabs[&this.state(cx).active].update(cx, |tab, cx| {
                tab.update_history(|h| prepend(h, 0));
                tab.changed(cx);
            });
        });
        assert_eq!(list.bounds_for_item(2).unwrap().top(), top);
        let position = list.viewport_bounds().center();
        shown.point_at(position);
        AnyWindowHandle::from(shown.window)
            .update(&mut shown.cx, |_, window, cx| {
                window.dispatch_event(
                    PlatformInput::Scroll(ScrollEvent {
                        position,
                        delta: ScrollDelta::Pixels(point(px(0.), px(24.))),
                        ..Default::default()
                    }),
                    cx,
                );
                window.draw(cx).clear(cx);
            })
            .unwrap();
        assert_eq!(list.bounds_for_item(2).unwrap().top(), top + px(24.));
        assert!(!list.is_following_tail());
    });
}

#[test]
fn paging_preserves_the_visible_lines_of_a_growing_reply() {
    if std::env::var_os(CHILD).is_none() {
        return in_child(
            "desktop::region::tests::paging_preserves_the_visible_lines_of_a_growing_reply",
        );
    }
    child(|shown| {
        let lines: String = (0..48)
            .map(|i| format!("\n\nLine {i} of the live reply."))
            .collect();
        shown.stream("reply", &lines);
        let list = shown.read(|this, cx| this.tabs[&this.state(cx).active].read(cx).list.clone());
        shown.act(|this, _, cx| {
            let active = this.state(cx).active;
            this.tabs[&active].update(cx, |tab, cx| {
                let h = tab.history.as_mut().unwrap();
                h.before = Some(crate::history::Boundary::Latest);
                h.limited = true;
                tab.list.scroll_to(ListOffset {
                    item_ix: 0,
                    offset_in_item: px(18.),
                });
                tab.changed(cx);
            });
        });
        shown.stream("reply", "\n\nNew words before the earlier page arrives.");
        assert!(!list.is_following_tail());
        let view = list.viewport_bounds();
        let before = shown.cx.capture_screenshot(shown.window.into()).unwrap();
        shown.act(|this, _, cx| {
            let active = this.state(cx).active;
            this.tabs[&active].update(cx, |tab, cx| {
                tab.update_history(|h| {
                    let mut old = h.turns[0].clone();
                    old.id = "older".into();
                    old.position = 0;
                    old.started_at_ms -= 86_400_000.;
                    old.status = TurnStatus::Completed;
                    let page = h.older_fixture(old);
                    assert_eq!(h.try_prepend(page, 1).unwrap(), 1);
                });
                tab.changed(cx);
            });
        });
        shown.stream("reply", "\n\nThe reply keeps growing.");
        let after = shown.cx.capture_screenshot(shown.window.into()).unwrap();
        // Compare the text, away from the controls and the changing heading.
        let scale = before.width() as f32 / 1200.;
        let pixel = |p: Pixels| (f32::from(p) * scale).round() as u32;
        let x = pixel(view.left() + px(48.))..pixel(view.right() - px(48.));
        let y = pixel(view.center().y)..pixel(view.bottom() - px(64.));
        let background = before.get_pixel(x.start, y.start);
        let mut ink = 0;
        for row in y {
            for column in x.clone() {
                let color = before.get_pixel(column, row);
                ink += usize::from(color != background);
                assert_eq!(
                    color,
                    after.get_pixel(column, row),
                    "moved at {column}, {row}"
                );
            }
        }
        assert!(ink > 100);
        assert!(!list.is_following_tail());
    });
}

#[test]
fn a_returning_heading_preserves_the_message_after_reading_another_page() {
    if std::env::var_os(CHILD).is_none() {
        return in_child(
            "desktop::region::tests::a_returning_heading_preserves_the_message_after_reading_another_page",
        );
    }
    child(|shown| {
        shown.stream("reply", &"\n\nA visible line in the live reply.".repeat(50));
        let list = shown.read(|this, cx| this.tabs[&this.state(cx).active].read(cx).list.clone());
        shown.act(|this, _, cx| {
            let active = this.state(cx).active;
            this.tabs[&active].update(cx, |tab, cx| {
                tab.history.as_mut().unwrap().before = Some(crate::history::Boundary::Latest);
                tab.list.scroll_to(ListOffset {
                    item_ix: 0,
                    offset_in_item: px(180.),
                });
                tab.changed(cx);
            });
        });
        // The previous page arrives after the reader has left the heading.
        shown.act(|this, _, cx| {
            let active = this.state(cx).active;
            this.tabs[&active].update(cx, |tab, cx| {
                tab.list.set_follow_mode(FollowMode::Tail);
                tab.update_history(|h| {
                    let mut old = h.turns[0].clone();
                    old.id = "older".into();
                    old.position = 0;
                    old.status = TurnStatus::Completed;
                    h.try_prepend(h.older_fixture(old), 1).unwrap();
                });
                tab.changed(cx);
            });
        });
        shown.act(|this, _, cx| {
            let active = this.state(cx).active;
            this.tabs[&active].update(cx, |tab, cx| {
                tab.list.scroll_to(ListOffset {
                    item_ix: 1,
                    offset_in_item: px(108.),
                });
                tab.changed(cx);
            });
        });
        assert_eq!(list.logical_scroll_top().item_ix, 1);
        let before = shown.cx.capture_screenshot(shown.window.into()).unwrap();
        shown.act(|this, _, cx| {
            let active = this.state(cx).active;
            this.tabs[&active].update(cx, |tab, cx| {
                tab.update_history(|h| {
                    h.release_older(1, h.weight());
                });
                tab.changed(cx);
            });
        });
        assert_eq!(list.logical_scroll_top().item_ix, 0);
        let after = shown.cx.capture_screenshot(shown.window.into()).unwrap();
        let view = list.viewport_bounds();
        let scale = before.width() as f32 / 1200.;
        let pixel = |p: Pixels| (f32::from(p) * scale).round() as u32;
        let x = pixel(view.left() + px(48.))..pixel(view.right() - px(48.));
        for row in pixel(view.top() + px(60.))..pixel(view.center().y) {
            for column in x.clone() {
                assert_eq!(
                    before.get_pixel(column, row),
                    after.get_pixel(column, row),
                    "moved at {column}, {row}"
                );
            }
        }
    });
}

#[test]
fn a_soft_wrap_keeps_the_input_method_at_the_clicked_line_end() {
    if std::env::var_os(CHILD).is_none() {
        return in_child(
            "desktop::region::tests::a_soft_wrap_keeps_the_input_method_at_the_clicked_line_end",
        );
    }
    child(|shown| {
        let field = shown.read(|this, cx| this.tabs[&this.state(cx).active].read(cx).input.clone());
        shown.act(|_, window, cx| {
            field.update(cx, |input, cx| {
                input.replace_all(
                    "İstanbul 🦀 ve İzmir, iki güzel şehir. ".repeat(6),
                    window,
                    cx,
                );
                input.focus(window, cx);
            });
        });
        let position = shown.read(|_, cx| {
            let editor = field.read(cx);
            let text = editor.text_bounds().unwrap();
            let line = editor.line_height().unwrap();
            assert!(text.size.height >= line * 2.);
            point(text.right() - px(6.), text.top() + line / 2.)
        });
        shown.point_at(position);
        AnyWindowHandle::from(shown.window)
            .update(&mut shown.cx, |_, window, cx| {
                window.dispatch_event(
                    PlatformInput::MouseDown(MouseDownEvent {
                        position,
                        click_count: 1,
                        ..Default::default()
                    }),
                    cx,
                );
                window.dispatch_event(
                    PlatformInput::MouseUp(MouseUpEvent {
                        position,
                        click_count: 1,
                        ..Default::default()
                    }),
                    cx,
                );
            })
            .unwrap();
        shown.settle();
        shown.act(|_, window, cx| {
            field.update(cx, |input, cx| {
                let bounds = input.text_bounds().unwrap();
                let value = input.text().to_string();
                let cursor = input.cursor();
                assert!(cursor > 0 && cursor < value.len());
                let utf16 = value[..cursor].encode_utf16().count();
                let candidate = input
                    .bounds_for_range(utf16..utf16, bounds, window, cx)
                    .unwrap();
                assert!(candidate.top() <= position.y && position.y < candidate.bottom());
                assert!(candidate.left() > bounds.center().x);
            });
        });
    });
}

#[test]
fn the_composer_outline_follows_focus_in_the_first_frame() {
    if std::env::var_os(CHILD).is_none() {
        return in_child(
            "desktop::region::tests::the_composer_outline_follows_focus_in_the_first_frame",
        );
    }
    child(|shown| {
        let field = shown.read(|this, cx| this.tabs[&this.state(cx).active].read(cx).input.clone());
        shown.act(|_, window, cx| window.blur(cx));
        for focused in [true, false] {
            AnyWindowHandle::from(shown.window)
                .update(&mut shown.cx, |_, window, cx| {
                    if focused {
                        window.focus(&field.focus_handle(cx), cx);
                    } else {
                        window.blur(cx);
                    }
                    window.draw(cx).clear(cx);
                    let center = field
                        .read(cx)
                        .text_bounds()
                        .unwrap()
                        .center()
                        .scale(window.scale_factor());
                    let ring = Palette::current(cx).ring.opacity(0.7);
                    let outlined = window.painted_quads().iter().any(|q| {
                        q.bounds.contains(&center)
                            && q.border_color == ring
                            && q.border_widths.top > px(0.).scale(window.scale_factor())
                    });
                    assert_eq!(outlined, focused, "the first frame after focus changed");
                })
                .unwrap();
            shown.cx.run_until_parked();
        }
    });
}

#[test]
fn conversation_width_refits_the_reply_and_composer_then_rests() {
    if std::env::var_os(CHILD).is_none() {
        return in_child(
            "desktop::region::tests::conversation_width_refits_the_reply_and_composer_then_rests",
        );
    }
    child(|shown| {
        shown.stream(
            "reply",
            &"A long sentence to wrap in this pane. ".repeat(80),
        );
        shown.finish_turn();
        let measure = |shown: &mut Shown| {
            shown.read(|this, cx| {
                let tab = this.tabs[&this.state(cx).active].read(cx);
                assert!(tab.list.is_following_tail());
                (
                    tab.input.read(cx).text_bounds().unwrap().size.width,
                    tab.list.bounds_for_item(0).unwrap().size.height,
                )
            })
        };
        let width = |name: &str| {
            json!({
                "kind":"settingChanged","setting":{"key":"appearance","value":{
                    "mode":"light", "motion":"reduced", "conversationWidth":name
                }}
            })
        };
        let initial = measure(shown);
        shown.event(width("narrow"));
        let narrow = measure(shown);
        shown.event(width("wide"));
        let wide = measure(shown);
        assert!(
            narrow.0 < initial.0 && initial.0 < wide.0,
            "{narrow:?} {initial:?} {wide:?}"
        );
        assert!(
            narrow.1 > initial.1 && initial.1 > wide.1,
            "{narrow:?} {initial:?} {wide:?}"
        );
        shown.matches_a_full_frame("wider transcript");
        shown.act(|this, _, cx| {
            this.window_state
                .update(cx, |state, _| state.sidebar_width = 500.);
            App::notify(cx, this.frame.entity_id());
        });
        shown.matches_a_full_frame("sidebar resized");
        let fitted = measure(shown);
        assert!(
            fitted.0 < initial.0 && fitted.1 > initial.1,
            "{fitted:?} {initial:?} {wide:?}"
        );
        shown.event(width("default"));
        assert_eq!(measure(shown), fitted);
        shown.matches_a_full_frame("pane narrower than both limits");
        shown.settle();
        let before = shown.renders();
        shown.settle();
        assert_eq!(before, shown.renders());
    });
}

#[test]
fn reduced_motion_stops_a_focused_caret_and_full_restores_it() {
    if std::env::var_os(CHILD).is_none() {
        return in_child(
            "desktop::region::tests::reduced_motion_stops_a_focused_caret_and_full_restores_it",
        );
    }
    child(|shown| {
        shown.finish_turn();
        let motion = |value: &str| {
            json!({
                "kind":"settingChanged", "setting":{"key":"appearance","value":{"motion":value}}
            })
        };
        shown.event(motion("full"));
        shown.act(|this, window, cx| {
            let input = this.tabs[&this.state(cx).active].read(cx).input.clone();
            window.blur(cx);
            input.update(cx, |input, cx| input.focus(window, cx));
        });
        shown.event(motion("reduced"));
        shown.settle();
        let before = shown.read(|this, _| this.render_count);
        shown.settle();
        shown.settle();
        assert_eq!(shown.read(|this, _| this.render_count), before);
        shown.event(motion("full"));
        let (before, body) = shown.renders();
        shown.settle();
        shown.settle();
        let (after, next) = shown.renders();
        assert_eq!(changed(&before, &after), ["foot"]);
        assert_eq!(body, next);
    });
}

#[test]
fn a_caret_and_a_hover_draw_only_their_own_region() {
    if std::env::var_os(CHILD).is_none() {
        return in_child("desktop::region::tests::a_caret_and_a_hover_draw_only_their_own_region");
    }
    child(|shown| {
        // Running work has a clock in the transcript.
        shown.finish_turn();
        shown.event(json!({
            "kind":"settingChanged","setting":{"key":"appearance","value":{"motion":"full","mode":"light"}}
        }));
        for _ in 0..10 {
            shown.settle();
        }
        shown.act(|this, window, cx| {
            let field = this.tabs[&this.state(cx).active].read(cx).input.clone();
            window.blur(cx);
            field.update(cx, |field, cx| field.focus(window, cx));
        });
        let (before, transcript) = shown.renders();
        shown.settle();
        shown.settle();
        let (after, streamed) = shown.renders();
        assert_eq!(changed(&before, &after), ["foot"]);
        assert_eq!(transcript, streamed);
        for _ in 0..10 {
            shown.settle();
        }

        for (at, region) in [
            (point(px(230.), px(18.)), "navigation bar"),
            (point(px(530.), px(18.)), "tab strip"),
            (point(px(14.), px(782.)), "status"),
            (point(px(60.), px(92.)), "sidebar head"),
            (point(px(60.), px(732.)), "archive tray"),
        ] {
            shown.point_at(point(px(700.), px(300.)));
            // The frame after a change draws a fitted region once more.
            shown.act(|this, _, cx| App::notify(cx, this.frame.entity_id()));
            let (before, transcript) = shown.renders();
            shown.point_at(at);
            let (after, drawn) = shown.renders();
            assert_eq!(changed(&before, &after), [region]);
            assert_eq!(transcript, drawn, "{region}");
            shown.matches_a_full_frame(region);
        }
    });
}

fn changed(before: &[(&'static str, u64)], after: &[(&'static str, u64)]) -> Vec<&'static str> {
    let pairs = before.iter().zip(after);
    pairs
        .filter(|(before, after)| before != after)
        .map(|(before, _)| before.0)
        .collect()
}

#[test]
fn a_covered_strip_does_not_wake_the_window() {
    if std::env::var_os(CHILD).is_none() {
        return in_child("desktop::region::tests::a_covered_strip_does_not_wake_the_window");
    }
    child(|shown| {
        // Its mark ends 30 seconds after the work, which is soon.
        let mut done = summary("one", "First Session");
        done["latestTurnStatus"] = json!("completed");
        let ends = chrono::Utc::now().timestamp_millis() + 4_000;
        done["lastActivityAtMs"] = json!(ends - 30_000);
        shown.event(json!({"kind":"sessionChanged","session":done}));
        assert_eq!(shown.read(|this, _| this.strips[0].deadline()), ends);
        shown.act(|this, _, cx| {
            this.window_state
                .update(cx, |state, _| state.library = true);
            cx.notify();
        });
        let left = ends - chrono::Utc::now().timestamp_millis();
        std::thread::sleep(Duration::from_millis(left.max(0) as u64 + 50));
        for _ in 0..10 {
            shown.settle();
        }
        let frames = shown.read(|this, _| this.render_count);
        shown.settle();
        shown.settle();
        assert_eq!(shown.read(|this, _| this.render_count), frames);
    });
}

#[test]
fn a_remote_tab_follows_the_title_of_its_session() {
    if std::env::var_os(CHILD).is_none() {
        return in_child("desktop::region::tests::a_remote_tab_follows_the_title_of_its_session");
    }
    child(|shown| {
        let overview = |title: &str| {
            serde_json::from_value(json!({
                "epoch":"other","sequence":1,"projects":[],"sessions":[summary("far", title)],
                "providerUpdates":{"checksEnabled":false,"entries":[]}
            }))
            .unwrap()
        };
        let peer = granted_peer();
        let first = overview("Before");
        shown.act(|this, window, cx| {
            // The page of a driver build looks for it.
            cx.set_global(crate::peer::ArchiveProbe(|_, _| None));
            let key = this.next_tab;
            let mut next = this.state(cx).layout.clone();
            assert!(next.open(this.state(cx).focused_tab(), key, false));
            this.next_tab += 1;
            this.window_state.update(cx, |state, _| state.layout = next);
            let input = readers::ReaderInput::Parked(Retained::default());
            let label = "Other".into();
            assert!(
                this.mount_reader(key, peer, label, input, window, cx, |view| {
                    view.driver_overview(first)
                })
            );
            this.reader_focused(key, window, cx);
        });
        shown.matches_a_full_frame("remote tab");
        let next = overview("After a longer while");
        shown.act(|this, _, cx| {
            let key = this.state(cx).remote.unwrap();
            assert_eq!(
                {
                    let face = this.reader_face(key, cx).unwrap();
                    (face.computer, face.title)
                },
                ("Other".to_owned(), "Before".to_owned())
            );
            this.reader_for(key)
                .unwrap()
                .clone()
                .update(cx, |view, cx| {
                    view.driver_overview(next);
                    cx.notify();
                });
        });
        shown.matches_a_full_frame("remote title");
    });
}

#[test]
fn a_session_is_renamed_in_its_row() {
    if std::env::var_os(CHILD).is_none() {
        return in_child("desktop::region::tests::a_session_is_renamed_in_its_row");
    }
    child(|shown| {
        for index in 0..60 {
            let row = summary(&format!("s{index}"), &format!("Session {index}"));
            shown.event(json!({"kind":"sessionChanged","session":row}));
        }
        let rename = |shown: &mut Shown, id: &'static str| {
            shown.act(|this, window, cx| {
                this.window_state.update(cx, |state, _| {
                    state.popover = Some(Popover::Session(id.into()))
                });
                this.sidebar.update(cx, |sidebar, cx| {
                    sidebar.rename_session_input(id, window, cx);
                });
            });
        };
        let place = |shown: &mut Shown, id: &str| {
            shown.read(|this, cx| {
                let sidebar = this.sidebar.read(cx);
                let row = (sidebar.sidebar_rows.iter()).position(
                    |row| matches!(row, sidebar::Row::Session { session, .. } if session == id),
                );
                let list = &sidebar.sidebar_list;
                let row = list.bounds_for_item(row.unwrap())?;
                Some(list.viewport_bounds().intersects(&row))
            })
        };
        // The chosen row can be far down in the list.
        let far = (["s0", "s59"].into_iter())
            .find(|id| place(shown, id) != Some(true))
            .unwrap();
        rename(shown, far);
        shown.settle();
        assert_eq!(place(shown, far), Some(true));

        // A title from the provider does not hold the typed one back.
        let changed = summary(far, "Generated title");
        shown.event(json!({"kind":"sessionChanged","session":changed}));
        shown.act(|this, _, cx| {
            this.sidebar.update(cx, |v, cx| v.save_session_title(cx));
        });
        assert!(shown.read(|this, cx| this.state(cx).popover.is_none()));
        assert_eq!(
            shown.read(|this, cx| this.notices.read(cx).text.clone()),
            None
        );

        // The list that a hover shows holds the field as well.
        shown.act(|this, _, cx| {
            this.window_state.update(cx, |state, _| {
                state.sidebar = false;
                state.peek = sidebar::Peek::Open;
            });
        });
        rename(shown, "one");
        assert!(shown.read(|this, cx| this.sidebar.read(cx).renames_in_row(cx)));
    });
}

fn granted_peer() -> crate::remote::Peer {
    let status = crate::remote::Status {
        host: serde_json::from_value(json!({
            "mode":"off","grants":[],"connected":[],"devices":[],"pending":[],
            "activity":[],"pendingRevocations":0
        }))
        .unwrap(),
        client: serde_json::from_value(json!({
            "available":true,"clientId":"here",
            "connections":[{"hostId":"there","grantId":"grant","connected":true,
                "ended":false,"cursor":""}],
            "snapshot":{
                "accountId":"account","username":"user","language":"en","theme":"system",
                "version":1,"leaseUntilMs":1,"pending":[],
                "devices":[{"endpointId":"there","role":"host","label":"Other","online":true,
                    "suspended":false,"lastSeenMs":0},{"endpointId":"here","role":"client",
                    "label":"Here","online":true,"suspended":false,"lastSeenMs":0}],
                "bindings":[{"hostId":"there","clientId":"here","requestId":"grant",
                    "active":true,"scopes":["read"]}]
            }
        }))
        .unwrap(),
    };
    status.devices().pop().unwrap().peer.unwrap()
}

#[test]
fn a_kept_frame_equals_a_full_one() {
    if std::env::var_os(CHILD).is_none() {
        return in_child("desktop::region::tests::a_kept_frame_equals_a_full_one");
    }
    child(|shown| {
        shown.matches_a_full_frame("opened");
        shown.stream("reply", "\n\nA second paragraph.");
        shown.matches_a_full_frame("streamed text");
        shown.event(json!({"kind":"sessionChanged","session":summary("one", "Another title")}));
        shown.matches_a_full_frame("title");
        shown.event(json!({"kind":"sessionChanged","session":summary("two", "Second Session")}));
        shown.matches_a_full_frame("new row");
        let mut queued = summary("one", "Another title");
        queued["queue"] = json!({"entries":[{
            "id":"q","text":"A queued message","createdAtMs":1,
            "runtimeMode":"approvalRequired",
            "modelSelection":{"provider":"codex","model":"test"}
        }],"paused":true,"pauseReason":null});
        shown.event(json!({"kind":"sessionChanged","session":queued}));
        shown.matches_a_full_frame("queue");
        shown.act(|this, window, cx| {
            let input = this.tabs[&this.state(cx).active].read(cx).input.clone();
            input.update(cx, |input, cx| {
                input.set_value("One\nTwo\nThree\nFour\nFive", window, cx)
            });
        });
        shown.matches_a_full_frame("typed lines");
        shown.act(|this, window, cx| {
            let input = this.tabs[&this.state(cx).active].read(cx).input.clone();
            input.update(cx, |input, cx| input.set_value("", window, cx));
        });
        shown.matches_a_full_frame("cleared lines");
        for (name, which) in [
            ("usage", Popover::Usage),
            ("awake", Popover::Awake),
            ("shortcuts", Popover::Shortcuts),
        ] {
            shown.act(|this, window, cx| this.toggle(which, window, cx));
            shown.matches_a_full_frame(name);
        }
        shown.act(|this, window, cx| {
            let active = this.state(cx).active;
            this.toggle(Popover::Model(active), window, cx);
        });
        shown.matches_a_full_frame("models");
        shown.act(|this, window, cx| this.dismiss_menu(window, cx));
        shown.matches_a_full_frame("menu closed");
        shown.act(|this, _, cx| {
            let active = this.state(cx).active;
            this.escape = Some(chrome::StopConfirmation::arm(active, "turn".into(), cx));
            cx.notify();
        });
        shown.matches_a_full_frame("armed Stop");
        shown.act(|this, _, cx| {
            this.escape = None;
            cx.notify();
        });
        shown.event(json!({"kind":"requestChanged","sessionId":"one","request":{
            "id":"request","turnId":"turn","providerReference":"provider",
            "title":"Approve","subject":"operation","isCommand":false,"reason":"","scope":"",
            "details":"","options":[{"id":"yes","label":"Allow","detail":""}],
            "status":"pending","responseSubmitted":false,"uncertain":false
        },"history":{
            "id":"request","turnId":"turn","itemId":null,"position":1,"status":"pending",
            "isQuestion":false,"hasSelectedOption":false,"responseSubmitted":false,
            "uncertain":false,"title":value("Approve", 1),"subject":value("operation", 1),
            "selectedOptionLabel":null,"questionCount":0,"hasAnswers":false
        }}));
        shown.matches_a_full_frame("request");
        shown.act(|this, _, cx| this.notices.show("A notice.".into(), cx));
        shown.matches_a_full_frame("notice");
        for shows in [true, false] {
            shown.act(|this, window, cx| {
                this.show_inspector = shows;
                this.sync_surface(window, cx);
                cx.notify();
            });
            shown.matches_a_full_frame(if shows { "inspector" } else { "no inspector" });
        }
        shown.act(|this, window, cx| this.toggle_sidebar(window, cx));
        shown.matches_a_full_frame("sidebar hidden");
        shown.act(|this, _, cx| {
            this.window_state
                .update(cx, |state, _| state.peek = sidebar::Peek::Open);
            cx.notify();
        });
        assert!(shown.read(|this, cx| this.state(cx).peeking()));
        shown.matches_a_full_frame("sidebar over the panes");
        shown.event(json!({"kind":"sessionChanged","session":summary("two", "A longer title")}));
        shown.matches_a_full_frame("row over the panes");
        shown.act(|this, window, cx| this.toggle_sidebar(window, cx));
        shown.matches_a_full_frame("sidebar back");
        shown.act(|this, window, cx| this.open(None, true, window, cx));
        shown.matches_a_full_frame("new Session");
        shown.show_session("two");
        shown.matches_a_full_frame("second tab");
        shown.act(|this, window, cx| this.toggle_split(window, cx));
        shown.matches_a_full_frame("split");
        shown.act(|this, window, cx| this.toggle_split(window, cx));
        shown.matches_a_full_frame("joined");
        shown.act(|this, window, cx| this.retire_tab(this.state(cx).active, window, cx));
        shown.matches_a_full_frame("closed tab");
        shown.finish_turn();
        shown.matches_a_full_frame("settled turn");
        for scale in [1., 2.] {
            let window = AnyWindowHandle::from(shown.window);
            shown.cx.simulate_window_scale_factor_change(window, scale);
            shown.settle();
            shown.matches_a_full_frame("scale");
        }
        shown.event(json!({
            "kind":"settingChanged",
            "setting":{"key":"appearance","value":{"motion":"reduced","mode":"dark","uiFontSize":15}}
        }));
        shown.matches_a_full_frame("appearance");
        shown.event(json!({
            "kind":"settingChanged","setting":{"key":activity::SIDEBAR_SETTING_KEY,"value":{"view":"activity"}}
        }));
        assert!(shown.read(|this, cx| this.sidebar.read(cx).activity));
        shown.matches_a_full_frame("activity");
        shown.act(|this, _, cx| {
            this.window_state
                .update(cx, |state, _| state.library = true);
            cx.notify();
        });
        shown.matches_a_full_frame("extensions");
        shown.act(|this, window, cx| this.show_settings(false, window, cx));
        shown.matches_a_full_frame("settings");
    });
}

#[test]
fn a_translucent_window_shows_what_is_behind_it() {
    if std::env::var_os(CHILD).is_none() {
        return in_child("desktop::region::tests::a_translucent_window_shows_what_is_behind_it");
    }
    child(|shown| {
        shown.event(json!({
            "kind":"settingChanged",
            "setting":{"key":"appearance","value":{
                "motion":"reduced","mode":"light","translucency":"medium"
            }}
        }));
        let p = shown.read(|_, cx| Palette::current(cx));
        let (sidebar, panel) = (p.sidebar.to_rgb(), p.background.to_rgb());
        // The test window has black behind it. The material shows through 40%
        // of the sidebar and a quarter of the conversation, on macOS.
        let tint = [sidebar.r, sidebar.g, sidebar.b].map(|c| c * 0.6);
        let top = [panel.r, panel.g, panel.b];
        let conversation = [0, 1, 2].map(|i| top[i] * 0.375 + tint[i] * 0.625);
        let look = |shown: &mut Shown, what: &str| {
            let picture = shown.cx.capture_screenshot(shown.window.into()).unwrap();
            let scale = picture.width() / 1200;
            for (place, x, expected) in [("sidebar", 3, tint), ("surface", 1197, conversation)] {
                let pixel = picture.get_pixel(x * scale, 500 * scale);
                for (shown, expected) in pixel.0.iter().zip(expected) {
                    let expected = expected * 255.;
                    assert!(
                        (f32::from(*shown) - expected).abs() <= 2.,
                        "{what}, {place}: {pixel:?} and not {expected}"
                    );
                }
            }
        };
        look(shown, "conversation");
        shown.act(|this, window, cx| {
            this.show_inspector = true;
            this.sync_surface(window, cx);
        });
        look(shown, "panel");
        shown.act(|this, window, cx| this.show_settings(false, window, cx));
        look(shown, "settings");
    });
}
