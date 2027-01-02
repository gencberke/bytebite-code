//! A delegated child as its parent shows it (GEN-69), on the scripted peers
//! of the agent call tests: the child's latest work is its entry's live
//! progress, and the child's open Request counts on the parent, which waits
//! for the user, while staying the child's one Request.
use super::agent_delegate_tests::delegate_call;
use super::*;
use crate::delegated_tasks::TaskState;
use bytebite_code_contracts::agent_calls::DelegateCall;
use bytebite_code_contracts::{
    ChildRequests, HistoryItem, ItemKind, SubagentState, ToolAction, ToolActionKind, WorkItem,
    WorkStatus,
};

fn asking(title: &str) -> DelegateCall {
    DelegateCall {
        title: Some(title.into()),
        ..delegate_call("hold:asking child")
    }
}

impl Fixture {
    /// The parent's child entries as the Subagents tab reads them, live.
    fn read_entries(&self, parent: &str) -> Vec<HistoryItem> {
        self.engine
            .read_session_subagents(parent, HistoryWindow::Latest)
            .unwrap()
            .entries
    }

    fn child_requests(&self, parent: &str) -> Option<Vec<ChildRequests>> {
        self.engine
            .read_session_control(parent)
            .unwrap()
            .summary
            .child_requests
    }
}

/// The child's running work shows as its entry's progress, never saved;
/// its Request counts on the parent, whose agent reads it waiting, and the
/// user's one answer, given to the child's Request, ends it in both.
#[tokio::test]
async fn a_childs_work_and_request_show_in_its_parent_until_one_answer() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let task = fixture.delegate(&token, asking("Child")).await.unwrap();
    let child = task.session_id.clone();

    until(|| {
        fixture.read_entries(&parent).first().is_some_and(|entry| {
            entry.subagent.as_ref().unwrap().progress.as_deref() == Some("Read src/lib.rs")
        })
    })
    .await;
    let (saved, _) = fixture.entries(&parent).pop().unwrap();
    assert_eq!(
        saved.subagent.unwrap().progress,
        None,
        "progress is live only"
    );

    until(|| fixture.child_requests(&parent).is_some()).await;
    assert_eq!(
        fixture.child_requests(&parent),
        Some(vec![ChildRequests {
            session_id: child.clone(),
            item_id: saved.id.clone(),
            requests: 1,
            questions: 0,
        }])
    );
    let parent_control = fixture.engine.read_session_control(&parent).unwrap();
    // A paired reader must discover the one child Request from its parent,
    // without receiving a provider binding or a local workspace path.
    use bytebite_code_contracts::{RemoteAgentCall as Call, RemoteAgentReply as Reply};
    let remote = |call| {
        fixture
            .engine
            .remote_call("account/host/phone", "account", call)
    };
    let Reply::SessionView {
        control: projected, ..
    } = remote(Call::SessionView {
        session_id: parent.clone(),
    })
    .await
    .unwrap()
    else {
        panic!("missing remote parent")
    };
    assert_eq!(
        projected.summary.child_requests,
        fixture.child_requests(&parent)
    );
    let Reply::SessionRows { sessions, .. } = remote(Call::SessionRows {
        session_ids: vec![parent.clone(), child.clone()],
    })
    .await
    .unwrap() else {
        panic!("missing remote rows")
    };
    let child_row = sessions.iter().find(|row| row.id == child).unwrap();
    assert_eq!(
        child_row
            .delegated_by
            .as_ref()
            .map(|d| d.parent_session_id.as_str()),
        Some(parent.as_str())
    );
    assert!(
        child_row.provider_conversation_reference.is_none()
            && child_row.provider_config_home.is_none()
    );
    assert_eq!(
        sessions
            .iter()
            .find(|row| row.id == parent)
            .unwrap()
            .child_requests,
        projected.summary.child_requests
    );
    let Reply::SessionView {
        control: child_view,
        ..
    } = remote(Call::SessionView {
        session_id: child.clone(),
    })
    .await
    .unwrap()
    else {
        panic!("missing remote child")
    };
    assert_eq!(child_view.pending_requests.len(), 1);
    assert!(projected.pending_requests.is_empty());

    assert!(
        parent_control.pending_requests.is_empty(),
        "the Request stays the child's"
    );
    let read = fixture
        .read(
            &token,
            ReadSessionCall {
                session_id: parent.clone(),
                after: None,
                limit: None,
            },
        )
        .await;
    assert_eq!(read.status, AgentSessionStatus::Waiting);
    {
        let state = fixture.engine.0.lock_state().unwrap();
        let saved = state.store.as_ref().unwrap().summaries().unwrap();
        let saved = saved.iter().find(|summary| summary.id == parent).unwrap();
        assert_eq!(
            saved.child_requests, None,
            "a restart expires every Request"
        );
    }

    let request = fixture
        .engine
        .read_session_control(&child)
        .unwrap()
        .pending_requests
        .remove(0);
    fixture.engine.ingest(
        &child,
        &request.turn_id,
        ProviderEvent::TextCompleted {
            text: "I found a duplicate retry.".into(),
        },
    );
    let entry = fixture.read_entries(&parent).remove(0).subagent.unwrap();
    assert_eq!(
        entry.last_message.as_deref(),
        Some("I found a duplicate retry.")
    );
    assert_eq!(entry.progress.as_deref(), Some("Read src/lib.rs"));
    // A command shows as itself, not as the shell line that wraps it.
    fixture.engine.ingest(
        &child,
        &request.turn_id,
        ProviderEvent::ItemUpdated {
            completed: false,
            reference: "tests".into(),
            item_kind: ItemKind::CommandExecution,
            text: String::new(),
            work: Some(WorkItem {
                title: "/bin/zsh -lc 'cargo test'".into(),
                status: WorkStatus::Running,
                output: String::new(),
                output_dropped_bytes: 0,
                changes: vec![],
                action: Some(ToolAction::new(ToolActionKind::Command, "cargo test", None)),
            }),
        },
    );
    let entry = fixture.read_entries(&parent).remove(0).subagent.unwrap();
    assert_eq!(entry.progress.as_deref(), Some("Running cargo test"));
    let receipt = fixture.engine.dispatch(Command::AnswerRequest {
        command_id: id(),
        session_id: child.clone(),
        request_id: request.id,
        option_id: "allow".into(),
    });
    assert!(receipt.accepted, "{receipt:?}");
    until(|| fixture.child_requests(&parent).is_none()).await;
    assert!(
        fixture
            .engine
            .read_session_control(&child)
            .unwrap()
            .pending_requests
            .is_empty()
    );

    fixture.script.release("hold:asking child");
    until(|| {
        fixture
            .tasks(&parent)
            .iter()
            .any(|task| task.state == TaskState::Completed)
    })
    .await;
    let entry = fixture.read_entries(&parent).remove(0);
    let entry = entry.subagent.unwrap();
    assert_eq!(entry.state, SubagentState::Completed);
    assert_eq!(entry.progress, None, "a settled child reports no progress");
    fixture.script.release("hold:parent");
}

