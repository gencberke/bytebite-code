//! `send_message` against the real engine (GEN-301), on the scripted peers
//! of the agent call tests: Turns held working until released, a peer that
//! accepts guidance as a Codex Turn does, and one that does not.
use super::*;
use bytebite_code_contracts::agent_calls::{
    AgentAdmissionReason, AgentDelivery, AgentSend, AgentSendMode, SendMessageCall,
};
use bytebite_code_contracts::{MessageQueue, SteerStatus, ToolAction, ToolActionKind};

pub(super) fn send_call(
    session: &str,
    message: &str,
    mode: Option<AgentSendMode>,
) -> SendMessageCall {
    SendMessageCall {
        session_id: session.into(),
        message: message.into(),
        mode,
        request_id: None,
    }
}

impl Fixture {
    pub(super) async fn send(
        &self,
        token: &str,
        send: SendMessageCall,
    ) -> Result<AgentSend, AgentCallFailure> {
        match self.call(token, AgentCall::SendMessage(send)).await {
            Ok(Some(AgentReply::SendMessage(reply))) => Ok(reply),
            Ok(other) => panic!("unexpected answer {other:?}"),
            Err(failure) => Err(failure),
        }
    }

    fn queue(&self, session: &str) -> MessageQueue {
        self.engine
            .read_session_control(session)
            .unwrap()
            .summary
            .queue
    }

    /// The Session's saved Items, in order.
    pub(super) fn saved_items(&self, session: &str) -> Vec<Item> {
        let state = self.engine.0.lock_state().unwrap();
        state
            .store
            .as_ref()
            .unwrap()
            .load_history()
            .unwrap()
            .sessions
            .into_iter()
            .find(|saved| saved.id == session)
            .unwrap()
            .items
    }

    async fn received(&self, text: &str) {
        until(|| {
            self.script
                .prompts
                .lock()
                .unwrap()
                .iter()
                .any(|(_, prompt)| prompt == text)
        })
        .await;
    }
}

/// The saved user message with this text, and who sent it.
fn sent_by(items: &[Item], text: &str) -> Vec<Option<String>> {
    items
        .iter()
        .filter(|item| item.kind == ItemKind::UserMessage && item.text == text)
        .map(|item| item.sender_session_id.clone())
        .collect()
}

#[tokio::test]
async fn a_message_to_an_idle_session_starts_a_turn_with_its_sender_recorded() {
    let fixture = fixture();
    let (caller, token) = fixture.session("hold:caller").await;
    let target = fixture.start("target");
    fixture.settled(&target, 0).await;

    let sent = fixture
        .send(&token, send_call(&target, "started by an agent", None))
        .await
        .unwrap();
    assert_eq!(sent.delivery, AgentDelivery::Started);
    assert!(!sent.replayed && sent.held.is_none() && sent.steer.is_none());
    // The provider receives the literal text, nothing about the sender.
    fixture.received("started by an agent").await;
    fixture.settled(&target, 1).await;
    let control = fixture.engine.read_session_control(&target).unwrap();
    assert_eq!(control.latest_turn.unwrap().id, sent.turn_id.unwrap());
    let items = fixture.saved_items(&target);
    let message = items
        .iter()
        .find(|item| item.id == sent.message_id)
        .expect("the message is the Item the receipt names");
    assert_eq!(message.text, "started by an agent");
    assert_eq!(message.sender_session_id.as_deref(), Some(caller.as_str()));
    // The user's own messages name no sender.
    assert_eq!(sent_by(&items, "target"), [None]);

    // `queue` on an idle Session joins its queue, which starts it; the
    // started message still names its sender.
    let queued = fixture
        .send(
            &token,
            send_call(&target, "queued by an agent", Some(AgentSendMode::Queue)),
        )
        .await
        .unwrap();
    assert_eq!(queued.delivery, AgentDelivery::Queued);
    assert_eq!(queued.held, None);
    fixture.settled(&target, 2).await;
    assert_eq!(
        sent_by(&fixture.saved_items(&target), "queued by an agent"),
        [Some(caller.clone())]
    );

    // An idle Session has no Turn to steer.
    assert_eq!(
        code(
            fixture
                .send(
                    &token,
                    send_call(&target, "steer", Some(AgentSendMode::Steer))
                )
                .await
        ),
        AgentErrorCode::NotSteerable
    );
    fixture.script.release("hold:caller");
}

const RECIPROCAL_ASK: &str = "hold:ask again";
const RECIPROCAL_REPLY: &str = "hold:steerable answer again";

fn reciprocal_send(session: &str, text: &str, receipt: &str) -> SendMessageCall {
    SendMessageCall {
        request_id: Some(receipt.into()),
        ..send_call(session, text, None)
    }
}

/// Use the same Item shape as the adapters and persist it through normal ingestion.
fn record_tool(
    fixture: &Fixture,
    session: &str,
    kind: ItemKind,
    title: &str,
    action: Option<ToolAction>,
) {
    let turn = fixture
        .engine
        .read_session_control(session)
        .unwrap()
        .latest_turn
        .unwrap();
    fixture.engine.ingest(
        session,
        &turn.id,
        ProviderEvent::ItemUpdated {
            completed: true,
            reference: id(),
            item_kind: kind,
            text: "{}".into(),
            work: Some(WorkItem {
                title: title.into(),
                status: WorkStatus::Succeeded,
                output: String::new(),
                output_dropped_bytes: 0,
                changes: Vec::new(),
                action,
            }),
        },
    );
    assert!(fixture.saved_items(session).iter().any(|item| {
        item.turn_id == turn.id
            && item.kind == kind
            && item.work.as_ref().is_some_and(|work| work.title == title)
    }));
}

