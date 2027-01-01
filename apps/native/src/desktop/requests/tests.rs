#[cfg(feature = "driver")]
use super::Submission;
use super::{Child, Command, EngineEvent, EngineUpdate, Responses, SessionControl};
#[cfg(feature = "driver")]
use gpui::AppContext as _;
use serde_json::json;

fn control(session: &str, parent: Option<&str>) -> SessionControl {
    let text = json!({"preview":"test","complete":true,"byteLength":"4","textRef":{"id":"f","revision":"1"}});
    serde_json::from_value(json!({
        "epoch":"engine","sequence":10,"sessionId":session,"runtimePresent":true,
        "summary":{
            "id":session,"title":session,"workspace":"/test","provider":"test","providerInstance":"test",
            "createdAtMs":0,"lastActivityAtMs":0,"latestTurnStatus":"working",
            "latestModelSelection":{"provider":"test","model":"test"},"pendingRequests":1,
            "delegatedBy":parent.map(|id|json!({"parentSessionId":id,"taskId":"task"}))
        },
        "latestTurn":{
            "id":"turn","sessionId":session,"position":0,"origin":"user","status":"working","startedAtMs":1,
            "modelProvider":text,"modelId":text,"runtimeMode":text,
            "itemCount":1,"requestCount":1,"noticeCount":0,"planCount":0,
            "hasUnfinishedContent":true,"hasUnfinishedMessageContent":true
        },
        "pendingRequests":[{
            "id":"request","turnId":"turn","providerReference":"provider",
            "title":"Approve","subject":"operation","isCommand":false,"reason":"","scope":"",
            "details":"","options":[{"id":"yes","label":"Allow","detail":""}],
            "status":"pending","responseSubmitted":false,"uncertain":false
        }]
    })).unwrap()
}

fn child_link(child: &str) -> Option<Vec<bytebite_code_contracts::ChildRequests>> {
    Some(vec![bytebite_code_contracts::ChildRequests {
        session_id: child.to_owned(),
        item_id: "entry".into(),
        requests: 1,
        questions: 0,
    }])
}

#[::core::prelude::v1::test]
fn approval_targets_its_actual_owner_even_with_identical_request_ids() {
    let mut responses = Responses::default();
    let mut root = control("root", None);
    root.summary.child_requests = child_link("child");
    let mut child = control("child", Some("root"));
    child.summary.child_requests = child_link("leaf");
    let leaf = control("leaf", Some("child"));
    responses
        .children
        .insert("child".into(), Child::Ready(Box::new(child)));
    responses
        .children
        .insert("leaf".into(), Child::Ready(Box::new(leaf)));
    let dock = responses.dock(&root);
    assert_eq!(dock.targets.len(), 3);
    let target = dock
        .targets
        .iter()
        .find(|t| t.title.as_deref() == Some("leaf"))
        .unwrap();
    assert!(
        matches!(target.command("command".into(),Some("yes".into()),None),Some(Command::AnswerRequest{session_id,request_id,..}) if session_id=="leaf" && request_id=="request")
    );
    assert!(
        target
            .command("command".into(), Some("unknown".into()), None)
            .is_none()
    );
    root.summary.child_requests = child_link("leaf");
    assert!(!responses.dock(&root).targets.contains(target));
}

#[cfg(feature = "driver")]
fn activity(sequence: u32) -> EngineEvent {
    let mut session = control("child", Some("root")).summary;
    session.last_activity_at_ms = f64::from(sequence);
    EngineEvent {
        sequence,
        update: EngineUpdate::SessionChanged { session },
    }
}

#[cfg(feature = "driver")]
#[gpui::test]
fn a_card_of_a_working_child_draws_again_when_its_read_goes_stale(cx: &mut gpui::TestAppContext) {
    let mut root = control("root", None);
    root.summary.child_requests = child_link("child");
    let responses = cx.new(|_| {
        let mut responses = Responses::default();
        let child = Child::Ready(Box::new(control("child", Some("root"))));
        responses.children.insert("child".into(), child);
        responses
    });
    let draws = std::rc::Rc::new(std::cell::Cell::new(0));
    let counted = draws.clone();
    cx.update(|cx| {
        cx.observe(&responses, move |_, _| counted.set(counted.get() + 1))
            .detach();
    });
    let mut observe = |sequence| {
        responses.update(cx, |responses, cx| {
            responses.observe(&activity(sequence), cx);
        });
        cx.run_until_parked();
        let missing = responses.read_with(cx, |responses, _| responses.dock(&root).missing);
        (draws.take(), missing)
    };
    // The read already covers this one.
    assert_eq!(observe(10), (0, vec![]));
    assert_eq!(observe(11), (1, vec!["child".to_owned()]));
    // Nothing is held any more, so later activity asks for no frame.
    assert_eq!(observe(12), (0, vec!["child".to_owned()]));
}

#[cfg(feature = "driver")]
#[gpui::test]
fn late_child_read_cannot_restore_an_outdated_approval(cx: &mut gpui::TestAppContext) {
    let responses = cx.new(|_| Responses::default());
    responses.update(cx, late_child_read);
}