/// A parent counts the tasks it delegated that still run, live only, so its
/// row can show them once its own Turn has ended; the count goes when the
/// task settles.
#[tokio::test]
async fn a_parent_counts_its_running_tasks_past_its_own_turn() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    fixture
        .delegate(&token, delegate_call("hold:child"))
        .await
        .unwrap();
    let running = || {
        fixture
            .engine
            .read_session_control(&parent)
            .unwrap()
            .summary
            .running_delegated_tasks
    };
    until(|| running() == Some(1)).await;

    fixture.script.release("hold:parent");
    fixture.settled(&parent, 0).await;
    assert_eq!(
        running(),
        Some(1),
        "the parent's ended Turn leaves its task running"
    );
    {
        let state = fixture.engine.0.lock_state().unwrap();
        let saved = state.store.as_ref().unwrap().summaries().unwrap();
        let saved = saved.iter().find(|summary| summary.id == parent).unwrap();
        assert_eq!(saved.running_delegated_tasks, None, "live only");
    }

    fixture.script.release("hold:child");
    until(|| {
        fixture
            .tasks(&parent)
            .iter()
            .all(|task| task.state == TaskState::Completed)
    })
    .await;
    until(|| running().is_none()).await;
}

/// After its task settles, a child's Requests are the user's own work
/// there: one the user's own message opens in the child never shows in the
/// parent, nor counts it waiting (sixth outside review).
#[tokio::test]
async fn a_settled_childs_requests_stay_out_of_its_parent() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let task = fixture
        .delegate(&token, delegate_call("hold:child"))
        .await
        .unwrap();
    let child = task.session_id.clone();
    fixture.script.release("hold:child");
    until(|| {
        fixture
            .tasks(&parent)
            .iter()
            .all(|task| task.state == TaskState::Completed)
    })
    .await;

    fixture.follow(&child, "hold:asking the user");
    until(|| {
        !fixture
            .engine
            .read_session_control(&child)
            .unwrap()
            .pending_requests
            .is_empty()
    })
    .await;
    // The parent's summary follows the child's commit in the same hold of
    // the lock, so it shows nothing now and never will for this Request.
    assert_eq!(fixture.child_requests(&parent), None);
    fixture.script.release("hold:parent");
    fixture.script.release("hold:asking the user");
}

/// Once the parent's own Turn has ended, its child's open Request still
/// keeps it waiting for the user, as its row shows, and an agent reading it
/// reads it waiting (sixth outside review).
#[tokio::test]
async fn an_idle_parent_whose_child_asks_reads_waiting() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    fixture.delegate(&token, asking("Child")).await.unwrap();
    until(|| fixture.child_requests(&parent).is_some()).await;
    fixture.script.release("hold:parent");
    // The card remains visible without waking the parent to review it.
    fixture.settled(&parent, 0).await;
    let (_, reader) = fixture.session("hold:reader").await;
    let read = fixture
        .read(
            &reader,
            ReadSessionCall {
                session_id: parent.clone(),
                after: None,
                limit: None,
            },
        )
        .await;
    assert_eq!(read.status, AgentSessionStatus::Waiting);
    fixture.script.release("hold:reader");
    fixture.script.release("hold:asking child");
}
