//! The message box and the line under it in the whole window. Set
//! `BYTEBITE_CODE_NOTICE_PICTURES` to a folder to keep a picture of each state.
use super::*;
use crate::desktop::{
    conversation::notices::states::{item, picture, show},
    test_window::{Shown, on_sized_window},
};
// The gpui glob otherwise shadows the standard test attribute.
use ::core::prelude::v1::test;
use serde_json::{Value, json};

fn providers(shown: &mut Shown) {
    let mode = |id: &str, label: &str, level: &str, warning: bool| json!({"id":id, "label":label, "description":"", "warning":warning, "level":level});
    shown.event(json!({"kind":"providerCheckChanged", "check":{
        "providerInstance":"codex", "provider":"codex", "checkRequired":true, "checking":false,
        "error":null, "lastSuccessfulCatalog":null, "catalogRevision":"1",
        "capabilities":{
            "continuation":true, "interrupt":true, "approvals":true, "steering":true,
            "questions":true, "rollback":true, "fork":true, "attachments":true
        },
        "availability":{
            "executable":"codex", "version":"1", "compatibility":{"status":"supported"},
            "models":[{
                "id":"test", "label":"Codex Large", "efforts":["low", "high"],
                "modes":["fast"], "isDefault":true, "defaultEffort":"high"
            }]
        },
        "workModeCatalog":{
            "defaultModes":{"runtimeMode":"full", "interactionMode":"default"},
            "runtimeModes":[
                mode("auto", "Auto", "auto", false),
                mode("full", "Full access", "full-access", true)
            ],
            "supportsPlan":false
        }
    }}));
}

fn appearance(shown: &mut Shown, more: Value) {
    shown.event(json!({
        "kind":"settingChanged", "setting":{"key":"appearance", "value":more}
    }));
    for _ in 0..3 {
        shown.settle();
    }
}

/// A Turn that used most of its context window, and what the Session adds.
fn session(shown: &mut Shown, turn: Value, summary: Value) {
    let text = "The old reader buffered without limit. ".repeat(40);
    let mut all = json!({
        "latestModelSelection":{"provider":"codex", "model":"test", "effort":"high", "modes":["fast"]},
        "nextWorkModes":{"runtimeMode":"full", "interactionMode":"default"}
    });
    for (key, field) in summary.as_object().unwrap() {
        all[key] = field.clone();
    }
    show(
        shown,
        turn,
        all,
        vec![item("reply", "assistantMessage", &text)],
        Value::Null,
    );
}

fn done() -> Value {
    json!({
        "status":"completed",
        "progress":{"context":{"usedTokens":138_000, "maxTokens":200_000}}
    })
}

fn write(shown: &mut Shown, text: &str) {
    let text = text.to_owned();
    shown.act(|this, window, cx| {
        let active = this.state(cx).active;
        this.tabs[&active].update(cx, |tab, cx| {
            tab.draft.text = text.clone();
            tab.input
                .update(cx, |input, cx| input.set_value(text, window, cx));
            cx.notify();
        });
        this.focus_editor(window, cx);
    });
}

/// The message box around the field as the next frame draws it, in device pixels.
fn message_box(shown: &mut Shown) -> Bounds<gpui::ScaledPixels> {
    let field = shown.read(|this, cx| this.tabs[&this.state(cx).active].read(cx).input.clone());
    AnyWindowHandle::from(shown.window)
        .update(&mut shown.cx, |_, window, cx| {
            window.draw(cx).clear(cx);
            let scale = window.scale_factor();
            let center = field.read(cx).text_bounds().unwrap().center();
            let radius = px(CORNER).scale(scale);
            let quads = window.painted_quads();
            let quad = quads
                .iter()
                .find(|q| {
                    q.bounds.contains(&center.scale(scale)) && q.corner_radii.top_left == radius
                })
                .expect("no message box around the field");
            quad.bounds
        })
        .unwrap()
}

fn in_each_theme(shown: &mut Shown, name: &str) {
    for mode in ["dark", "light"] {
        appearance(shown, json!({"mode":mode}));
        picture(shown, &format!("composer-{name}-{mode}"));
    }
}

const LONG: &str = "Move the retry budget into the settlement worker and keep the old limit as the default, then check every caller that still passes its own number.\nLeave the ledger tables alone.\nReport what you changed.";