#[cfg(feature = "driver")]
fn late_child_read(responses: &mut Responses, cx: &mut gpui::Context<Responses>) {
    let mut root = control("root", None);
    root.summary.child_requests = child_link("child");
    responses.children.insert(
        "child".into(),
        Child::Loading {
            token: "read".into(),
            through: 9,
        },
    );
    responses.observe(&activity(11), cx);
    responses.finish(
        "child".into(),
        "read",
        "engine",
        Some(control("child", Some("root"))),
    );
    let dock = responses.dock(&root);
    assert_eq!(dock.targets.len(), 1);
    assert_eq!(dock.missing, ["child"]);
}

#[cfg(feature = "driver")]
#[gpui::test]
fn typed_answer_survives_navigation_and_stream_gap_only_for_the_same_prompt(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    cx.add_empty_window().update(|window,cx|{
        let mut session=control("one",None);
        session.pending_requests[0].question=Some(serde_json::from_value(json!({"questions":[{
            "id":"q","prompt":"Which branch?","options":[],"multiSelect":false,"allowFreeText":true,"optional":false
        }]})).unwrap());
        let mut responses=Responses::default();
        let target=responses.dock(&session).targets.remove(0);
        responses.prepare(target.clone(),&session.session_id, session.sequence, window, cx);
        responses.forms[&target.key].editors[0].as_ref().unwrap().update(cx,|editor,cx|editor.set_value("topic",window,cx));
        let mut other=control("two",None);
        other.pending_requests=session.pending_requests.clone();
        let second=responses.dock(&other).targets.remove(0);
        responses.prepare(second.clone(),&other.session_id, other.sequence, window, cx);
        assert_eq!(responses.forms[&second.key].answers(cx).unwrap()[0].text,"");
        responses.reconnect("engine");
        session.sequence+=1;
        responses.reconcile(&session);
        responses.prepare(target.clone(),&session.session_id, session.sequence, window, cx);
        let answers=responses.forms[&target.key].answers(cx);
        assert!(matches!(target.command("cmd".into(),None,answers),Some(Command::AnswerQuestion{session_id,answers,..}) if session_id=="one" && answers[0].text=="topic"));
        let command=target.command("cmd".into(),None,responses.forms[&target.key].answers(cx)).unwrap();
        responses.forms.get_mut(&target.key).unwrap().submitted=Some(Submission{
            command:Box::new(command.clone()),unconfirmed:false
        });
        responses.receipt("unrelated",&Err("lost".into()));
        assert!(responses.forms[&target.key].submitted.as_ref().unwrap().retry().is_none());
        responses.receipt("cmd",&Err("lost".into()));
        responses.reconnect("engine");
        assert_eq!(responses.forms[&target.key].submitted.as_ref().unwrap().retry(),Some(&command));
        session.pending_requests[0].question.as_mut().unwrap().questions[0].prompt="Which directory?".into();
        responses.reconcile(&session);
        let revised=responses.dock(&session).targets.remove(0);
        responses.prepare(revised.clone(),&session.session_id, session.sequence, window, cx);
        assert_eq!(responses.forms[&revised.key].answers(cx).unwrap()[0].text,"");
        responses.reconnect("restarted");
        assert!(responses.forms.is_empty());
    });
}

#[cfg(feature = "driver")]
#[gpui::test]
fn submitted_text_marks_unvisited_steps_by_question_id(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    cx.add_empty_window().update(|window, cx| {
        let mut session = control("one", None);
        let question = |id| {
            json!({
                "id":id, "prompt":"Which branch?", "options":[],
                "multiSelect":false, "allowFreeText":true, "optional":true
            })
        };
        session.pending_requests[0].question = Some(
            serde_json::from_value(json!({
                "questions":[question("first"), question("blank"), question("last")],
                "answers":[
                    {"questionId":"last", "optionIds":[], "text":"topic"},
                    {"questionId":"first", "optionIds":[], "text":""},
                    {"questionId":"blank", "optionIds":[], "text":"  "}
                ]
            }))
            .unwrap(),
        );
        let mut responses = Responses::default();
        let target = responses.dock(&session).targets.remove(0);
        responses.prepare(
            target.clone(),
            &session.session_id,
            session.sequence,
            window,
            cx,
        );
        let form = responses.forms.get_mut(&target.key).unwrap();
        assert!(!form.answered(0, cx));
        assert!(!form.answered(1, cx));
        assert!(form.answered(2, cx));
        assert!(form.editors[2].is_none());
        form.ensure_editor(2, window, cx);
        let editor = form.editors[2].as_ref().unwrap().read(cx);
        assert_eq!(editor.value().as_ref(), "topic");
        assert!(form.answered(2, cx));
    });
}