async fn reciprocal_rounds(
    activity: Option<(ItemKind, &str, Option<ToolAction>)>,
) -> (Fixture, tempfile::TempDir, String, String, String) {
    let (fixture, store) = checked_fixture().await;
    let (caller, mut caller_token) = fixture.session("hold:caller").await;
    let target = fixture.start("target");
    fixture.settled(&target, 0).await;

    for round in 1..=2 {
        record_tool(
            &fixture,
            &caller,
            ItemKind::McpToolCall,
            "bytebite-code.send_message",
            None,
        );
        let sent = fixture
            .send(
                &caller_token,
                reciprocal_send(&target, RECIPROCAL_ASK, &format!("outbound-{round}")),
            )
            .await
            .unwrap();
        assert_eq!(sent.delivery, AgentDelivery::Started);
        until(|| reciprocal_count(&fixture, RECIPROCAL_ASK) == round).await;
        fixture.script.release(if round == 1 {
            "hold:caller"
        } else {
            RECIPROCAL_REPLY
        });
        fixture.settled(&caller, round as u32 - 1).await;
        if round == 2
            && let Some((kind, title, action)) = &activity
        {
            record_tool(&fixture, &target, *kind, title, action.clone());
        } else {
            record_tool(
                &fixture,
                &target,
                ItemKind::Tool,
                "mcp__bytebite-code__send_message",
                Some(ToolAction::new(
                    ToolActionKind::Mcp,
                    "bytebite-code.send_message",
                    None,
                )),
            );
        }
        let target_token = fixture.script.token(RECIPROCAL_ASK);
        let replied = fixture
            .send(
                &target_token,
                reciprocal_send(&caller, RECIPROCAL_REPLY, &format!("inbound-{round}")),
            )
            .await
            .unwrap();
        assert_eq!(replied.delivery, AgentDelivery::Started);
        until(|| reciprocal_count(&fixture, RECIPROCAL_REPLY) == round).await;
        caller_token = fixture.script.token(RECIPROCAL_REPLY);
        fixture.script.release(RECIPROCAL_ASK);
        fixture.settled(&target, round as u32).await;
    }
    (fixture, store, caller, target, caller_token)
}

fn reciprocal_count(fixture: &Fixture, text: &str) -> usize {
    fixture
        .script
        .prompts
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, prompt)| prompt == text)
        .count()
}

#[tokio::test]
async fn reciprocal_messages_continue_after_independent_tool_activity() {
    let edit = ToolAction::new(ToolActionKind::Edit, "src/lib.rs", None);
    let command = ToolAction::new(
        ToolActionKind::Command,
        "mcp__bytebite-code__send_message",
        None,
    );
    for activity in [
        (ItemKind::Tool, "Edit", Some(edit)),
        (ItemKind::McpToolCall, "other-server.send_message", None),
        (
            ItemKind::Tool,
            "mcp__bytebite-code__send_message",
            Some(command),
        ),
        (ItemKind::Tool, "mcp__bytebite-code__send_message", None),
    ] {
        let (fixture, _store, _caller, target, caller_token) =
            reciprocal_rounds(Some(activity)).await;
        let result = fixture
            .send(
                &caller_token,
                reciprocal_send(&target, RECIPROCAL_ASK, "after-work"),
            )
            .await
            .unwrap();
        assert_eq!(result.delivery, AgentDelivery::Started);
        until(|| reciprocal_count(&fixture, RECIPROCAL_ASK) == 3).await;
        fixture.script.release(RECIPROCAL_ASK);
        fixture.script.release(RECIPROCAL_REPLY);
    }
}

#[tokio::test]
async fn identical_reciprocal_messages_stop_until_new_work_or_user_input() {
    let (fixture, _store, caller, target, caller_token) = reciprocal_rounds(None).await;
    record_tool(
        &fixture,
        &caller,
        ItemKind::McpToolCall,
        "bytebite-code.send_message",
        None,
    );
    // The provider compacting its context is no new work.
    let turn = fixture
        .engine
        .read_session_control(&caller)
        .unwrap()
        .latest_turn
        .unwrap();
    fixture.engine.ingest(
        &caller,
        &turn.id,
        ProviderEvent::InlineCompaction {
            reference: "compaction".into(),
            state: bytebite_code_contracts::CompactionState::Completed,
        },
    );
    let outbound = RECIPROCAL_ASK;
    let inbound = RECIPROCAL_REPLY;
    let count = |text| reciprocal_count(&fixture, text);
    let send = reciprocal_send;
    let replay = fixture
        .send(&caller_token, send(&target, outbound, "outbound-2"))
        .await
        .unwrap();
    assert!(replay.replayed);
    // Releasing an idle provider must not reset the alternating-message limit.
    let idle = fixture.engine.0.lock_state().unwrap().take_runtime(&target);
    drop(idle);
    let refused = fixture
        .send(&caller_token, send(&target, outbound, "a-new-id"))
        .await;
    let Err(AgentCallFailure::Refused(error)) = refused else {
        panic!("identical reciprocal work should be refused: {refused:?}");
    };
    assert_eq!(error.code, AgentErrorCode::InvalidRequest);
    assert!(!error.retryable);
    assert_eq!(count(outbound), 2);
    assert!(fixture.queue(&target).entries.is_empty());

    let unrelated = fixture.start("unrelated");
    fixture.settled(&unrelated, 0).await;
    assert_eq!(
        fixture
            .send(
                &caller_token,
                send(&unrelated, outbound, "different-session")
            )
            .await
            .unwrap()
            .delivery,
        AgentDelivery::Started
    );
    until(|| count(outbound) == 3).await;
    fixture.script.release(outbound);
    fixture.settled(&unrelated, 1).await;

    until(|| {
        fixture
            .engine
            .read_session_control(&caller)
            .unwrap()
            .summary
            .steerable_turn_id
            .is_some()
    })
    .await;
    let control = fixture.engine.read_session_control(&caller).unwrap();
    let steer = fixture.engine.dispatch(Command::SteerTurn {
        command_id: id(),
        session_id: caller.clone(),
        expected_turn_id: control.latest_turn.unwrap().id,
        expected_provider_instance: control.summary.provider_instance,
        text: "User asks to repeat the work now".into(),
        skills: None,
    });
    assert!(steer.accepted, "{steer:?}");
    assert_eq!(
        fixture
            .send(&caller_token, send(&target, outbound, "after-user-steer"))
            .await
            .unwrap()
            .delivery,
        AgentDelivery::Started
    );
    until(|| count(outbound) == 4).await;
    fixture.script.release(outbound);
    fixture.settled(&target, 3).await;

    assert_eq!(
        fixture
            .send(&caller_token, send(&target, "distinct work", "new-work"))
            .await
            .unwrap()
            .delivery,
        AgentDelivery::Started
    );
    fixture.received("distinct work").await;
    fixture.script.release(inbound);
}

