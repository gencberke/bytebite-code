//! The notices and cards of a conversation in the whole window. Set
//! `BYTEBITE_CODE_NOTICE_PICTURES` to a folder to keep a picture of each.
use super::proposal::{Outcome, ProposalCard, SignIn};
use super::*;
use crate::desktop::test_window::{Shown, on_a_window};
// The gpui glob otherwise shadows the standard test attribute.
use ::core::prelude::v1::test;
use serde_json::{Value, json};

pub(in crate::desktop) fn value(text: &str, id: &str) -> Value {
    json!({
        "preview":text, "complete":true, "byteLength":text.len().to_string(),
        "textRef":{"id":id, "revision":"1"}
    })
}

pub(in crate::desktop) fn item(id: &str, kind: &str, text: &str) -> Value {
    json!({
        "id":id, "sessionId":"one", "turnId":"turn", "position":1, "kind":kind,
        "completed":true, "createdAtMs":1, "text":value(text, id)
    })
}

fn merge(value: &mut Value, more: Value) {
    for (key, field) in more.as_object().unwrap() {
        value[key] = field.clone();
    }
}

/// Shows one Turn that has ended. `offers` is merged into the snapshot.
pub(in crate::desktop) fn show(
    shown: &mut Shown,
    turn: Value,
    summary: Value,
    items: Vec<Value>,
    restart: Value,
) {
    let mut session = json!({
        "id":"one", "title":"One", "workspace":"/test", "provider":"codex",
        "providerInstance":"codex", "createdAtMs":1, "lastActivityAtMs":1,
        "latestTurnStatus":turn["status"], "pendingRequests":0,
        "latestModelSelection":{"provider":"codex", "model":"test"}
    });
    merge(&mut session, summary);
    let mut full = json!({
        "id":"turn", "sessionId":"one", "position":1, "origin":"user", "startedAtMs":1,
        "settledAtMs":2, "modelProvider":value("test", "a"), "modelId":value("test", "b"),
        "runtimeMode":value("test", "c"), "itemCount":items.len(), "requestCount":0,
        "noticeCount":0, "planCount":0, "hasUnfinishedContent":false,
        "hasUnfinishedMessageContent":false
    });
    merge(&mut full, turn);
    shown.event(json!({"kind":"sessionChanged", "session":session}));
    shown.act(|this, window, cx| {
        let restart: Option<bytebite_code_contracts::RestartContinuation> =
            serde_json::from_value(restart).unwrap();
        this.model.update(cx, |model, _| {
            model.snapshot.restart_continuations = restart.iter().cloned().collect();
        });
        let snapshot = &this.model.read(cx).snapshot;
        let control = json!({
            "epoch":snapshot.epoch, "sequence":snapshot.sequence, "sessionId":"one",
            "summary":session, "latestTurn":full, "runtimePresent":false, "pendingRequests":[],
            "restartContinuation":restart
        });
        let mut items: Vec<HistoryItem> = items
            .into_iter()
            .map(|item| serde_json::from_value(item).unwrap())
            .collect();
        let first = items.remove(0);
        let mut history = History::fixture(
            serde_json::from_value(control).unwrap(),
            serde_json::from_value(full).unwrap(),
            first,
        );
        history.items.get_mut("turn").unwrap().append(&mut items);
        let active = this.state(cx).active;
        this.tabs[&active].update(cx, |tab, cx| {
            tab.session = Some("one".into());
            tab.list.reset(1);
            tab.history = Some(history);
            cx.notify();
        });
        this.sync_surface(window, cx);
    });
    for _ in 0..4 {
        shown.settle();
    }
}

pub(in crate::desktop) fn picture(shown: &mut Shown, name: &str) {
    if let Some(folder) = std::env::var_os("BYTEBITE_CODE_NOTICE_PICTURES") {
        let image = shown.cx.capture_screenshot(shown.window.into()).unwrap();
        let path = std::path::PathBuf::from(folder).join(format!("{name}.png"));
        image.save(path).unwrap();
    }
}

fn drawn(shown: &mut Shown) -> u64 {
    shown.read(|this, cx| {
        let tab = this.tabs[&this.state(cx).active].read(cx);
        tab.body.read(cx).renders
    })
}

