//! What stands beside the work of a Turn, in the whole window: the children
//! and tasks that outlive it, its task list, and the receipts in between.
use super::notices::states::{item, picture, show, value};
use super::rows::parts::drawn;
use super::*;
use crate::desktop::test_window::{Shown, on_a_window};
// The gpui glob otherwise shadows the standard test attribute.
use ::core::prelude::v1::test;
use serde_json::{Value, json};

fn child(id: &str, position: u32, state: &str, more: Value) -> Value {
    let mut agent = json!({
        "state":state, "title":id, "startedAtMs":1.78e12, "provider":"codex"
    });
    for (key, field) in more.as_object().unwrap() {
        agent[key] = field.clone();
    }
    let mut item = item(id, "subagent", "");
    item["position"] = json!(position);
    item["completed"] = json!(state != "running");
    item["subagent"] = agent;
    item
}

fn call(id: &str, position: u32) -> Value {
    let mut call = item(id, "commandExecution", "");
    call["position"] = json!(position);
    call["work"] = json!({
        "title":value(id, &format!("title-{id}")), "output":value("", &format!("out-{id}")),
        "status":"succeeded", "outputDroppedBytes":0, "changeCount":0
    });
    call
}

fn request(id: &str, position: u32, item: Option<&str>) -> bytebite_code_contracts::HistoryRequest {
    serde_json::from_value(json!({
        "id":id, "turnId":"turn", "itemId":item, "position":position, "status":"cancelled",
        "isQuestion":true, "hasSelectedOption":false, "responseSubmitted":false,
        "uncertain":false, "title":value(id, &format!("q-{id}")), "subject":value("", "none"),
        "selectedOptionLabel":null, "questionCount":1, "hasAnswers":false
    }))
    .unwrap()
}

/// A Turn that ended while a task and two children still run.
fn scene(shown: &mut Shown, status: &str) {
    let now = chrono::Utc::now().timestamp_millis();
    let mut user = item("user", "userMessage", "Plain words that have no marks.");
    user["position"] = json!(0);
    let mut reply = item("reply", "assistantMessage", "The server is running.");
    reply["position"] = json!(90);
    let children = [
        child(
            "Queue",
            20,
            "running",
            json!({"startedAtMs":now - 64_000, "lastMessage":"Reading src/queue.rs"}),
        ),
        child(
            "Engine",
            21,
            "running",
            json!({"startedAtMs":now - 64_000, "role":"Explore", "background":true}),
        ),
        child(
            "Runtime",
            30,
            "completed",
            json!({"endedAtMs":1.78e12 + 48e3, "result":"No findings. ".repeat(20)}),
        ),
        child(
            "Tests",
            31,
            "failed",
            json!({"endedAtMs":1.78e12 + 9e3, "provider":"claude", "failure":"It stopped."}),
        ),
    ];
    let delegated = |state: &str, more: Value| {
        let mut agent = json!({
            "origin":"delegated", "taskId":state, "childSessionId":state, "role":"worker"
        });
        for (key, field) in more.as_object().unwrap() {
            agent[key] = field.clone();
        }
        child(&format!("The {state} child"), 50, state, agent)
    };
    let sent = [
        delegated("completed", json!({"endedAtMs":1.78e12 + 242e3})),
        delegated(
            "failed",
            json!({"endedAtMs":1.78e12 + 242e3, "provider":"claude"}),
        ),
    ];
    let mut results = item("results", "notice", "Results arrived.");
    results["position"] = json!(40);
    results["delegatedTaskIds"] = json!(["completed", "failed"]);
    let words = "Steering applied\n\nThe **queue** is done. See [the list](src/queue.rs).";
    let mut report = item("report", "notice", words);
    report["position"] = json!(41);
    report["senderSessionId"] = json!("completed");
    let mut items = vec![user.clone(), call("ls", 1), call("cargo test", 2)];
    items.extend([call("npm run dev", 3), call("git status", 4)]);
    items.extend(children.clone());
    items.extend([results, report]);
    items.extend(sent.clone());
    items.push(reply.clone());
    let steps = json!([
        {"id":"1", "text":"Merge the queue branch", "status":"completed"},
        {"id":"2", "text":"Review each crate with an agent", "status":"inProgress"},
        {"id":"3", "text":"Fix the confirmed findings", "status":"pending"}
    ]);
    let turn = json!({
        "status":status, "userMessage":user, "finalAssistantMessage":reply, "requestCount":2,
        "progress":{"tasks":{"explanation":null, "steps":steps}}
    });
    show(shown, turn, json!({}), items, Value::Null);
    for child in children.into_iter().chain(sent) {
        shown.event(json!({"kind":"itemChanged", "sessionId":"one", "item":child}));
    }
    let task = |id: &str, ago: i64, state: Value| {
        json!({
            "id":id, "turnId":"turn", "itemId":id, "kind":"command", "label":id,
            "startedAtMs":now - ago, "state":state, "outputRevision":"1", "outputWhileRunning":true
        })
    };
    let ended = json!({"kind":"ended", "reason":"exited", "exitCode":1, "atMs":now - 48_000});
    let tasks = json!({"epoch":"test", "sequence":1, "sessionId":"one", "tasks":[
        task("npm run dev", 192_000, json!({"kind":"running"})),
        task("git status", 60_000, ended),
    ]});
    shown.act(|this, _, cx| {
        let active = this.state(cx).active;
        this.tabs[&active].update(cx, |tab, cx| {
            let history = tab.history.as_mut().unwrap();
            let asked = [
                request("Which port?", 0, Some("ls")),
                request("Which branch?", 1, None),
            ];
            history.requests.insert("turn".into(), asked.into());
            history
                .tasks
                .accept(Some(serde_json::from_value(tasks).unwrap()));
            cx.notify();
        });
    });
    for _ in 0..4 {
        shown.settle();
    }
}

