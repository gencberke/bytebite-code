//! The picker in the whole window. Set `BYTEBITE_CODE_NOTICE_PICTURES` to a
//! folder to keep pictures of its steps.
use super::*;
use crate::desktop::test_window::{Shown, on_a_window};
// The gpui glob otherwise shadows the standard test attribute.
use ::core::prelude::v1::test;
use serde_json::{Value, json};

fn model(id: &str, label: &str, efforts: &[&str]) -> Value {
    json!({
        "id":id, "label":label, "efforts":efforts, "isDefault":false,
        "defaultEffort":if efforts.is_empty() { "" } else { "high" }
    })
}

fn check(instance: &str, provider: &str, models: Value) -> ProviderCheck {
    ProviderCheck {
        provider: provider.into(),
        ..tests::check(instance, models)
    }
}

fn with_modes(mut model: Value, mode: &str) -> Value {
    model["modes"] = json!([mode]);
    model
}

const FIVE: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

fn claude() -> Value {
    json!([
        with_modes(model("opus", "Opus 5.5", &FIVE), "ultracode"),
        model("sonnet", "Sonnet 5.5", &FIVE[..3]),
        model("haiku", "Haiku 5.5", &[]),
    ])
}

fn codex() -> Value {
    let seven = [
        "low",
        "medium",
        "high",
        "xhigh",
        "max",
        "ultra",
        "persistent",
    ];
    json!([
        with_modes(model("large", "Codex Large", &seven), "fast"),
        model("mini", "Codex Mini", &FIVE),
    ])
}

fn providers(shown: &mut Shown) {
    let checks = [
        check("default", "Codex", codex()),
        check("claude", "Claude Code", claude()),
        check(
            "antigravity",
            "Antigravity",
            json!([model("pro", "Gemini Pro", &["low", "high"])]),
        ),
        check(
            "opencode",
            "OpenCode",
            json!([model("opencode/big-pickle", "opencode/big-pickle", &[])]),
        ),
    ];
    for check in checks {
        shown.event(json!({"kind":"providerCheckChanged", "check":check}));
    }
}

fn draft(shown: &mut Shown, instance: &str, provider: &str, model: &str, effort: &str) {
    shown.event(json!({"kind":"draftChanged", "draft":{
        "workModeRevision":"1", "providerInstance":instance, "projectId":null,
        "workspace":"/test", "provider":provider, "checking":false, "availability":null,
        "selection":{"provider":provider, "model":model, "effort":effort},
        "error":null, "runtimeMode":"ask"
    }}));
}

fn appearance(shown: &mut Shown, mode: &str, motion: &str) {
    shown.event(json!({
        "kind":"settingChanged",
        "setting":{"key":"appearance", "value":{"mode":mode, "motion":motion}}
    }));
}

fn toggle(shown: &mut Shown) {
    shown.act(|this, window, cx| {
        let active = this.state(cx).active;
        this.toggle(Popover::Model(active), window, cx);
        // As the chip of the composer has it.
        let chip = Bounds::new(point(px(990.), px(534.)), size(px(140.), px(28.)));
        this.window_state
            .update(cx, |state, _| state.menu_anchor = chip);
        cx.notify();
    });
    for _ in 0..3 {
        shown.settle();
    }
}

fn on_picker<R>(shown: &mut Shown, act: impl FnOnce(&mut Picker, &mut Window, &mut Cx) -> R) -> R {
    let mut result = None;
    shown.act(|this, window, cx| {
        let picker = this.model_picker.clone().unwrap();
        result = Some(picker.update(cx, |picker, cx| {
            cx.notify();
            act(picker, window, cx)
        }));
    });
    result.unwrap()
}

fn press(shown: &mut Shown, key: &'static str) {
    let key = Keystroke::parse(key).unwrap();
    AnyWindowHandle::from(shown.window)
        .update(&mut shown.cx, |_, window, cx| {
            window.dispatch_keystroke(key.clone(), cx);
            // A button answers the release.
            window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: key }), cx);
        })
        .unwrap();
    shown.settle();
}