#[tokio::test]
async fn a_message_to_a_stale_session_starts_without_compaction_and_replays() {
    let (fixture, _store) = checked_fixture().await;
    let (caller, token) = fixture.session("hold:caller").await;
    let target = fixture.start(LARGE_CONTEXT);
    fixture.settled(&target, 0).await;
    {
        let mut state = fixture.engine.0.lock_state().unwrap();
        let session = state.sessions.get_mut(&target).unwrap();
        let turn = session.detail.turns.last_mut().unwrap();
        turn.settled_at_ms = turn.settled_at_ms.map(|settled| settled - 71.0 * 60_000.0);
    }

    let text = "Agent report to the idle target.";
    let call = SendMessageCall {
        request_id: Some("idle-message".into()),
        ..send_call(&target, text, None)
    };
    let sent = fixture.send(&token, call.clone()).await.unwrap();
    assert_eq!(sent.delivery, AgentDelivery::Started);
    assert!(!sent.replayed);
    let turn_id = sent.turn_id.as_deref().expect("the message's Turn");
    let items = fixture.saved_items(&target);
    let message = items
        .iter()
        .find(|item| item.id == sent.message_id)
        .expect("the message is the Item the receipt names");
    assert_eq!(
        (
            message.kind,
            message.turn_id.as_str(),
            message.text.as_str()
        ),
        (ItemKind::UserMessage, turn_id, text)
    );
    assert_eq!(message.sender_session_id.as_deref(), Some(caller.as_str()));

    assert_eq!(
        fixture.send(&token, call).await.unwrap(),
        AgentSend {
            replayed: true,
            ..sent
        }
    );
    fixture.settled(&target, 1).await;
    assert!(fixture.queue(&target).entries.is_empty());
    assert_eq!(
        fixture
            .script
            .prompts
            .lock()
            .unwrap()
            .iter()
            .map(|(_, text)| text.as_str())
            .collect::<Vec<_>>(),
        ["hold:caller", LARGE_CONTEXT, text]
    );
    fixture.script.release("hold:caller");
}

#[tokio::test]
async fn a_message_to_a_working_session_steers_it_only_where_it_accepts_guidance() {
    let fixture = fixture();
    let (caller, token) = fixture.session("hold:caller").await;

    // A Turn that does not take guidance: `auto` queues, `steer` is refused.
    let (plain, _) = fixture.session("hold:plain").await;
    let auto = fixture
        .send(&token, send_call(&plain, "auto to plain", None))
        .await
        .unwrap();
    assert_eq!(auto.delivery, AgentDelivery::Queued);
    assert_eq!(auto.held, None);
    assert_eq!(
        code(
            fixture
                .send(
                    &token,
                    send_call(&plain, "steer to plain", Some(AgentSendMode::Steer))
                )
                .await
        ),
        AgentErrorCode::NotSteerable
    );
    let queue = fixture.queue(&plain);
    assert_eq!(queue.entries.len(), 1);
    assert_eq!(queue.entries[0].id, auto.message_id);
    assert_eq!(queue.entries[0].text, "auto to plain");
    assert_eq!(
        queue.entries[0].sender_session_id.as_deref(),
        Some(caller.as_str())
    );
    assert_eq!(fixture.latest_status(&plain), TurnStatus::Working);

    // A Turn that takes guidance, as Codex's: `auto` and `steer` steer it
    // and return the provider's answer; `queue` still queues.
    let (steerable, _) = fixture.session("hold:steerable target").await;
    until(|| {
        fixture
            .engine
            .read_session_control(&steerable)
            .unwrap()
            .summary
            .steerable_turn_id
            .is_some()
    })
    .await;
    let turn = fixture
        .engine
        .read_session_control(&steerable)
        .unwrap()
        .latest_turn
        .unwrap()
        .id;
    for (text, mode) in [
        ("auto steer", None),
        ("explicit steer", Some(AgentSendMode::Steer)),
    ] {
        let steered = fixture
            .send(&token, send_call(&steerable, text, mode))
            .await
            .unwrap();
        assert_eq!(steered.delivery, AgentDelivery::Steered, "{text}");
        assert_eq!(steered.steer, Some(SteerStatus::Applied), "{text}");
        assert_eq!(steered.turn_id.as_deref(), Some(turn.as_str()));
        let items = fixture.saved_items(&steerable);
        let notice = items
            .iter()
            .find(|item| item.id == steered.message_id)
            .unwrap();
        assert_eq!(notice.sender_session_id.as_deref(), Some(caller.as_str()));
    }
    assert_eq!(
        *fixture.script.steers.lock().unwrap(),
        ["auto steer", "explicit steer"]
    );
    let queued = fixture
        .send(
            &token,
            send_call(&steerable, "queued anyway", Some(AgentSendMode::Queue)),
        )
        .await
        .unwrap();
    assert_eq!(queued.delivery, AgentDelivery::Queued);
    assert_eq!(fixture.queue(&steerable).entries.len(), 1);
    fixture.script.release("hold:caller");
    fixture.script.release("hold:plain");
    fixture.script.release("hold:steerable target");
}