#[test]
fn a_text_has_a_control_only_where_it_is_cut() {
    let name = "desktop::conversation::notices::states::a_text_has_a_control_only_where_it_is_cut";
    on_a_window(name, |shown| {
        let plan = |lines: usize| ["Step one."].repeat(lines).join("\n\n");
        let cases = [
            // By length alone, the first would be cut without a control and the
            // second would have a control with nothing to show.
            ("wide", "userMessage", "WMWM ".repeat(118), Some(true)),
            ("narrow", "userMessage", "i ".repeat(310), Some(false)),
            ("lines", "userMessage", "- A line.\n".repeat(20), None),
            ("plan", "plan", plan(20), None),
            (
                "headed",
                "plan",
                format!("# Plan\n{}", "\n".repeat(12)),
                Some(false),
            ),
        ];
        for (id, kind, text, differs) in cases {
            let message = item(id, kind, &text);
            let reply = item("reply", "assistantMessage", "A reply.");
            let mut turn = json!({"status":"completed"});
            if kind == "userMessage" {
                turn["userMessage"] = message.clone();
            }
            show(shown, turn, json!({}), vec![message, reply], Value::Null);
            picture(shown, &format!("fold-{id}"));
            let found = shown.read(|this, cx| {
                let tab = this.tabs[&this.state(cx).active].read(cx);
                let kind = if kind == "plan" { "plan" } else { "user" };
                let id = format!("{kind}-{}-{id}", tab.key);
                tab.conversation.folds.get(&id).copied()
            });
            assert_eq!(found, differs, "{id}");
            // One correction, and then the transcript rests.
            let before = drawn(shown);
            shown.settle();
            assert_eq!(drawn(shown), before, "{id}");
        }
    });
}

#[test]
fn notices_rest_after_their_first_frame() {
    let name = "desktop::conversation::notices::states::notices_rest_after_their_first_frame";
    on_a_window(name, |shown| {
        let user = item("user", "userMessage", "Acceptance flow");
        let now = chrono::Utc::now().timestamp_millis() as f64;
        let error = value("The sandbox refused the command.", "error");
        let reason = "The previous turn was interrupted. Its work may have taken effect.";
        let offer = |can: bool, at: Option<f64>| {
            let mut offer = json!({
                "sessionId":"one", "turnId":"turn", "reason":reason, "canContinue":can
            });
            if let Some(at) = at {
                offer["autoContinueAt"] = json!(at);
            }
            offer
        };
        let limited = |more: Value| {
            let mut limit = json!({"turnId":"turn"});
            merge(&mut limit, more);
            json!({"limit":limit})
        };
        let stopped = json!({"status":"interrupted"});
        let limit = json!({"status":"failed", "error":error, "limit":{"resetsAtMs":now + 7.2e6}});
        let quiet = json!({});
        let cases = [
            (
                "failed",
                json!({"status":"failed", "error":error, "failureDetail":"exit code 1"}),
                quiet.clone(),
                Value::Null,
            ),
            ("restart", stopped.clone(), quiet.clone(), offer(true, None)),
            (
                "restart-automatic",
                stopped,
                quiet.clone(),
                offer(true, Some(now + 6e7)),
            ),
            (
                "limit",
                limit.clone(),
                limited(json!({"resetsAtMs":now + 7.2e6})),
                Value::Null,
            ),
            (
                "limit-armed",
                limit.clone(),
                limited(json!({"resetsAtMs":now + 7.2e6, "autoResumeAtMs":now + 7.2e6})),
                Value::Null,
            ),
            ("limit-past", limit, quiet.clone(), Value::Null),
        ];
        for (id, mut turn, summary, restart) in cases {
            turn["userMessage"] = user.clone();
            show(shown, turn, summary, vec![user.clone()], restart);
            picture(shown, id);
            let before = drawn(shown);
            shown.settle();
            assert_eq!(drawn(shown), before, "{id}");
        }
        // Another agent asked, and the model changed on the way.
        let mut sent = item("sent", "userMessage", "Please review the last change.");
        sent["senderSessionId"] = json!("one");
        let notice = item("notice", "notice", "The model changed to test-2.");
        let turn = json!({"status":"completed", "userMessage":sent, "noticeCount":1});
        show(shown, turn, quiet, vec![sent, notice], Value::Null);
        picture(shown, "sender");
    });
}

