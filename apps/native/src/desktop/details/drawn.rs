//! The open card and the Session list in the whole window.
use super::*;
use crate::desktop::{
    conversation::notices::states::{item, picture, show},
    test_window::{Shown, on_a_window},
};
// The gpui glob otherwise shadows the standard test attribute.
use ::core::prelude::v1::test;
use serde_json::{Value, json};

const DAY: f64 = 86_400_000.;

fn both(shown: &mut Shown, name: &str) {
    for mode in ["dark", "light"] {
        shown.event(json!({
            "kind":"settingChanged", "setting":{"key":"appearance", "value":{"mode":mode}}
        }));
        picture(shown, &format!("{name}-{mode}"));
    }
}

fn press(shown: &mut Shown, x: f32, y: f32) {
    let position = point(px(x), px(y));
    shown
        .window
        .update(&mut shown.cx, |_, window, cx| {
            window.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent {
                    position,
                    ..Default::default()
                }),
                cx,
            );
            let button = MouseButton::Left;
            window.dispatch_event(
                PlatformInput::MouseDown(MouseDownEvent {
                    button,
                    position,
                    click_count: 1,
                    ..Default::default()
                }),
                cx,
            );
            window.dispatch_event(
                PlatformInput::MouseUp(MouseUpEvent {
                    button,
                    position,
                    click_count: 1,
                    ..Default::default()
                }),
                cx,
            );
        })
        .unwrap();
    shown.settle();
}

fn escape(shown: &mut Shown) {
    let keystroke = Keystroke::parse("escape").unwrap();
    // Escape reaches the window's root, which must be free then.
    let window = shown.window.into();
    shown
        .cx
        .update_window(window, |_, window, cx| {
            window.dispatch_keystroke(keystroke.clone(), cx);
            window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
        })
        .unwrap();
    shown.settle();
}

/// A Session with something in every section.
fn busy(view: &mut Details) {
    let now = chrono::Utc::now().timestamp_millis();
    let agent = |item: &str, title: &str, state, ago: i64| AgentLine {
        item: item.into(),
        title: title.into(),
        state,
        started_at_ms: (now - ago) as f64,
    };
    view.agents_failed = false;
    view.agent_items = Some(Default::default());
    view.agents = vec![
        agent("a", "Map the payment callers", SubagentState::Completed, 0),
        agent("b", "Read the retry rules", SubagentState::Failed, 0),
        agent("c", "Review the migration", SubagentState::Running, 64_000),
    ];
    view.changes = Some(ChangeSummary {
        label: "7 files   +128   −14".into(),
        changed: true,
        lines: Some((128, 14)),
    });
    let task = |id: &str, ago: i64, state: Value| {
        json!({
            "id":id, "turnId":"turn", "itemId":null, "kind":"command", "label":id,
            "startedAtMs":now - ago, "state":state, "outputRevision":"1",
            "outputWhileRunning":false
        })
    };
    let ended = json!({"kind":"ended", "reason":"exited", "exitCode":0, "atMs":now});
    let tasks: Vec<BackgroundTask> = [
        task("npm run dev", 192_000, json!({"kind":"running"})),
        task("cargo test", 48_000, json!({"kind":"running"})),
        task("cargo check", 90_000, ended.clone()),
        task("cargo sqlx prepare", 90_000, ended),
    ]
    .into_iter()
    .map(|task| serde_json::from_value(task).unwrap())
    .collect();
    view.tasks.accept(Some(
        serde_json::from_value(json!({
            "epoch":view.epoch, "sequence":1, "sessionId":"one", "tasks":tasks
        }))
        .unwrap(),
    ));
    let file = |name: &str, kind: &str, size: u32| {
        let file = json!({
            "id":name, "name":name, "kind":kind, "mimeType":"text/plain", "sizeBytes":size
        });
        ("message".to_owned(), serde_json::from_value(file).unwrap())
    };
    view.files = Files {
        entries: vec![
            file("settlement-flow.png", "image", 412_000),
            file("retry-policy.md", "file", 6_000),
            file("budget.csv", "file", 22_000),
            file("pasted-text.txt", "file", 106_000),
        ],
        total: 4,
        next: 4,
        ..Default::default()
    };
}

fn fill_card(shown: &mut Shown) {
    shown.act(|this, _, cx| {
        this.details.clone().unwrap().update(cx, |view, cx| {
            busy(view);
            cx.notify();
        });
    });
}

fn conversation(shown: &mut Shown) {
    let turn = json!({
        "status":"completed", "progress":{"context":{"usedTokens":138_000, "maxTokens":200_000}}
    });
    let text = "The old reader buffered without limit. ".repeat(12);
    let reply = item("reply", "assistantMessage", &text);
    show(shown, turn, json!({}), vec![reply], Value::Null);
}