/// T3 Code: a message the user sends after Stop releases the held queue;
/// an agent's does not.
#[tokio::test]
async fn an_agents_message_waits_behind_a_held_queue() {
    let fixture = fixture();
    let (_, token) = fixture.session("hold:caller").await;
    let (target, _) = fixture.session("hold:target").await;
    let first = fixture
        .send(&token, send_call(&target, "first", None))
        .await
        .unwrap();
    assert_eq!(first.delivery, AgentDelivery::Queued);
    let turn = fixture
        .engine
        .read_session_control(&target)
        .unwrap()
        .latest_turn
        .unwrap()
        .id;
    let receipt = fixture.engine.dispatch(Command::Interrupt {
        command_id: id(),
        session_id: target.clone(),
        turn_id: turn,
    });
    assert!(receipt.accepted);
    fixture.settled(&target, 0).await;
    assert!(fixture.queue(&target).paused);

    for (text, mode) in [("second", None), ("third", Some(AgentSendMode::Queue))] {
        let sent = fixture
            .send(&token, send_call(&target, text, mode))
            .await
            .unwrap();
        assert_eq!(sent.delivery, AgentDelivery::Queued, "{text}");
        assert_eq!(sent.held.as_deref(), Some("Stopped by the user"), "{text}");
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    let queue = fixture.queue(&target);
    assert!(queue.paused);
    let texts: Vec<_> = queue
        .entries
        .iter()
        .map(|entry| entry.text.as_str())
        .collect();
    assert_eq!(texts, ["first", "second", "third"]);
    let control = fixture.engine.read_session_control(&target).unwrap();
    assert_eq!(control.latest_turn.unwrap().position, 0);
    fixture.script.release("hold:caller");
}

#[tokio::test]
async fn a_message_is_refused_for_an_archived_unknown_or_wider_session() {
    let fixture = fixture();
    let (_, token) = fixture.session_in("safe", "hold:narrow").await;
    let archived = fixture.start("archived");
    fixture.settled(&archived, 0).await;
    let receipt = fixture.engine.dispatch(Command::ArchiveSession {
        command_id: id(),
        session_id: archived.clone(),
    });
    assert!(receipt.accepted, "{receipt:?}");
    assert_eq!(
        code(
            fixture
                .send(&token, send_call(&archived, "hello", None))
                .await
        ),
        AgentErrorCode::SessionArchived
    );
    assert_eq!(
        code(fixture.send(&token, send_call("nope", "hello", None)).await),
        AgentErrorCode::SessionNotFound
    );

    // A target whose next Turn would work wider than the caller's.
    let wide = fixture.start("wide");
    fixture.settled(&wide, 0).await;
    fixture.configure(&wide, modes("full"));
    for mode in [None, Some(AgentSendMode::Queue)] {
        assert_eq!(
            code(fixture.send(&token, send_call(&wide, "widen", mode)).await),
            AgentErrorCode::PermissionEscalationDenied
        );
    }
    assert!(fixture.queue(&wide).entries.is_empty());
    let narrow = fixture.start("narrow");
    fixture.settled(&narrow, 0).await;
    let sent = fixture
        .send(&token, send_call(&narrow, "as narrow", None))
        .await
        .unwrap();
    assert_eq!(sent.delivery, AgentDelivery::Started);

    // A caller in Plan counts as the narrowest level and may not send work
    // into a Default Turn, even one at the narrowest runtime mode.
    let plan = WorkModes {
        runtime_mode: "safe".into(),
        interaction_mode: InteractionMode::Plan,
    };
    let (_, planner) = fixture.session_with(plan, "hold:planner").await;
    fixture.settled(&narrow, 1).await;
    assert_eq!(
        code(
            fixture
                .send(&planner, send_call(&narrow, "from plan", None))
                .await
        ),
        AgentErrorCode::PermissionEscalationDenied
    );
    fixture.script.release("hold:narrow");
    fixture.script.release("hold:planner");
}

/// Another Session needs the caller's working Turn; the caller's own
/// Session does not (T3 Code checks the live caller only for another
/// thread).
/// Every message needs the caller's working Turn, one to its own Session
/// too (lead decision of 2026-12-07): a runtime outlives its Turn, so an
/// idle Session's leftover process must not start work there. During the
/// Turn a message to itself still queues, and a steer into its own Turn
/// returns at once, since the provider may take it only after the call.
#[tokio::test]
async fn every_message_needs_the_callers_working_turn_its_own_session_included() {
    let fixture = fixture();
    let (caller, token) = fixture.session("caller").await;
    fixture.settled(&caller, 0).await;
    let other = fixture.start("other");
    fixture.settled(&other, 0).await;
    for target in [&other, &caller] {
        assert_eq!(
            code(fixture.send(&token, send_call(target, "late", None)).await),
            AgentErrorCode::CallerNotActive
        );
        let control = fixture.engine.read_session_control(target).unwrap();
        assert_eq!(control.latest_turn.unwrap().position, 0);
        assert!(control.summary.queue.entries.is_empty());
    }

    let (working, token) = fixture.session("hold:working").await;
    let own = fixture
        .send(&token, send_call(&working, "note to self", None))
        .await
        .unwrap();
    assert_eq!(own.delivery, AgentDelivery::Queued);
    assert_eq!(
        fixture.queue(&working).entries[0]
            .sender_session_id
            .as_deref(),
        Some(working.as_str())
    );
    fixture.script.release("hold:working");

    let (steering, token) = fixture.session("hold:steerable-silent self").await;
    until(|| {
        fixture
            .engine
            .read_session_control(&steering)
            .unwrap()
            .summary
            .steerable_turn_id
            .is_some()
    })
    .await;
    let steered = tokio::time::timeout(
        Duration::from_secs(5),
        fixture.send(
            &token,
            send_call(&steering, "steer myself", Some(AgentSendMode::Steer)),
        ),
    )
    .await
    .expect("a steer into the caller's own Turn is not waited for")
    .unwrap();
    assert_eq!(
        (steered.delivery, steered.steer),
        (AgentDelivery::Steered, Some(SteerStatus::Submitting))
    );
    fixture.script.release("hold:steerable-silent self");
}

/// A steer's answer comes from the target's latest steer while it names
/// that steer, and from its notice once a later steer replaced it, which
/// happens only after it settled: neither the wait nor a replay sits out
/// the 50 s bound on a steer already answered.
#[tokio::test]
async fn a_steer_replaced_by_a_later_one_reports_its_outcome_at_once() {
    let fixture = fixture();
    let (_, first) = fixture.session("hold:first caller").await;
    let (_, second) = fixture.session("hold:second caller").await;
    let (target, _) = fixture.session("hold:steerable target").await;
    until(|| {
        fixture
            .engine
            .read_session_control(&target)
            .unwrap()
            .summary
            .steerable_turn_id
            .is_some()
    })
    .await;
    let call = SendMessageCall {
        request_id: Some("steer-1".into()),
        ..send_call(&target, "first steer", Some(AgentSendMode::Steer))
    };
    let applied = fixture.send(&first, call.clone()).await.unwrap();
    assert_eq!(applied.steer, Some(SteerStatus::Applied));
    let later = fixture
        .send(
            &second,
            send_call(&target, "second steer", Some(AgentSendMode::Steer)),
        )
        .await
        .unwrap();
    assert_eq!(later.steer, Some(SteerStatus::Applied));

    // A retry of the first call, after the later steer.
    let replayed = tokio::time::timeout(Duration::from_secs(5), fixture.send(&first, call))
        .await
        .expect("a replay does not wait on a settled steer")
        .unwrap();
    assert_eq!(
        replayed,
        AgentSend {
            replayed: true,
            ..applied.clone()
        }
    );

    // A wait that missed the first steer's answer before the later one.
    let events = fixture.engine.0.waited.subscribe();
    let closing = fixture.engine.0.agent_credentials.closing();
    let waiting = AgentSend {
        steer: Some(SteerStatus::Submitting),
        ..applied.clone()
    };
    let answer = {
        let engine = fixture.engine.clone();
        tokio::spawn(async move { engine.steer_answer(waiting, events, closing).await })
    };
    fixture
        .send(
            &second,
            send_call(&target, "queued behind", Some(AgentSendMode::Queue)),
        )
        .await
        .unwrap();
    let answered = tokio::time::timeout(Duration::from_secs(5), answer)
        .await
        .expect("the wait ends once a later steer replaced this one")
        .unwrap();
    assert_eq!(answered.steer, Some(SteerStatus::Applied));
    fixture.script.release("hold:first caller");
    fixture.script.release("hold:second caller");
    fixture.script.release("hold:steerable target");
}

/// Quit ends a wait for a steer's answer at once, as it ends every call.
#[tokio::test]
async fn quit_ends_the_wait_for_a_steers_answer() {
    let fixture = Arc::new(fixture());
    let (_, token) = fixture.session("hold:caller").await;
    let (target, _) = fixture.session("hold:steerable-silent target").await;
    until(|| {
        fixture
            .engine
            .read_session_control(&target)
            .unwrap()
            .summary
            .steerable_turn_id
            .is_some()
    })
    .await;
    let input = send_call(&target, "never answered", None);
    let call = {
        let (fixture, token, input) = (fixture.clone(), token.clone(), input.clone());
        tokio::spawn(async move { fixture.send(&token, input).await })
    };
    until(|| !fixture.script.steers.lock().unwrap().is_empty()).await;
    // While the first steer awaits its acknowledgement, Auto would now
    // queue the retry and spend a whole extra Turn on the same guidance.
    let retry = tokio::time::timeout(Duration::from_secs(5), fixture.send(&token, input))
        .await
        .expect("replay never waits for the steer")
        .unwrap();
    assert!(retry.replayed);
    assert_eq!(retry.steer, Some(SteerStatus::Submitting));
    assert!(fixture.queue(&target).entries.is_empty());
    fixture.engine.shutdown().await;
    let reply = tokio::time::timeout(Duration::from_secs(5), call)
        .await
        .expect("Quit ends the wait")
        .unwrap()
        .unwrap();
    assert_eq!(reply.delivery, AgentDelivery::Steered);
    assert_eq!(reply.steer, Some(SteerStatus::Submitting));
}

/// The user's Send's obstacles refuse a started Turn as `not_admitted` with
/// its reason, and nothing is committed. A message queued on that idle
/// Session is refused the same way: nothing would ever start it.
#[tokio::test]
async fn a_message_that_cannot_start_a_turn_is_not_admitted_and_commits_nothing() {
    let fixture = fixture();
    let (_, token) = fixture.session("hold:caller").await;
    let target = fixture.start("target");
    fixture.settled(&target, 0).await;
    let refused = |result: Result<AgentSend, AgentCallFailure>, reason| match result {
        Err(AgentCallFailure::Refused(error)) => {
            assert_eq!(error.code, AgentErrorCode::NotAdmitted);
            assert_eq!(error.reason, Some(reason));
        }
        other => panic!("expected not_admitted, got {other:?}"),
    };
    fixture
        .engine
        .0
        .lock_state()
        .unwrap()
        .runtime_recovery_error = Some(RuntimeRecovery::Failed("cleanup failed".into()));
    for mode in [None, Some(AgentSendMode::Queue)] {
        let call = SendMessageCall {
            request_id: Some("request-1".into()),
            ..send_call(&target, "blocked", mode)
        };
        refused(
            fixture.send(&token, call).await,
            AgentAdmissionReason::RecoveryPending,
        );
    }
    fixture
        .engine
        .0
        .lock_state()
        .unwrap()
        .runtime_recovery_error = None;
    // A conversation the provider never confirmed cannot be continued.
    let reference = fixture
        .engine
        .0
        .lock_state()
        .unwrap()
        .sessions
        .get_mut(&target)
        .unwrap()
        .summary
        .provider_conversation_reference
        .take();
    for mode in [None, Some(AgentSendMode::Queue)] {
        refused(
            fixture
                .send(&token, send_call(&target, "unconfirmed", mode))
                .await,
            AgentAdmissionReason::ConversationUnavailable,
        );
    }
    fixture
        .engine
        .0
        .lock_state()
        .unwrap()
        .sessions
        .get_mut(&target)
        .unwrap()
        .summary
        .provider_conversation_reference = reference;
    let control = fixture.engine.read_session_control(&target).unwrap();
    assert_eq!(control.latest_turn.unwrap().position, 0);
    assert!(control.summary.queue.entries.is_empty());
    let receipts: i64 = fixture
        .engine
        .0
        .lock_state()
        .unwrap()
        .store
        .as_ref()
        .unwrap()
        .connection
        .query_row("SELECT COUNT(*) FROM agent_requests", [], |row| row.get(0))
        .unwrap();
    assert_eq!(receipts, 0);
    fixture.script.release("hold:caller");
}

/// Two agents messaging one Session at once: each message commits once, in
/// one order. A message that waited on its version check is decided again
/// under the lock that commits it, so the Turn the other started meanwhile
/// makes it queue instead of starting a second Turn or being lost.
#[tokio::test]
async fn concurrent_messages_to_one_session_commit_once_in_one_order() {
    let fixture = Arc::new(fixture());
    let (_, first) = fixture.session("hold:first caller").await;
    let (_, second) = fixture.session("hold:second caller").await;

    let target = fixture.start("idle target");
    fixture.settled(&target, 0).await;
    fixture
        .script
        .hold_probe
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let waiting = tokio::spawn({
        let (fixture, target, first) = (fixture.clone(), target.clone(), first.clone());
        async move {
            fixture
                .send(&first, send_call(&target, "checked slowly", None))
                .await
        }
    });
    fixture.script.probe_entered.notified().await;
    let started = fixture
        .send(&second, send_call(&target, "hold:started first", None))
        .await
        .unwrap();
    assert_eq!(started.delivery, AgentDelivery::Started);
    fixture.script.probe_release.notify_one();
    let queued = waiting.await.unwrap().unwrap();
    assert_eq!(queued.delivery, AgentDelivery::Queued);
    let queue = fixture.queue(&target);
    assert_eq!(queue.entries.len(), 1);
    assert_eq!(queue.entries[0].text, "checked slowly");
    let items = fixture.saved_items(&target);
    assert_eq!(sent_by(&items, "hold:started first").len(), 1);
    assert!(sent_by(&items, "checked slowly").is_empty());

    // Many pairs released together at a barrier, into a working Session.
    let (busy, _) = fixture.session("hold:busy").await;
    let rounds = 12;
    for round in 0..rounds {
        let barrier = Arc::new(tokio::sync::Barrier::new(2));
        let sends: Vec<_> = [&first, &second]
            .into_iter()
            .enumerate()
            .map(|(sender, token)| {
                let (fixture, busy, token, barrier) = (
                    fixture.clone(),
                    busy.clone(),
                    token.clone(),
                    barrier.clone(),
                );
                tokio::spawn(async move {
                    barrier.wait().await;
                    let text = format!("{round} from {sender}");
                    fixture.send(&token, send_call(&busy, &text, None)).await
                })
            })
            .collect();
        for send in sends {
            assert_eq!(send.await.unwrap().unwrap().delivery, AgentDelivery::Queued);
        }
    }
    let entries = fixture.queue(&busy).entries;
    assert_eq!(entries.len(), rounds * 2);
    let mut texts: Vec<_> = entries.iter().map(|entry| entry.text.clone()).collect();
    texts.sort();
    texts.dedup();
    assert_eq!(texts.len(), rounds * 2, "each message once");
    for name in [
        "hold:first caller",
        "hold:second caller",
        "hold:started first",
        "hold:busy",
    ] {
        fixture.script.release(name);
    }
}

/// A `request_id` returns the first receipt, also after Quit and relaunch,
/// and the message stays in the target's queue once.
#[tokio::test]
async fn a_message_receipt_replays_across_a_restart() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let fixture = fixture_in(workspace.path(), Some(store.path()));
    fixture.checked().await;
    let (caller, token) = fixture.session("hold:caller").await;
    let (target, _) = fixture.session("hold:target").await;
    let call = SendMessageCall {
        request_id: Some("request-1".into()),
        ..send_call(&target, "once", None)
    };
    let first = fixture.send(&token, call.clone()).await.unwrap();
    assert!(!first.replayed);
    let again = fixture.send(&token, call.clone()).await.unwrap();
    assert_eq!(
        again,
        AgentSend {
            replayed: true,
            ..first.clone()
        }
    );
    // An explicit `auto` is the same input as an omitted mode.
    let explicit = fixture
        .send(
            &token,
            SendMessageCall {
                mode: Some(AgentSendMode::Auto),
                ..call.clone()
            },
        )
        .await
        .unwrap();
    assert!(explicit.replayed);
    assert_eq!(
        code(
            fixture
                .send(
                    &token,
                    SendMessageCall {
                        message: "changed".into(),
                        ..call.clone()
                    },
                )
                .await
        ),
        AgentErrorCode::RequestConflict
    );
    // The same id names other input when another tool uses it.
    assert_eq!(
        code(
            fixture
                .start_session(
                    &token,
                    StartSessionCall {
                        request_id: Some("request-1".into()),
                        ..start_call("once")
                    },
                )
                .await
        ),
        AgentErrorCode::RequestConflict
    );
    assert_eq!(fixture.queue(&target).entries.len(), 1);
    fixture.engine.shutdown().await;
    drop(fixture);

    let fixture = fixture_on(workspace.path(), Some(store.path()), &RELAUNCHED);
    fixture.checked().await;
    let entries = fixture.queue(&target).entries;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].id, first.message_id);
    assert_eq!(
        entries[0].sender_session_id.as_deref(),
        Some(caller.as_str())
    );
    fixture.follow(&caller, "hold:caller again");
    fixture.received("hold:caller again").await;
    let token = fixture.script.token("hold:caller again");
    let replayed = fixture.send(&token, call).await.unwrap();
    assert_eq!(
        replayed,
        AgentSend {
            replayed: true,
            ..first
        }
    );
    assert_eq!(fixture.queue(&target).entries.len(), 1);
    fixture.script.release("hold:caller again");
}

