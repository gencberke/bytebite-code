#[cfg(feature = "driver")]
use super::Submission;
use super::{Child, Command, EngineEvent, EngineUpdate, Responses, SessionControl};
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

#[::core::prelude::v1::test]
fn late_child_read_cannot_restore_an_outdated_approval() {
    let mut responses = Responses::default();
    let mut root = control("root", None);
    root.summary.child_requests = child_link("child");
    responses.children.insert(
        "child".into(),
        Child::Loading {
            token: "read".into(),
            through: 9,
        },
    );
    responses.observe(&EngineEvent {
        sequence: 11,
        update: EngineUpdate::SessionChanged {
            session: control("child", Some("root")).summary,
        },
    });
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
        responses.prepare(target.clone(),&session,window,cx);
        responses.forms[&target.key].editors[0].as_ref().unwrap().update(cx,|editor,cx|editor.set_value("topic",window,cx));
        let mut other=control("two",None);
        other.pending_requests=session.pending_requests.clone();
        let second=responses.dock(&other).targets.remove(0);
        responses.prepare(second.clone(),&other,window,cx);
        assert_eq!(responses.forms[&second.key].answers(cx).unwrap()[0].text,"");
        responses.reconnect("engine");
        session.sequence+=1;
        responses.reconcile(&session);
        responses.prepare(target.clone(),&session,window,cx);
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
        responses.prepare(revised.clone(),&session,window,cx);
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
        responses.prepare(target.clone(), &session, window, cx);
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