/// A profile file with these servers, each with an address of its own.
fn files(servers: &[(&str, &str, Option<&str>)]) -> Vec<bytebite_code_contracts::ExtensionFile> {
    let entries: Vec<_> = servers
        .iter()
        .map(|(name, url, service)| {
            json!({
                "kind":"mcpServer", "name":name, "plain":true, "enabled":true, "service":service,
                "endpoint":bytebite_code_provider::extensions::endpoint(url)
            })
        })
        .collect();
    let mut files: Vec<bytebite_code_contracts::ExtensionFile> = serde_json::from_value(json!([{
        "id":"profile", "instances":["default"], "source":"config.toml", "writer":"codex",
        "revision":"r", "owners":[], "library":false, "entries":entries
    }]))
    .unwrap();
    for (entry, server) in files[0].entries.iter_mut().zip(servers) {
        entry.address = Some(server.1.to_owned());
    }
    files
}

const DOCS: &str = "https://docs.invalid/mcp";

fn open_session(shown: &mut Shown) {
    let user = item("user", "userMessage", "Acceptance flow");
    let turn = json!({"status":"completed", "userMessage":user});
    show(shown, turn, json!({}), vec![user], Value::Null);
}

/// The agent asks, and the card reads these servers instead of the ones on
/// the computer.
fn propose(
    shown: &mut Shown,
    id: &str,
    change: Value,
    servers: &[(&str, &str, Option<&str>)],
) -> Entity<ProposalCard> {
    shown.event(json!({
        "kind":"extensionProposalChanged", "sessionId":"one", "proposal":{
            "id":id, "sessionId":"one", "providerInstance":"default",
            "reason":"The task needs the docs of this library.", "change":change
        }
    }));
    let card = card(shown).unwrap();
    read(shown, &card, servers);
    card
}

fn read(shown: &mut Shown, card: &Entity<ProposalCard>, servers: &[(&str, &str, Option<&str>)]) {
    shown.cx.update(|cx| {
        card.update(cx, |card, cx| {
            card.show_files(files(servers), vec!["default".into()], cx)
        });
    });
    shown.settle();
}

fn card(shown: &mut Shown) -> Option<Entity<ProposalCard>> {
    shown.read(|this, cx| this.attention.read(cx).proposals.get("one").cloned())
}

fn title(shown: &mut Shown, card: &Entity<ProposalCard>) -> String {
    shown
        .cx
        .update(|cx| card.update(cx, |card, cx| card.heading(cx)))
}

fn add(name: &str, url: &str) -> Value {
    json!({"kind":"addServer", "name":name, "url":url, "instances":["default"]})
}

fn change(name: &str, action: &str) -> Value {
    json!({
        "kind":"changeServer", "name":name, "action":action,
        "entries":[{"file":"profile", "name":name}]
    })
}