#[test]
fn the_card_stays_open_beside_the_work_and_escape_closes_it_before_stop() {
    let name = "desktop::details::drawn::the_card_stays_open_beside_the_work_and_escape_closes_it_before_stop";
    on_a_window(name, |shown| {
        shown.work(1);
        shown.act(|this, window, cx| {
            this.toggle_details(window, cx);
            this.focus_editor(window, cx);
        });
        assert!(shown.read(|this, _| this.details.is_some()));
        press(shown, 560., 300.);
        press(shown, 560., 500.);
        assert!(shown.read(|this, cx| this.details.is_some() && this.state(cx).details));
        // Another view in its place reads nothing for it, and it comes back.
        shown.act(|this, window, cx| this.show_settings(false, window, cx));
        assert!(shown.read(|this, cx| this.details.is_none() && this.state(cx).details));
        shown.act(|this, window, cx| this.close_settings(window, cx));
        assert!(shown.read(|this, _| this.details.is_some()));
        shown.act(|this, window, cx| this.focus_editor(window, cx));
        escape(shown);
        assert!(shown.read(|this, _| this.details.is_none() && this.escape.is_none()));
        escape(shown);
        assert!(shown.read(|this, _| this.escape.is_some()));
    });
}

#[test]
fn a_full_card_folds_what_has_finished() {
    let name = "desktop::details::drawn::a_full_card_folds_what_has_finished";
    on_a_window(name, |shown| {
        conversation(shown);
        shown.act(|this, window, cx| this.toggle_details(window, cx));
        both(shown, "details-quiet");
        fill_card(shown);
        both(shown, "details-busy");
        shown.act(|this, _, cx| {
            this.details.clone().unwrap().update(cx, |view, cx| {
                view.open
                    .extend([Fold::Agents, Fold::Tasks, Fold::Attachments]);
                cx.notify();
            });
        });
        both(shown, "details-unfolded");
    });
}

/// Orbit at its strongest, where the text has the most to compete with.
#[test]
fn only_the_scene_shows_through_the_card_and_seldom_draws_it() {
    let name = "desktop::details::drawn::only_the_scene_shows_through_the_card_and_seldom_draws_it";
    on_a_window(name, |shown| {
        conversation(shown);
        let look = |mode: &str| {
            json!({"kind":"settingChanged", "setting":{"key":"appearance", "value":{
                "mode":mode, "motion":"full", "sceneInSessions":true, "sceneStrength":"bold",
                "newSessionScene":"orbit"
            }}})
        };
        shown.event(look("dark"));
        shown.act(|this, window, cx| this.toggle_details(window, cx));
        fill_card(shown);
        for mode in ["light", "dark"] {
            shown.event(look(mode));
            picture(shown, &format!("details-glass-{mode}"));
        }
        let drawn = |shown: &mut Shown| shown.read(|this, cx| this.details_card.read(cx).renders);
        let glass = |this: &Desktop, _: &App| this.glass.get().is_some();
        assert!(shown.read(glass));
        // The clocks of the card count seconds. Without them only the scene is left.
        shown.act(|this, _, cx| {
            this.details.clone().unwrap().update(cx, |view, cx| {
                view.agents.clear();
                view.tasks = TaskRoster::default();
                cx.notify();
            });
        });
        let before = drawn(shown);
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(3) {
            shown.cx.advance_clock(Duration::from_millis(125));
            shown.cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(115));
        }
        let times = drawn(shown) - before;
        assert!(
            (2..=8).contains(&times),
            "drawn {times} times in three seconds"
        );
        // Without the system's leave it is a plain card.
        shown.act(|_, _, cx| {
            cx.update_global::<Appearance, _>(|style, _| style.reduced_transparency = true);
            cx.notify();
        });
        assert!(!shown.read(glass));
        picture(shown, "details-opaque");
    });
}