/// A caller whose Turn recorded no work modes works in its provider's
/// default ones: in Plan when those are, so it cannot send work to a Session
/// out of Plan, as `caller_level` already read it (sixth outside review).
#[tokio::test]
async fn a_caller_without_recorded_modes_is_held_to_its_default_plan() {
    let (fixture, _store) = checked_fixture().await;
    let (target, _) = fixture.session("hold:target").await;
    fixture.script.release("hold:target");
    fixture.settled(&target, 0).await;
    fixture.configure(&target, modes("safe"));
    let (caller, token) = fixture.session("hold:caller").await;
    fixture
        .script
        .plan_by_default
        .store(true, std::sync::atomic::Ordering::Relaxed);
    {
        let mut state = fixture.engine.0.lock_state().unwrap();
        let session = state.sessions.get_mut(&caller).unwrap();
        session.detail.turns.last_mut().unwrap().work_modes = None;
    }
    assert_eq!(
        code(
            fixture
                .send(&token, send_call(&target, "out of Plan", None))
                .await
        ),
        AgentErrorCode::PermissionEscalationDenied
    );
    fixture.script.release("hold:caller");
}

#[tokio::test]
async fn agent_messages_cannot_request_manual_compaction() {
    let (fixture, _store) = checked_fixture().await;
    let (_, token) = fixture.session("hold:caller").await;
    let target = fixture.start("target");
    fixture.settled(&target, 0).await;
    for mode in [None, Some(AgentSendMode::Queue)] {
        let call = send_call(&target, "/compact", mode);
        assert_eq!(
            code(fixture.send(&token, call).await),
            AgentErrorCode::InvalidRequest
        );
    }
    let control = fixture.engine.read_session_control(&target).unwrap();
    assert!(control.summary.queue.entries.is_empty());
    assert_eq!(
        fixture.engine.detail(&target).unwrap().session.turns.len(),
        1
    );
    assert_eq!(fixture.script.prompts.lock().unwrap().len(), 2);
    fixture.script.release("hold:caller");
}