#[cfg(feature = "driver")]
#[gpui::test]
fn large_local_group_preserves_early_text_until_the_last_required_answer(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    cx.add_empty_window().update(|window, cx| {
        let mut session = control("one", None);
        let questions = (0..129)
            .map(|i| {
                json!({
                    "id":format!("q{i}"), "prompt":"Which branch?", "options":[],
                    "multiSelect":false, "allowFreeText":true, "optional":i != 0 && i != 128
                })
            })
            .collect::<Vec<_>>();
        session.pending_requests[0].question =
            Some(serde_json::from_value(json!({"questions":questions})).unwrap());
        let mut responses = Responses::default();
        let target = responses.dock(&session).targets.remove(0);
        responses.prepare(
            target.clone(),
            &session.session_id,
            session.sequence,
            window,
            cx,
        );
        let form = responses.forms.get_mut(&target.key).unwrap();
        let text = "é".repeat(32_768) + "!";
        form.editors[0].as_ref().unwrap().update(cx, |editor, cx| {
            editor.set_value(text.clone(), window, cx);
        });
        assert!(
            target
                .command("cmd".into(), None, form.answers(cx))
                .is_none()
        );
        form.ensure_editor(128, window, cx);
        form.editors[128]
            .as_ref()
            .unwrap()
            .update(cx, |editor, cx| {
                editor.set_value("last", window, cx);
            });
        let Some(Command::AnswerQuestion { answers, .. }) =
            target.command("cmd".into(), None, form.answers(cx))
        else {
            panic!("complete local group rejected");
        };
        assert_eq!(answers.len(), 129);
        assert_eq!(answers[0].text, text);
        for (i, answer) in answers.iter().enumerate() {
            assert_eq!(answer.question_id, format!("q{i}"));
            if (1..128).contains(&i) {
                assert!(answer.text.is_empty() && answer.option_ids.is_empty());
            }
        }
        assert_eq!(answers[128].text, "last");
    });
}

#[::core::prelude::v1::test]
fn local_multi_select_keeps_the_selection_order_and_rejects_stale_or_duplicate_ids() {
    use bytebite_code_contracts::QuestionAnswer;
    let ids = (0..257).map(|n| format!("id-{n}")).collect::<Vec<_>>();
    let options = ids
        .iter()
        .map(|id| json!({"id":id,"label":id}))
        .collect::<Vec<_>>();
    let mut session = control("one", None);
    session.pending_requests[0].question = Some(
        serde_json::from_value(json!({"questions":[{
            "id":"q", "prompt":"Which?", "options":options,
            "multiSelect":true, "allowFreeText":false, "optional":false
        }]}))
        .unwrap(),
    );
    let target = Responses::default().dock(&session).targets.remove(0);
    let mut answer = QuestionAnswer {
        question_id: "q".into(),
        option_ids: ids.into_iter().rev().collect(),
        text: String::new(),
    };
    let command = |a| target.command("cmd".into(), None, Some(vec![a]));
    assert!(matches!(
        command(answer.clone()),
        Some(Command::AnswerQuestion { answers, .. }) if answers == [answer.clone()]
    ));
    answer.option_ids[0] = "id-0".into();
    assert!(command(answer.clone()).is_none());
    answer.option_ids[0] = "removed".into();
    assert!(command(answer).is_none());
}

#[cfg(all(feature = "driver", target_os = "macos"))]
#[test]
fn a_new_question_only_takes_focus_from_its_empty_composer() {
    use crate::desktop::test_window::on_a_window;
    use gpui::Focusable as _;
    let name = "desktop::requests::controls::tests::a_new_question_only_takes_focus_from_its_empty_composer";
    on_a_window(name, |shown| {
        shown.work(4_000_000_000_000);
        for (id, text, own_focus) in [
            ("filled", "writing", true),
            ("elsewhere", "", false),
            ("empty", "", true),
        ] {
            shown.act(|this, w, cx| {
                let key = this.state(cx).active;
                if !own_focus {
                    let other = this.make_tab(None, w, cx).unwrap();
                    this.tabs[&other]
                        .read(cx)
                        .input
                        .focus_handle(cx)
                        .focus(w, cx);
                }
                this.tabs[&key].update(cx, |tab, cx| {
                    tab.draft.text = text.into();
                    tab.input.update(cx, |input, cx| {
                        input.set_value(text, w, cx);
                        if own_focus {
                            input.focus(w, cx);
                        }
                    });
                    let mut request = control("one", None).pending_requests.remove(0);
                    request.id = id.into();
                    request.question = Some(
                        serde_json::from_value(json!({"questions":[{
                            "id":"q","prompt":"Which branch?","options":[],"multiSelect":false,
                            "allowFreeText":true,"optional":false
                        }]}))
                        .unwrap(),
                    );
                    let control = &mut tab.history.as_mut().unwrap().control;
                    control.summary.pending_requests = 1;
                    control.pending_requests = vec![request];
                    tab.changed(cx);
                });
            });
            shown.act(|this, w, cx| {
                let tab = this.tabs[&this.state(cx).active].read(cx);
                let card = tab.driver_question(w, cx).unwrap();
                assert_eq!(
                    card.focused_card.is_some(),
                    own_focus && text.is_empty(),
                    "{id}"
                );
                assert_eq!(
                    tab.input.focus_handle(cx).is_focused(w),
                    own_focus && !text.is_empty()
                );
            });
        }
    });
}