#[test]
fn a_folded_project_says_what_waits() {
    let name = "desktop::details::drawn::a_folded_project_says_what_waits";
    on_a_window(name, |shown| {
        let now = chrono::Utc::now().timestamp_millis() as f64;
        for (at, project) in ["bytebite-code", "ledger-api", "thesis-notes", "portfolio"]
            .iter()
            .enumerate()
        {
            shown.apply(json!({"kind":"projectChanged", "project":{
                "id":project, "name":project, "root":format!("/{project}"), "pinned":false, "position":at
            }}));
        }
        let mut made = 0.;
        let mut add = |project: &str, title: &str, provider: &str, idle: f64, more: Value| {
            made += 1.;
            let mut session = json!({
                "id":title, "title":title, "workspace":"/test", "provider":provider,
                "providerInstance":provider, "projectId":project,
                "createdAtMs":now - 100. * DAY - made, "lastActivityAtMs":now - idle * DAY,
                "latestTurnStatus":"completed", "pendingRequests":0,
                "latestModelSelection":{"provider":provider, "model":"test"}
            });
            for (key, field) in more.as_object().unwrap() {
                session[key] = field.clone();
            }
            shown.apply(json!({"kind":"sessionChanged", "session":session}));
        };
        let none = json!({});
        let busy = json!({"latestTurnStatus":"working"});
        let asks = json!({"pendingRequests":1});
        let question = json!({"pendingRequests":1, "pendingQuestions":1});
        add(
            "bytebite-code",
            "Build the first slice of the new sync engine",
            "codex",
            0.,
            busy.clone(),
        );
        add(
            "bytebite-code",
            "Simplify the comments in the parser",
            "antigravity",
            0.01,
            asks.clone(),
        );
        add(
            "bytebite-code",
            "Audit the queue for lost and repeated messages",
            "codex",
            0.02,
            json!({"unread":true}),
        );
        add(
            "bytebite-code",
            "Check the parallel subagent setting",
            "codex",
            3.,
            none.clone(),
        );
        add(
            "bytebite-code",
            "Reach the Linux and Windows machines",
            "codex",
            0.05,
            none.clone(),
        );
        add(
            "bytebite-code",
            "Move the storage layer",
            "codex",
            4.,
            none.clone(),
        );
        add(
            "bytebite-code",
            "Question the history design",
            "claude",
            0.1,
            none.clone(),
        );
        add(
            "bytebite-code",
            "Weigh the streaming design",
            "claude",
            6.,
            none.clone(),
        );
        add(
            "ledger-api",
            "Summarize the settlement notes",
            "codex",
            0.,
            busy,
        );
        add(
            "ledger-api",
            "Add idempotency keys to payments",
            "codex",
            0.01,
            asks,
        );
        add(
            "ledger-api",
            "Pick a chart library",
            "claude",
            0.02,
            question,
        );
        add(
            "ledger-api",
            "Flaky settlement test",
            "claude",
            3.,
            none.clone(),
        );
        add(
            "thesis-notes",
            "Outline chapter 3",
            "claude",
            2.,
            none.clone(),
        );
        add(
            "portfolio",
            "Tighten the landing copy",
            "claude",
            1.,
            none.clone(),
        );
        add("portfolio", "Try a darker hero", "antigravity", 7., none);
        shown.act(|this, _, cx| {
            this.sidebar.update(cx, |rail, cx| {
                rail.collapsed.insert("projects:ledger-api".into());
                rail.collapsed.insert("projects:thesis-notes".into());
                rail.rebuild_sidebar(cx);
                cx.notify();
            });
        });
        both(shown, "projects");
        // A folded Project that the pointer is on offers its actions as well.
        for y in (200..640).step_by(8) {
            let position = point(px(120.), px(y as f32));
            let at = shown
                .window
                .update(&mut shown.cx, |_, window, cx| {
                    window.dispatch_event(
                        PlatformInput::MouseMove(MouseMoveEvent {
                            position,
                            ..Default::default()
                        }),
                        cx,
                    );
                })
                .is_ok();
            assert!(at);
            if y == 480 {
                shown.settle();
                picture(shown, "projects-hover");
            }
        }
        let waits = shown.read(|this, cx| this.sidebar.read(cx).folded("projects:ledger-api", cx));
        assert_eq!(
            waits,
            Some((2, Some("Add idempotency keys to payments".into())))
        );
        let quiet = shown.read(|this, cx| this.sidebar.read(cx).folded("projects:portfolio", cx));
        assert_eq!(quiet, None);
    });
}

/// The frame that Windows and Linux get, over each kind of top row.
#[test]
fn the_window_buttons_keep_clear_of_the_top_rows() {
    let name = "desktop::details::drawn::the_window_buttons_keep_clear_of_the_top_rows";
    on_a_window(name, |shown| {
        bytebite_code_native::window_frame::FORCED.set(true);
        conversation(shown);
        both(shown, "frame-conversation");
        shown.act(|this, window, cx| this.toggle_changes(window, cx));
        both(shown, "frame-panel");
        assert!(shown.read(|this, cx| this.inspector.read(cx).header_room > 0.));
        shown.act(|this, window, cx| this.show_settings(false, window, cx));
        picture(shown, "frame-settings");
        shown.act(|this, window, cx| this.close_settings(window, cx));
        shown.act(|this, window, cx| this.toggle_split(window, cx));
        picture(shown, "frame-split");
        assert!(shown.read(|this, cx| this.inspector.read(cx).header_room == 0.));
    });
}