fn tab<R>(shown: &mut Shown, read: impl FnOnce(&Conversation, &App) -> R) -> R {
    shown.read(|this, cx| read(this.tabs[&this.state(cx).active].read(cx), cx))
}

/// Presses down the reading column until the reader sees `done`.
fn press_until(
    shown: &mut Shown,
    at: impl Fn(Bounds<Pixels>, f32) -> Point<Pixels>,
    clicks: usize,
    mut done: impl FnMut(&mut Shown) -> bool,
) -> bool {
    let view = tab(shown, |tab, _| tab.list.viewport_bounds());
    for step in 1..60 {
        let position = at(view, step as f32);
        for click_count in 1..=clicks {
            let events = [
                PlatformInput::MouseMove(MouseMoveEvent {
                    position,
                    ..Default::default()
                }),
                PlatformInput::MouseDown(MouseDownEvent {
                    position,
                    click_count,
                    ..Default::default()
                }),
                PlatformInput::MouseUp(MouseUpEvent {
                    position,
                    click_count,
                    ..Default::default()
                }),
            ];
            for event in events {
                AnyWindowHandle::from(shown.window)
                    .update(&mut shown.cx, |_, window, cx| {
                        window.dispatch_event(event, cx);
                    })
                    .unwrap();
            }
        }
        shown.settle();
        if done(shown) {
            return true;
        }
    }
    false
}

#[test]
fn what_outlives_a_turn_stays_below_its_folded_work() {
    let name =
        "desktop::conversation::beside_work::what_outlives_a_turn_stays_below_its_folded_work";
    on_a_window(name, |shown| {
        scene(shown, "completed");
        picture(shown, "kept");
        // A running clock draws neither the transcript nor its parts.
        let before = drawn(shown);
        std::thread::sleep(std::time::Duration::from_millis(1_100));
        for _ in 0..4 {
            shown.settle();
        }
        assert_eq!(drawn(shown), before);

        // Upwards from the composer, to meet what is below the work first.
        let up = |view: Bounds<Pixels>, step| {
            point(view.center().x - px(260.), view.bottom() - px(9. * step))
        };
        let listed = |shown: &mut Shown| {
            tab(shown, |tab, _| {
                let id = format!("tasks-{}-turn", tab.key);
                tab.conversation.details.get(&id) == Some(&false)
            })
        };
        assert!(press_until(shown, up, 1, listed), "no task list");
        let opened = |shown: &mut Shown| {
            tab(shown, |tab, _| {
                let id = format!("task-disclosure-{}-npm run dev", tab.key);
                tab.expanded.contains(&id)
            })
        };
        assert!(press_until(shown, up, 1, opened), "no running task");
        let folded = tab(shown, |tab, _| {
            !tab.expanded.contains(&disclosure(tab.key, "turn"))
        });
        assert!(folded, "the task was only in the opened work");
        picture(shown, "kept-task");

        shown.act(|this, _, cx| {
            let active = this.state(cx).active;
            this.tabs[&active].update(cx, |tab, cx| {
                let task = format!("task-disclosure-{}-npm run dev", tab.key);
                tab.expanded.remove(&task);
                tab.expanded.insert(disclosure(tab.key, "turn"));
                tab.conversation.runs.set("turn", 2..=4, Some(true));
                tab.list.scroll_to(ListOffset::default());
                cx.notify();
            });
        });
        picture(shown, "kept-open");

        shown.act(|this, _, cx| {
            let active = this.state(cx).active;
            this.tabs[&active].update(cx, |tab, cx| {
                tab.expanded.clear();
                tab.conversation
                    .details
                    .insert(format!("children-{}-Queue", tab.key), true);
                tab.conversation.child_shown = Some("Queue".into());
                cx.notify();
            });
        });
        picture(shown, "kept-group");
    });
}