/// An older app could have saved this text as an agent message. Editing an
/// existing queued message preserves its sender, giving the same stored state.
#[tokio::test]
async fn a_saved_agent_command_stays_held_until_edited() {
    let (fixture, _store) = checked_fixture().await;
    let (caller, token) = fixture.session("hold:caller").await;
    let (target, _) = fixture.session("hold:target").await;
    let sent = fixture
        .send(
            &token,
            send_call(&target, "draft", Some(AgentSendMode::Queue)),
        )
        .await
        .unwrap();
    let edit = |text: &str| {
        fixture.engine.dispatch(Command::EditQueuedMessage {
            skills: None,
            command_id: id(),
            session_id: target.clone(),
            message_id: sent.message_id.clone(),
            text: text.into(),
            attachment_ids: vec![],
        })
    };
    assert!(edit("/compact").accepted);
    fixture.script.release("hold:target");
    fixture.settled(&target, 0).await;
    tokio::time::timeout(Duration::from_secs(4), async {
        while !fixture.queue(&target).paused && !fixture.queue(&target).entries.is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let held = fixture.queue(&target);
    assert!(held.paused);
    assert_eq!(held.entries[0].text, "/compact");
    assert_eq!(held.entries[0].sender_session_id.as_ref(), Some(&caller));
    assert_eq!(fixture.script.prompts.lock().unwrap().len(), 2);
    assert!(edit("Please describe compaction").accepted);
    assert!(
        fixture
            .engine
            .dispatch(Command::ResumeQueue {
                command_id: id(),
                session_id: target.clone()
            })
            .accepted
    );
    fixture.settled(&target, 1).await;
    assert_eq!(fixture.script.prompts.lock().unwrap().len(), 3);
    assert!(fixture.queue(&target).entries.is_empty());
    fixture.script.release("hold:caller");
}

#[tokio::test]
async fn a_late_steer_still_replays_as_applied_after_the_next_steer() {
    let fixture = fixture();
    let (_, token) = fixture.session("hold:caller").await;
    let prompt = "hold:steerable-late";
    let (target, _) = fixture.session(prompt).await;
    fixture.steerable(&target).await;
    let turn = fixture
        .engine
        .read_session_control(&target)
        .unwrap()
        .latest_turn
        .unwrap();
    fixture.engine.ingest(
        &target,
        &turn.id,
        ProviderEvent::InlineCompaction {
            reference: "compaction".into(),
            state: bytebite_code_contracts::CompactionState::Running,
        },
    );
    let first = send_call(&target, "first", None);
    let sent = fixture.send(&token, first.clone()).await.unwrap();
    assert_eq!(sent.steer, Some(SteerStatus::Applied));
    // The steer ended that Turn, and the compaction still running in it.
    let detail = fixture.engine.detail(&target).unwrap();
    let compaction = detail
        .session
        .items
        .iter()
        .find(|item| item.turn_id == turn.id && item.inline_compaction.is_some())
        .unwrap();
    assert_eq!(
        compaction.inline_compaction,
        Some(bytebite_code_contracts::CompactionState::Stopped)
    );
    assert!(compaction.completed);
    let next = fixture
        .send(&token, send_call(&target, "next", None))
        .await
        .unwrap();
    assert_eq!(next.steer, Some(SteerStatus::Applied));
    assert_ne!(sent.turn_id, next.turn_id);
    let retry = fixture.send(&token, first).await.unwrap();
    assert_eq!(
        retry,
        AgentSend {
            replayed: true,
            ..sent
        }
    );
    assert_eq!(fixture.script.steers.lock().unwrap().len(), 2);
    fixture.script.release(prompt);
    fixture.script.release("hold:caller");
}

#[tokio::test]
async fn only_a_definite_self_steer_refusal_allows_a_queue_fallback() {
    for (prompt, status) in [
        (UNSURE, SteerStatus::Uncertain),
        (REFUSING, SteerStatus::Rejected),
    ] {
        let fixture = fixture();
        let (session, token) = fixture.session(prompt).await;
        fixture.steerable(&session).await;
        let call = send_call(&session, "note", None);
        fixture.send(&token, call.clone()).await.unwrap();
        until(|| fixture.latest_steer_status(&session) == Some(status)).await;
        assert_eq!(
            fixture.send(&token, call).await.unwrap().steer,
            Some(status)
        );
        let queued = fixture
            .send(
                &token,
                send_call(&session, "note", Some(AgentSendMode::Queue)),
            )
            .await;
        if status == SteerStatus::Rejected {
            assert_eq!(queued.unwrap().delivery, AgentDelivery::Queued);
        } else {
            assert_eq!(code(queued), AgentErrorCode::InvalidRequest);
        }
        fixture.script.release(prompt);
    }
}

#[tokio::test]
async fn a_self_steer_cannot_feed_itself_or_fall_back_to_the_queue() {
    let fixture = fixture();
    let prompt = "hold:steerable self";
    let (session, token) = fixture.session(prompt).await;
    fixture.steerable(&session).await;
    let call = send_call(&session, "first steer", None);
    let sent = fixture.send(&token, call.clone()).await.unwrap();
    assert_eq!(sent.delivery, AgentDelivery::Steered);
    until(|| fixture.latest_steer_status(&session) == Some(SteerStatus::Applied)).await;
    assert!(fixture.send(&token, call).await.unwrap().replayed);
    for mode in [AgentSendMode::Auto, AgentSendMode::Queue] {
        assert_eq!(
            code(
                fixture
                    .send(&token, send_call(&session, "again", Some(mode)))
                    .await
            ),
            AgentErrorCode::InvalidRequest
        );
    }
    assert_eq!(fixture.script.steers.lock().unwrap().len(), 1);
    assert!(fixture.queue(&session).entries.is_empty());
    fixture.script.release(prompt);
}

#[tokio::test]
async fn a_self_queued_turn_cannot_queue_itself_again() {
    let (fixture, _store) = checked_fixture().await;
    let (session, token) = fixture.session("hold:seed").await;
    let first = fixture
        .send(&token, send_call(&session, "hold:repeat", None))
        .await
        .unwrap();
    assert_eq!(first.delivery, AgentDelivery::Queued);
    fixture.script.release("hold:seed");
    fixture.received("hold:repeat").await;
    let token = fixture.script.token("hold:repeat");
    for (text, mode) in [
        ("hold:repeat", None),
        ("changed", Some(AgentSendMode::Queue)),
    ] {
        let mut call = send_call(&session, text, mode);
        call.request_id = Some(id());
        assert_eq!(
            code(fixture.send(&token, call).await),
            AgentErrorCode::InvalidRequest
        );
    }
    assert!(fixture.queue(&session).entries.is_empty());
    fixture.script.release("hold:repeat");
    fixture.settled(&session, 1).await;
    fixture.follow(&session, "hold:new user input");
    fixture.received("hold:new user input").await;
    let token = fixture.script.token("hold:new user input");
    fixture
        .send(&token, send_call(&session, "done", None))
        .await
        .unwrap();
    fixture.script.release("hold:new user input");
    fixture.settled(&session, 3).await;
    assert_eq!(reciprocal_count(&fixture, "hold:repeat"), 1);
    assert_eq!(reciprocal_count(&fixture, "done"), 1);
}

#[tokio::test]
async fn implicit_message_retry_returns_the_first_receipt_across_a_racing_start() {
    let (fixture, _store) = checked_fixture().await;
    let fixture = Arc::new(fixture);
    let (caller, token) = fixture.session("hold:caller").await;
    let target = fixture.start("idle target");
    fixture.settled(&target, 0).await;
    let call = send_call(&target, "hold:once", None);
    fixture
        .script
        .hold_probe
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let slow = tokio::spawn({
        let (fixture, token, call) = (fixture.clone(), token.clone(), call.clone());
        async move { fixture.send(&token, call).await }
    });
    fixture.script.probe_entered.notified().await;
    let first = fixture
        .send(
            &token,
            SendMessageCall {
                mode: Some(AgentSendMode::Auto),
                ..call.clone()
            },
        )
        .await
        .unwrap();
    fixture.script.probe_release.notify_one();
    let replay = slow.await.unwrap().unwrap();
    assert!(replay.replayed);
    assert_eq!(replay.message_id, first.message_id);
    assert!(fixture.queue(&target).entries.is_empty());
    fixture.script.release("hold:once");
    fixture.settled(&target, 1).await;
    assert!(fixture.send(&token, call.clone()).await.unwrap().replayed);
    fixture.script.release("hold:caller");
    fixture.settled(&caller, 0).await;
    fixture.follow(&caller, "hold:next");
    fixture.received("hold:next").await;
    let token = fixture.script.token("hold:next");
    assert!(!fixture.send(&token, call).await.unwrap().replayed);
    until(|| reciprocal_count(&fixture, "hold:once") == 2).await;
    fixture.script.release("hold:once");
    fixture.script.release("hold:next");
}