fn states(shown: &mut Shown, size: &str) {
    providers(shown);
    in_each_theme(shown, &format!("{size}-new"));
    session(shown, done(), json!({}));
    let empty = message_box(shown);
    let scale = AnyWindowHandle::from(shown.window)
        .update(&mut shown.cx, |_, window, _| window.scale_factor())
        .unwrap();
    assert_eq!(empty.size.height, px(48.).scale(scale));
    in_each_theme(shown, &format!("{size}-empty"));
    write(shown, "Move the retry budget");
    assert_eq!(message_box(shown), empty, "one line of text moved the box");
    in_each_theme(shown, &format!("{size}-line"));
    write(shown, LONG);
    let grown = message_box(shown);
    // It grows upward, so the line under it stays where it was.
    assert_eq!(grown.bottom(), empty.bottom());
    assert!(grown.size.height > empty.size.height);
    in_each_theme(shown, &format!("{size}-long"));
    for level in ["low", "max"] {
        for mode in ["dark", "light"] {
            appearance(shown, json!({"mode":mode, "translucency":level}));
            picture(shown, &format!("composer-{size}-glass-{level}-{mode}"));
        }
    }
    let queued = |id: &str, text: &str| {
        json!({
            "id":id, "text":text, "runtimeMode":"full",
            "modelSelection":{"provider":"codex", "model":"test"}
        })
    };
    session(
        shown,
        json!({"status":"working", "settledAtMs":null, "progress":{"context":{"usedTokens":190_000, "maxTokens":200_000}}}),
        json!({"queue":{"paused":false, "pauseReason":null, "entries":[
            queued("q1", "Then update the docs for the new limit"),
            queued("q2", "Run the settlement suite once more")
        ]}}),
    );
    write(shown, "");
    in_each_theme(shown, &format!("{size}-queue"));
    session(
        shown,
        done(),
        json!({"continuationUnavailableReason":"The provider no longer has this conversation."}),
    );
    in_each_theme(shown, &format!("{size}-ended"));
}

#[test]
fn the_message_box_grows_upward_over_its_settings() {
    let name = "desktop::composer::states::the_message_box_grows_upward_over_its_settings";
    on_sized_window(name, size(px(1200.), px(800.)), |shown| {
        states(shown, "wide")
    });
}

#[test]
fn a_narrow_pane_keeps_the_message_box_and_its_settings() {
    let name = "desktop::composer::states::a_narrow_pane_keeps_the_message_box_and_its_settings";
    on_sized_window(name, size(px(640.), px(700.)), |shown| {
        states(shown, "narrow")
    });
}

/// The settings have no box of their own, so the scene is right behind them.
#[test]
fn the_settings_stay_legible_on_the_scene() {
    let name = "desktop::composer::states::the_settings_stay_legible_on_the_scene";
    on_sized_window(name, size(px(1200.), px(800.)), |shown| {
        providers(shown);
        let look = |mode: &str, scene: &str| {
            json!({
                "mode":mode, "motion":"full", "sceneInSessions":true, "sceneStrength":"bold",
                "newSessionScene":scene
            })
        };
        for scene in ["orbit", "ocean", "meadow"] {
            for mode in ["dark", "light"] {
                appearance(shown, look(mode, scene));
                picture(shown, &format!("composer-scene-{scene}-{mode}"));
            }
        }
        session(shown, done(), json!({}));
        for mode in ["dark", "light"] {
            appearance(shown, look(mode, "orbit"));
            picture(shown, &format!("composer-scene-session-{mode}"));
        }
    });
}

/// Every other surface that stands on the same box.
#[test]
fn what_stands_around_the_message_keeps_to_its_box() {
    let name = "desktop::composer::states::what_stands_around_the_message_keeps_to_its_box";
    on_sized_window(name, size(px(1200.), px(800.)), |shown| {
        providers(shown);
        session(shown, done(), json!({}));
        let empty = message_box(shown);
        write(shown, "Keep the old limit for now");
        shown.act(|this, _, cx| {
            let active = this.state(cx).active;
            this.tabs[&active].update(cx, |tab, cx| {
                tab.draft.skills = serde_json::from_value(json!([{
                    "providerInstance":"codex", "workspace":"/test", "name":"review",
                    "source":"provider"
                }]))
                .unwrap();
                tab.draft.comments = serde_json::from_value(json!([{
                    "quote":"The old reader buffered without limit.", "comment":"Is this still true?"
                }]))
                .unwrap();
                cx.notify();
            });
        });
        assert_eq!(message_box(shown).bottom(), empty.bottom());
        in_each_theme(shown, "around-parts");
        shown.act(|this, window, cx| {
            let active = this.state(cx).active;
            this.tabs[&active].update(cx, |tab, cx| {
                tab.draft.skills.clear();
                tab.draft.comments.clear();
                cx.notify();
            });
            this.open_side(active, window, cx);
        });
        in_each_theme(shown, "around-side");
        for (id, state) in [("a", "running"), ("b", "running")] {
            let mut row = item(id, "subagent", "");
            row["position"] = json!(2);
            row["completed"] = json!(false);
            row["subagent"] =
                json!({"state":state, "title":"Queue", "startedAtMs":1.78e12, "provider":"claude"});
            shown.event(json!({"kind":"itemChanged", "sessionId":"one", "item":row}));
        }
        in_each_theme(shown, "around-notch");
    });
}