#[test]
fn a_plain_message_of_the_user_can_be_selected() {
    let name = "desktop::conversation::beside_work::a_plain_message_of_the_user_can_be_selected";
    on_a_window(name, |shown| {
        scene(shown, "completed");
        let down = |view: Bounds<Pixels>, step| {
            point(view.center().x + px(260.), view.top() + px(6. * step))
        };
        let selected = |shown: &mut Shown| {
            AnyWindowHandle::from(shown.window)
                .update(&mut shown.cx, |_, window, cx| {
                    let text = gpui_base::TextSelection::selected_text(window, cx);
                    let text = text.trim();
                    !text.is_empty() && "Plain words that have no marks.".contains(text)
                })
                .unwrap()
        };
        assert!(press_until(shown, down, 2, selected));
    });
}

#[test]
fn waiting_folds_the_earlier_work_without_closing_the_turn_or_hiding_new_work() {
    let name = "desktop::conversation::beside_work::waiting_folds_the_earlier_work_without_closing_the_turn_or_hiding_new_work";
    on_a_window(name, |shown| {
        let now = chrono::Utc::now().timestamp_millis();
        let mut ask = item("ask", "userMessage", "Check the queue and the sidebar.");
        ask["position"] = json!(0);
        let early = item("early", "assistantMessage", "I’ll read the queue code.");
        let mut words = item("before", "assistantMessage", "Two checks are running.");
        words["position"] = json!(2);
        let queue = child(
            "Queue handling",
            3,
            "running",
            json!({
                "startedAtMs":now - 20_000, "provider":"claude", "progress":"Reading queue.rs"
            }),
        );
        let sidebar = child(
            "Sidebar order",
            4,
            "running",
            json!({
                "startedAtMs":now - 18_000, "role":"Explore", "lastMessage":"Comparing project names"
            }),
        );
        let wait = json!({"turnId":"turn", "position":5, "startedAtMs":now-15_000});
        show(
            shown,
            json!({"status":"working","userMessage":ask,"startedAtMs":now-46_000,
            "settledAtMs":null}),
            json!({"subagentWait":wait}),
            vec![ask, early, words],
            Value::Null,
        );
        for item in [queue, sidebar] {
            shown.event(json!({"kind":"itemChanged","sessionId":"one","item":item}));
        }
        let painted = |shown: &mut Shown, id: &str| {
            tab(shown, |tab, _| {
                tab.conversation
                    .parts
                    .borrow()
                    .states
                    .contains_key(&format!("item-{}-{id}", tab.key))
            })
        };
        assert!(!painted(shown, "early"), "earlier work is folded");
        assert!(painted(shown, "before"), "keep the last words");
        assert!(
            tab(shown, |tab, _| tab.active_turn().is_some()),
            "Stop is still available"
        );
        for mode in ["light", "dark"] {
            shown.event(json!({"kind":"settingChanged", "setting":{"key":"appearance","value":{"mode":mode}}}));
            picture(shown, &format!("waiting-{mode}"));
        }
        let mut steer = item(
            "steer",
            "notice",
            "Steering was refused\n\nPlease check the ordering too.",
        );
        steer["position"] = json!(5);
        shown.event(json!({"kind":"itemChanged","sessionId":"one","item":steer}));
        assert!(
            tab(shown, |tab, _| tab
                .conversation
                .parts
                .borrow()
                .states
                .contains_key(&format!("user-{}-steer", tab.key))),
            "keep the refused message in sight during the wait"
        );
        assert!(!painted(shown, "early"));
        picture(shown, "wait-steer-dark");
        let mut summary = tab(shown, |tab, _| tab.control().unwrap().summary.clone());
        summary.subagent_wait.as_mut().unwrap().resumed_at_ms = Some((now - 2_000) as f64);
        shown.event(json!({"kind":"sessionChanged","session":summary}));
        let mut next = item(
            "after",
            "assistantMessage",
            "Both checks found the same order.",
        );
        next["position"] = json!(6);
        shown.event(json!({"kind":"itemChanged","sessionId":"one","item":next}));
        assert!(painted(shown, "after"), "new work below the folded part");
        assert!(!painted(shown, "early"));
        picture(shown, "resumed-dark");
        let down = |view: Bounds<Pixels>, step| {
            point(view.center().x - px(262.), view.top() + px(step * 7.))
        };
        assert!(
            press_until(shown, down, 1, |shown| painted(shown, "early")),
            "the earlier work must still open"
        );
        picture(shown, "expanded-wait-dark");
    });
}