#[test]
fn an_extension_request_is_completed_in_its_card() {
    let name =
        "desktop::conversation::notices::states::an_extension_request_is_completed_in_its_card";
    on_a_window(name, |shown| {
        open_session(shown);
        let card = propose(shown, "first", add("library", DOCS), &[]);
        picture(shown, "extension-add");
        assert_eq!(title(shown, &card), "Codex wants to add library");
        for (outcome, name, expected) in [
            (Outcome::Saving, "adding", "Setting up library"),
            (
                Outcome::Failed("The file changed.".into()),
                "failed",
                "Some harnesses need attention",
            ),
            (Outcome::Added, "added", "library is added"),
        ] {
            let added = matches!(outcome, Outcome::Added);
            shown.cx.update(|cx| {
                card.update(cx, |card, cx| {
                    card.record("profile", outcome);
                    cx.notify();
                })
            });
            if added {
                read(
                    shown,
                    &card,
                    &[("library--bb-0123456789abcdef", DOCS, None)],
                );
            }
            shown.settle();
            picture(shown, &format!("extension-{name}"));
            assert_eq!(title(shown, &card), expected);
        }
        // A saved server offers the sign-in of its harness.
        for (state, name) in [
            (SignIn::Waiting { _task: None }, "waiting"),
            (SignIn::Failed("The browser was closed.".into()), "refused"),
            (SignIn::Done, "signed-in"),
        ] {
            shown
                .cx
                .update(|cx| card.update(cx, |card, cx| card.show_sign_in(state, cx)));
            shown.settle();
            picture(shown, &format!("extension-{name}"));
        }
        // The directory gives the name, the mark and whether it has accounts.
        let linear = add("linear", "https://mcp.linear.app/mcp");
        let card = propose(shown, "listed", linear, &[]);
        picture(shown, "extension-listed");
        assert_eq!(title(shown, &card), "Codex wants to add Linear");
        // It is on already, so nothing is left to apply.
        propose(
            shown,
            "third",
            change("docs", "turnOn"),
            &[("docs", DOCS, None)],
        );
        picture(shown, "extension-gone");
        shown.event(json!({
            "kind":"extensionProposalChanged", "sessionId":"one", "proposal":null
        }));
        assert!(self::card(shown).is_none());
    });
}

#[test]
fn a_card_outlives_a_history_that_is_read_again_but_not_its_tab() {
    let name = "desktop::conversation::notices::states::a_card_outlives_a_history_that_is_read_again_but_not_its_tab";
    on_a_window(name, |shown| {
        open_session(shown);
        let first = propose(shown, "first", add("library", DOCS), &[]);
        let replace = |shown: &mut Shown, history: Option<History>| {
            let mut old = None;
            shown.act(|this, _, cx| {
                let active = this.state(cx).active;
                this.tabs[&active].update(cx, |tab, cx| {
                    old = std::mem::replace(&mut tab.history, history);
                    cx.notify();
                });
                cx.notify();
            });
            old
        };
        let history = replace(shown, None);
        // The notices are drawn without a history, and the card stays.
        shown.act(|this, _, cx| {
            let active = this.state(cx).active;
            this.tabs[&active].update(cx, |tab, cx| assert!(tab.session_notices(cx).is_none()));
        });
        assert_eq!(card(shown).as_ref(), Some(&first));
        replace(shown, history);
        assert_eq!(card(shown).as_ref(), Some(&first));
        shown.act(|this, window, cx| {
            let active = this.state(cx).active;
            this.retire_tab(active, window, cx);
        });
        assert!(card(shown).is_none());
    });
}

#[test]
fn only_a_recognized_address_gets_the_name_of_the_directory() {
    let name = "desktop::conversation::notices::states::only_a_recognized_address_gets_the_name_of_the_directory";
    on_a_window(name, |shown| {
        open_session(shown);
        let remove = || change("linear", "remove");
        let other = [("linear", DOCS, None)];
        let card = propose(shown, "other", remove(), &other);
        picture(shown, "extension-remove");
        assert_eq!(title(shown, &card), "Codex wants to remove linear");
        let listed = [("linear", "https://mcp.linear.app/mcp", Some("linear"))];
        let card = propose(shown, "listed", remove(), &listed);
        picture(shown, "extension-remove-listed");
        assert_eq!(title(shown, &card), "Codex wants to remove Linear");
    });
}

#[test]
fn an_addition_that_took_effect_is_added_despite_its_error() {
    let name = "desktop::conversation::notices::states::an_addition_that_took_effect_is_added_despite_its_error";
    on_a_window(name, |shown| {
        open_session(shown);
        let card = propose(shown, "first", add("library", DOCS), &[]);
        shown.cx.update(|cx| {
            card.update(cx, |card, _| {
                card.record("profile", Outcome::Failed("It broke afterwards.".into()))
            })
        });
        // Another server under that name is not the one that was asked for.
        let other = (
            "library--bb-0123456789abcdef",
            "https://other.invalid/mcp",
            None,
        );
        read(shown, &card, &[other]);
        assert_eq!(title(shown, &card), "Some harnesses need attention");
        read(
            shown,
            &card,
            &[("library--bb-0123456789abcdef", DOCS, None)],
        );
        assert_eq!(title(shown, &card), "library is added");
    });
}