fn click(shown: &mut Shown, position: Point<Pixels>) {
    let (button, modifiers) = (MouseButton::Left, Modifiers::default());
    let events = [
        PlatformInput::MouseMove(MouseMoveEvent {
            position,
            ..Default::default()
        }),
        PlatformInput::MouseDown(MouseDownEvent {
            button,
            position,
            modifiers,
            click_count: 1,
            first_mouse: false,
        }),
        PlatformInput::MouseUp(MouseUpEvent {
            button,
            position,
            modifiers,
            click_count: 1,
        }),
    ];
    for event in events {
        AnyWindowHandle::from(shown.window)
            .update(&mut shown.cx, |_, window, cx| {
                window.dispatch_event(event, cx)
            })
            .unwrap();
        shown.settle();
    }
}

fn labels(picker: &Picker) -> Vec<String> {
    let mut labels = vec![];
    for row in &picker.rows {
        if let Row::Model(target) = row {
            labels.push(format!("{}/{}", target.instance, target.model));
        }
    }
    labels
}

fn picture(shown: &mut Shown, name: &str) {
    if let Some(folder) = std::env::var_os("BYTEBITE_CODE_NOTICE_PICTURES") {
        let image = shown.cx.capture_screenshot(shown.window.into()).unwrap();
        let path = std::path::PathBuf::from(folder).join(format!("{name}.png"));
        image.save(path).unwrap();
    }
}

fn in_each_theme(shown: &mut Shown, name: &str) {
    for mode in ["dark", "light"] {
        appearance(shown, mode, "full");
        for _ in 0..3 {
            shown.settle();
        }
        picture(shown, &format!("{name}-{mode}"));
    }
}

#[test]
fn the_picker_opens_on_the_effort_and_keeps_its_filters() {
    let name =
        "desktop::choices::model::pictures::the_picker_opens_on_the_effort_and_keeps_its_filters";
    on_a_window(name, |shown| {
        providers(shown);
        draft(shown, "claude", "Claude Code", "opus", "high");
        appearance(shown, "dark", "full");
        toggle(shown);
        assert!(on_picker(shown, |picker, _, _| picker.effort.is_some()));
        in_each_theme(shown, "effort");

        on_picker(shown, |picker, window, cx| picker.show_models(window, cx));
        let every = on_picker(shown, |picker, _, _| labels(picker));
        assert_eq!(every.len(), 7);
        assert!(every.contains(&"default/large".to_owned()));
        in_each_theme(shown, "models");

        // The column is there without a step to open it. Shift-Tab reaches its
        // last mark, the arrows walk up to Codex and the first mark holds them.
        press(shown, "shift-tab");
        for _ in 0..4 {
            press(shown, "up");
        }
        on_picker(shown, |picker, window, cx| {
            assert!(picker.column.contains_focused(window, cx));
        });
        press(shown, "space");
        let only = ["default/large", "default/mini"];
        assert_eq!(on_picker(shown, |picker, _, _| labels(picker)), only);
        in_each_theme(shown, "filter");
        toggle(shown);
        toggle(shown);
        on_picker(shown, |picker, window, cx| picker.show_models(window, cx));
        assert_eq!(on_picker(shown, |picker, _, _| labels(picker)), only);

        // Filters stack. A press on a mark leaves the keys with the search,
        // and so does turning every filter off.
        let searching = |shown: &mut Shown| {
            on_picker(shown, |picker, window, cx| {
                picker.search.focus_handle(cx).contains_focused(window, cx)
            })
        };
        assert!(searching(shown));
        let claude = on_picker(shown, |picker, _, _| {
            // The four marks stand 32 px apart in the middle of the card's left side.
            let list = picker.list.viewport_bounds();
            let card =
                Bounds::from_corners(list.origin - point(px(0.), px(37.)), list.bottom_right());
            point(card.left() - px(23.), card.center().y - px(16.))
        });
        click(shown, claude);
        assert_eq!(on_picker(shown, |picker, _, _| labels(picker)).len(), 5);
        assert!(searching(shown));
        on_picker(shown, |picker, window, cx| picker.clear_filters(window, cx));
        assert_eq!(on_picker(shown, |picker, _, _| labels(picker)), every);
        assert!(searching(shown));
    });
}

#[test]
fn a_started_session_lists_only_its_provider() {
    let name = "desktop::choices::model::pictures::a_started_session_lists_only_its_provider";
    on_a_window(name, |shown| {
        providers(shown);
        shown.event(json!({
            "kind":"providerCheckChanged",
            "check":check("codex", "Codex", json!([model("test", "Codex Large", &FIVE)]))
        }));
        shown.work(4_000_000_000_000);
        appearance(shown, "dark", "full");
        toggle(shown);
        on_picker(shown, |picker, window, cx| picker.show_models(window, cx));
        on_picker(shown, |picker, _, cx| {
            assert_eq!(labels(picker), ["codex/test"]);
            assert!(picker.provider_filter(Palette::current(cx), cx).is_none());
        });
        in_each_theme(shown, "started");
    });
}

#[test]
fn a_new_level_makes_the_current_flow_for_a_moment() {
    let name = "desktop::choices::model::pictures::a_new_level_makes_the_current_flow_for_a_moment";
    on_a_window(name, |shown| {
        // A Session, because New session has a scene that moves.
        shown.event(json!({
            "kind":"providerCheckChanged", "check":check("codex", "Codex", codex())
        }));
        shown.work(4_000_000_000_000);
        let level = |effort: &str| {
            json!({"kind":"sessionChanged", "session":{
                "id":"one", "title":"One", "workspace":"/test", "provider":"codex",
                "providerInstance":"codex", "createdAtMs":1, "lastActivityAtMs":1,
                "latestTurnStatus":"working", "pendingRequests":0,
                "latestModelSelection":{"provider":"codex", "model":"large", "effort":effort}
            }})
        };
        let window = shown.window.into();
        for (motion, flows) in [("full", true), ("reduced", false)] {
            appearance(shown, "light", motion);
            shown.event(level("high"));
            toggle(shown);
            assert!(on_picker(shown, |picker, _, _| picker.effort.is_some()));
            for _ in 0..12 {
                shown.settle();
            }
            shown.apply(level("ultra"));
            let drawn = shown.read(|this, _| this.render_count);
            let mut pictures = vec![shown.cx.capture_screenshot(window).unwrap()];
            for _ in 0..current::FLOW_FRAMES + 8 {
                shown.cx.advance_clock(current::FRAME);
                shown.cx.run_until_parked();
                pictures.push(shown.cx.capture_screenshot(window).unwrap());
            }
            let moved = pictures.windows(2).filter(|two| two[0] != two[1]).count();
            if flows {
                assert!(
                    (6..=current::FLOW_FRAMES).contains(&moved),
                    "moved {moved} times"
                );
            } else {
                assert_eq!(moved, 0);
            }
            // The glyphs change in the last frame, and nothing is drawn again.
            assert_eq!(shown.read(|this, _| this.render_count), drawn);
            toggle(shown);
        }
    });
}

#[test]
fn the_last_of_many_models_is_in_sight_when_the_cursor_wraps_to_it() {
    let name = "desktop::choices::model::pictures::the_last_of_many_models_is_in_sight_when_the_cursor_wraps_to_it";
    on_a_window(name, |shown| {
        providers(shown);
        let many: Vec<_> = (0..400)
            .map(|n| model(&format!("m{n}"), &format!("Model {n}"), &[]))
            .collect();
        let check = check("opencode", "OpenCode", json!(many));
        shown.event(json!({"kind":"providerCheckChanged", "check":check}));
        draft(shown, "default", "Codex", "large", "high");
        toggle(shown);
        on_picker(shown, |picker, window, cx| picker.show_models(window, cx));
        press(shown, "up");
        on_picker(shown, |picker, _, _| {
            assert_eq!(picker.cursor, picker.rows.len() - 1);
            let view = picker.list.viewport_bounds();
            let row = picker.list.bounds_for_item(picker.cursor).unwrap();
            assert!(row.top() >= view.top() && row.bottom() <= view.bottom() + px(1.));
        });
    });
}

#[test]
fn every_level_in_pictures() {
    on_a_window(
        "desktop::choices::model::pictures::every_level_in_pictures",
        |shown| {
            if std::env::var_os("BYTEBITE_CODE_NOTICE_PICTURES").is_none() {
                return;
            }
            providers(shown);
            for level in ["low", "medium", "xhigh", "max", "ultra", "persistent"] {
                draft(shown, "default", "Codex", "large", level);
                toggle(shown);
                in_each_theme(shown, &format!("level-{level}"));
                toggle(shown);
            }
        },
    );
}

fn settings(shown: &mut Shown, instance: &str) {
    shown.act(|this, window, cx| {
        if !this.state(cx).settings {
            this.show_settings(true, window, cx);
        }
        this.preferences.update(cx, |view, cx| {
            view.open_models(instance, window, cx);
        });
    });
    for _ in 0..3 {
        shown.settle();
    }
}

#[test]
fn a_hidden_model_leaves_the_list() {
    on_a_window(
        "desktop::choices::model::pictures::a_hidden_model_leaves_the_list",
        |shown| {
            providers(shown);
            let model = |source: &str, name: String| {
                let id = format!("{source}/{name}");
                json!({"id":id, "label":id, "efforts":[], "isDefault":false, "defaultEffort":"",
                "source":source})
            };
            let few: Vec<_> = ["glm-5.4", "kimi-k3.1-pro", "qwen4-max", "hy4", "step-5"]
                .map(|name| model("opencode-go", name.into()))
                .into_iter()
                .chain(["flint-v1.1-free", "hy4-flash-free"].map(|n| model("opencode", n.into())))
                .collect();
            let many: Vec<_> = few
                .iter()
                .cloned()
                .chain((0..600).map(|n| model("openrouter", format!("model-{n}"))))
                .collect();
            shown.act(|this, window, cx| this.show_settings(true, window, cx));
            in_each_theme(shown, "providers");
            for (name, models) in [("few", few), ("many", many)] {
                let check = check("opencode", "OpenCode", json!(models));
                shown.event(json!({"kind":"providerCheckChanged", "check":check}));
                settings(shown, "opencode");
                in_each_theme(shown, &format!("shown-{name}"));
            }
            let hidden = json!({"models":["opencode-go/glm-5.4"], "sources":["openrouter"]});
            shown.event(json!({
                "kind":"settingChanged",
                "setting":{"key":"providers.hiddenModels.opencode", "value":hidden}
            }));
            in_each_theme(shown, "shown-hidden");
            shown.act(|this, window, cx| this.show_settings(true, window, cx));
            draft(shown, "claude", "Claude Code", "haiku", "");
            toggle(shown);
            let listed = on_picker(shown, |picker, _, _| labels(picker));
            assert!(listed.contains(&"opencode/opencode-go/kimi-k3.1-pro".into()));
            assert!(
                !listed
                    .iter()
                    .any(|m| m.contains("glm-5.4") || m.contains("openrouter"))
            );
        },
    );
}

#[test]
fn a_chosen_model_leads_to_its_effort_with_the_keyboard_on_it() {
    let name = "desktop::choices::model::pictures::a_chosen_model_leads_to_its_effort_with_the_keyboard_on_it";
    on_a_window(name, |shown| {
        providers(shown);
        appearance(shown, "dark", "full");
        draft(shown, "claude", "Claude Code", "haiku", "");
        toggle(shown);
        // Without an effort to set it opens on the list.
        on_picker(shown, |picker, _, cx| {
            assert!(picker.effort.is_none());
            let other = Target {
                instance: "default".into(),
                model: "large".into(),
            };
            picker.pick_model(&other, cx);
            assert_eq!(picker.target, Some(other));
        });
        // The engine of the test refuses the folder, which does not exist, and
        // its check says so. Show what it answers where the folder exists.
        providers(shown);
        draft(shown, "default", "Codex", "large", "high");
        on_picker(shown, |picker, window, _| {
            assert!(picker.effort.as_ref().unwrap().has_mark(window));
        });
        in_each_theme(shown, "chosen");
    });
}
