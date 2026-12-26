//! `delegate` against the real engine (GEN-69, commit only), on the scripted
//! peers of the agent call tests: what the child's provider receives, the
//! settings the child takes, the Turn fence through the version check, and
//! the task, child Session, child entry and receipt committed as one.
use super::*;
use crate::delegated_tasks::{self, DelegatedTask, DeliveryState, TaskState};
use bytebite_code_contracts::agent_calls::{
    AgentCapabilities, AgentDelegate, AgentIsolation, AgentTaskRole, DelegateCall,
};
use bytebite_code_contracts::{DelegatedBy, Subagent, SubagentOrigin, SubagentState};

pub(super) fn delegate_call(brief: &str) -> DelegateCall {
    DelegateCall {
        brief: brief.into(),
        provider_instance: None,
        model: None,
        effort: None,
        permission_level: None,
        title: None,
        role: None,
        isolation: None,
        request_id: None,
        wait: false,
    }
}

impl Fixture {
    pub(super) async fn delegate(
        &self,
        token: &str,
        delegate: DelegateCall,
    ) -> Result<AgentDelegate, AgentCallFailure> {
        match self.call(token, AgentCall::Delegate(delegate)).await {
            Ok(Some(AgentReply::Delegate(reply))) => Ok(reply),
            Ok(other) => panic!("unexpected answer {other:?}"),
            Err(failure) => Err(failure),
        }
    }

    /// The tasks the Session delegated, as the store holds them.
    pub(super) fn tasks(&self, parent: &str) -> Vec<DelegatedTask> {
        let state = self.engine.0.lock_state().unwrap();
        delegated_tasks::of_parent(&state.store.as_ref().unwrap().connection, parent).unwrap()
    }

    /// The Session's saved delegated child entries, in order.
    pub(super) fn entries(&self, parent: &str) -> Vec<(Item, Subagent)> {
        let mut entries: Vec<_> = self
            .saved_items(parent)
            .into_iter()
            .filter_map(|item| {
                let subagent = item.subagent.clone()?;
                (subagent.origin == Some(SubagentOrigin::Delegated)).then_some((item, subagent))
            })
            .collect();
        entries.sort_by_key(|(item, _)| item.position);
        entries
    }

    pub(super) fn working_turn(&self, session: &str) -> String {
        self.engine
            .read_session_control(session)
            .unwrap()
            .latest_turn
            .unwrap()
            .id
    }

    /// Let delegated children delegate `depth` levels deep, past the
    /// owner's depth 1, for the engine paths a deeper tree takes.
    pub(super) fn allow_depth(&self, depth: u32) {
        self.engine.0.lock_state().unwrap().delegation_limits.depth = depth;
    }

    pub(super) async fn capabilities(&self, token: &str) -> AgentCapabilities {
        match self
            .call(token, AgentCall::Capabilities(Default::default()))
            .await
        {
            Ok(Some(AgentReply::Capabilities(reply))) => reply,
            other => panic!("unexpected answer {other:?}"),
        }
    }

    pub(super) async fn received_all(&self, texts: &[&str]) {
        until(|| {
            let prompts = self.script.prompts.lock().unwrap();
            texts
                .iter()
                .all(|text| prompts.iter().any(|(_, prompt)| prompt == text))
        })
        .await;
    }
}

#[tokio::test]
async fn a_delegated_child_gets_only_its_brief_and_commits_with_its_task_and_entry() {
    let (fixture, _store) = checked_fixture().await;
    let (caller, token) = fixture.session_in("edits", "hold:caller").await;
    let caller_turn = fixture.working_turn(&caller);
    let caller_model = fixture
        .engine
        .read_session_control(&caller)
        .unwrap()
        .summary
        .latest_model_selection;
    let before = fixture.script.prompts.lock().unwrap().len();

    let reviewed = fixture
        .delegate(
            &token,
            DelegateCall {
                role: Some(AgentTaskRole::Review),
                title: Some("Review the diff".into()),
                ..delegate_call("check the diff")
            },
        )
        .await
        .unwrap();
    let general = fixture
        .delegate(
            &token,
            DelegateCall {
                role: Some(AgentTaskRole::General),
                ..delegate_call("hold:general brief")
            },
        )
        .await
        .unwrap();
    // Settings are the caller's, as for `start_session`.
    assert_eq!(
        (
            reviewed.provider_instance.as_str(),
            reviewed.provider.as_str()
        ),
        ("default", "Peer")
    );
    assert_eq!(reviewed.model, caller_model.model);
    assert_eq!(reviewed.effort, caller_model.effort);
    assert_eq!(reviewed.runtime_mode.as_deref(), Some("edits"));
    assert_eq!(reviewed.interaction_mode, Some(InteractionMode::Default));
    assert!(
        !reviewed.replayed
            && reviewed
                .next
                .as_deref()
                .is_some_and(|next| next.contains("task_wait"))
    );

    // Each child's provider receives its brief and, for a role but
    // `general`, the role line; nothing of the caller's Turn.
    let role_prompt = "Act as the review sub-agent for this task.\n\ncheck the diff";
    fixture
        .received_all(&[role_prompt, "hold:general brief"])
        .await;
    let mut received: Vec<String> = fixture.script.prompts.lock().unwrap()[before..]
        .iter()
        .map(|(_, prompt)| prompt.clone())
        .collect();
    received.sort();
    assert_eq!(received, [role_prompt, "hold:general brief"]);

    for (reply, title) in [(&reviewed, Some("Review the diff")), (&general, None)] {
        let child = fixture
            .engine
            .read_session_control(&reply.session_id)
            .unwrap();
        assert_eq!(
            child.summary.created_by_session_id.as_deref(),
            Some(caller.as_str())
        );
        assert_eq!(
            child.summary.delegated_by,
            Some(DelegatedBy {
                parent_session_id: caller.clone(),
                task_id: reply.task_id.clone(),
            })
        );
        let first = child.latest_turn.unwrap();
        assert_eq!(first.id, reply.turn_id);
        // The brief is the caller's agent's message, not the user's own (GEN-69).
        assert_eq!(
            first.user_message.unwrap().sender_session_id.as_deref(),
            Some(caller.as_str())
        );
        if let Some(title) = title {
            assert_eq!(child.summary.title, title);
        }
    }

    // The entries sit in the calling Turn in call order.
    let entries = fixture.entries(&caller);
    let tasks = fixture.tasks(&caller);
    assert_eq!(entries.len(), 2);
    assert!(entries[0].0.position < entries[1].0.position);
    for ((item, entry), (task, reply, role, brief)) in entries.iter().zip([
        (&tasks[0], &reviewed, Some("review"), "check the diff"),
        (&tasks[1], &general, Some("general"), "hold:general brief"),
    ]) {
        assert_eq!(item.turn_id, caller_turn);
        assert_eq!(entry.task_id.as_deref(), Some(reply.task_id.as_str()));
        assert_eq!(
            entry.child_session_id.as_deref(),
            Some(reply.session_id.as_str())
        );
        assert_eq!(entry.provider_instance.as_deref(), Some("default"));
        assert_eq!(entry.provider.as_deref(), Some("Peer"));
        assert_eq!(entry.role.as_deref(), role);
        assert_eq!(entry.brief.as_deref(), Some(brief));
        assert_eq!(entry.model.as_deref(), Some(reply.model.as_str()));
        assert!(reply.effort.is_some());
        assert_eq!(entry.effort, reply.effort);

        assert_eq!(task.id, reply.task_id);
        assert_eq!(task.origin_turn_id, caller_turn);
        assert_eq!(task.entry_item_id, item.id);
        assert_eq!(task.child_session_id, reply.session_id);
        assert_eq!(task.child_turn_id, reply.turn_id);
        assert_eq!(task.parent_task_id, None);
        assert_eq!(task.isolation, AgentIsolation::Shared);
    }
    // The held child still runs; the other may already have settled.
    assert!(!entries[1].0.completed);
    assert_eq!(entries[1].1.state, SubagentState::Running);
    assert_eq!(
        (tasks[1].state, tasks[1].delivery),
        (TaskState::Running, DeliveryState::Pending)
    );
    assert_eq!(tasks[0].brief, role_prompt);
    assert_eq!(tasks[1].brief, "hold:general brief");

    // The caller's Turn ending leaves its delegated children running: they
    // are Sessions of their own, not the caller's runtime's work.
    fixture.script.release("hold:caller");
    // The settled review's delivery Turn may start at once after it.
    until(|| {
        fixture
            .engine
            .read_session_control(&caller)
            .ok()
            .and_then(|control| control.latest_turn)
            .is_some_and(|turn| turn.position > 1 || !turn.status.is_active())
    })
    .await;
    let (item, entry) = &fixture.entries(&caller)[1];
    assert!(!item.completed);
    assert_eq!((entry.state, entry.lost_at), (SubagentState::Running, None));
    fixture.script.release("hold:general brief");
}

#[tokio::test]
async fn delegate_steps_down_never_widens_and_refuses_what_it_cannot_start() {
    let (fixture, _store) = checked_fixture().await;
    let (caller, token) = fixture.session_in("edits", "hold:caller").await;
    let before = fixture.session_count();
    for (call, expected) in [
        (
            DelegateCall {
                permission_level: Some("full".into()),
                ..delegate_call("wider")
            },
            AgentErrorCode::PermissionEscalationDenied,
        ),
        (
            DelegateCall {
                model: Some("nope".into()),
                ..delegate_call("unknown model")
            },
            AgentErrorCode::ModelUnavailable,
        ),
        (delegate_call(" \n"), AgentErrorCode::InvalidRequest),
        (delegate_call("/compact"), AgentErrorCode::InvalidRequest),
        (
            DelegateCall {
                title: Some("t".repeat(513)),
                ..delegate_call("long title")
            },
            AgentErrorCode::InvalidRequest,
        ),
        (
            DelegateCall {
                isolation: Some(AgentIsolation::Worktree),
                ..delegate_call("own worktree")
            },
            AgentErrorCode::InvalidRequest,
        ),
    ] {
        assert_eq!(code(fixture.delegate(&token, call).await), expected);
    }
    assert_eq!(fixture.session_count(), before);
    assert!(fixture.tasks(&caller).is_empty());
    assert!(fixture.entries(&caller).is_empty());

    // Another instance without the caller's level steps down to the
    // broadest it offers below it.
    let other = fixture
        .delegate(
            &token,
            DelegateCall {
                provider_instance: Some("second".into()),
                ..delegate_call("other")
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (
            other.provider_instance.as_str(),
            other.runtime_mode.as_deref()
        ),
        ("second", Some("ask"))
    );
    assert_eq!(
        fixture.tasks(&caller)[0].runtime_mode.as_deref(),
        Some("ask")
    );

    // Plan is inherited, and refused where the target has none.
    let plan = WorkModes {
        runtime_mode: "safe".into(),
        interaction_mode: InteractionMode::Plan,
    };
    let (_, planner) = fixture.session_with(plan, "hold:planner").await;
    let planned = fixture
        .delegate(&planner, delegate_call("planned"))
        .await
        .unwrap();
    assert_eq!(planned.interaction_mode, Some(InteractionMode::Plan));
    assert_eq!(
        code(
            fixture
                .delegate(
                    &planner,
                    DelegateCall {
                        provider_instance: Some("second".into()),
                        ..delegate_call("planned elsewhere")
                    },
                )
                .await
        ),
        AgentErrorCode::PermissionEscalationDenied
    );
    fixture.script.release("hold:caller");
    fixture.script.release("hold:planner");
}

/// The version check runs without the lock; a caller whose Turn settles
/// meanwhile commits no child, task or entry.
#[tokio::test]
async fn a_caller_settling_during_the_version_check_delegates_nothing() {
    let (fixture, _store) = checked_fixture().await;
    let fixture = Arc::new(fixture);
    let (caller, token) = fixture.session("hold:caller").await;
    let before = fixture.session_count();
    fixture
        .script
        .hold_probe
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let delegate = {
        let fixture = fixture.clone();
        tokio::spawn(async move { fixture.delegate(&token, delegate_call("too late")).await })
    };
    fixture.script.probe_entered.notified().await;
    fixture.script.release("hold:caller");
    fixture.settled(&caller, 0).await;
    fixture.script.probe_release.notify_one();
    assert_eq!(
        code(delegate.await.unwrap()),
        AgentErrorCode::CallerNotActive
    );
    assert_eq!(fixture.session_count(), before);
    assert!(fixture.tasks(&caller).is_empty());
    assert!(fixture.entries(&caller).is_empty());
}

/// A `request_id` answers a retry with the first receipt, before and after
/// a restart, and the task, child and entry exist once.
#[tokio::test]
async fn a_delegate_request_id_creates_one_task_also_after_a_restart() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let fixture = fixture_in(workspace.path(), Some(store.path()));
    fixture.checked().await;
    let (caller, token) = fixture.session("hold:caller").await;
    let call = DelegateCall {
        request_id: Some("task-1".into()),
        ..delegate_call("hold:child")
    };
    let first = fixture.delegate(&token, call.clone()).await.unwrap();
    // Leaving `isolation` out is the same call as `shared`.
    let again = fixture
        .delegate(
            &token,
            DelegateCall {
                isolation: Some(AgentIsolation::Shared),
                ..call.clone()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        again,
        AgentDelegate {
            replayed: true,
            ..first.clone()
        }
    );
    // Other input, or another tool, under the same id conflicts.
    let changed = DelegateCall {
        role: Some(AgentTaskRole::Test),
        ..call.clone()
    };
    assert_eq!(
        code(fixture.delegate(&token, changed).await),
        AgentErrorCode::RequestConflict
    );
    let start = StartSessionCall {
        request_id: Some("task-1".into()),
        ..start_call("hold:child")
    };
    assert_eq!(
        code(fixture.start_session(&token, start).await),
        AgentErrorCode::RequestConflict
    );
    let sessions = fixture.session_count();
    fixture.engine.shutdown().await;
    drop(fixture);

    let fixture = fixture_on(workspace.path(), Some(store.path()), &RELAUNCHED);
    fixture.checked().await;
    // The child Quit interrupted delivers its result once the user resumes.
    fixture.engine.dispatch(Command::ResumeQueue {
        command_id: id(),
        session_id: caller.clone(),
    });
    fixture.settled(&caller, 1).await;
    fixture.follow(&caller, "hold:caller again");
    fixture.received_all(&["hold:caller again"]).await;
    let token = fixture.script.token("hold:caller again");
    let replayed = fixture.delegate(&token, call).await.unwrap();
    assert_eq!(
        replayed,
        AgentDelegate {
            replayed: true,
            ..first.clone()
        }
    );
    assert_eq!(fixture.session_count(), sessions);
    let tasks = fixture.tasks(&caller);
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].id, first.task_id);
    assert_eq!(
        fixture.engine.0.lock_state().unwrap().sessions[&first.session_id]
            .summary
            .delegated_by
            .as_ref()
            .map(|lineage| lineage.task_id.clone()),
        Some(first.task_id.clone())
    );
    // A restart does not lose the entry as it does a provider's child: its
    // task, not the caller's runtime, says what became of it.
    let entries = fixture.entries(&caller);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].1.lost_at, None);
    fixture.script.release("hold:caller again");
}

/// Depth 1 (owner, 2026-12-07): a delegated child's `delegate` is refused
/// with `limit_reached`, commits nothing, and `capabilities` says so. Past
/// the limit, which only a test raises, a child's task names the child's
/// own task as its parent task.
#[tokio::test]
async fn a_delegated_child_cannot_delegate_and_capabilities_says_so() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let child = fixture
        .delegate(&token, delegate_call("hold:child"))
        .await
        .unwrap();
    fixture.received_all(&["hold:child"]).await;
    let child_token = fixture.script.token("hold:child");

    let own = fixture.capabilities(&token).await.delegation;
    assert_eq!(
        (
            own.can_delegate,
            own.depth,
            own.max_depth,
            own.running_tasks
        ),
        (true, 0, 1, 1)
    );
    let childs = fixture.capabilities(&child_token).await.delegation;
    assert_eq!((childs.can_delegate, childs.depth), (false, 1));

    let sessions = fixture.session_count();
    let refused = fixture
        .delegate(&child_token, delegate_call("grandchild"))
        .await;
    assert_eq!(code(refused), AgentErrorCode::LimitReached);
    assert_eq!(fixture.session_count(), sessions);
    assert!(fixture.tasks(&child.session_id).is_empty());
    assert_eq!(fixture.tasks(&parent).len(), 1);

    fixture.allow_depth(2);
    let grandchild = fixture
        .delegate(&child_token, delegate_call("grandchild"))
        .await
        .unwrap();
    let nested = fixture.tasks(&child.session_id);
    assert_eq!(nested.len(), 1);
    assert_eq!(nested[0].id, grandchild.task_id);
    assert_eq!(
        nested[0].parent_task_id.as_deref(),
        Some(child.task_id.as_str())
    );
    fixture.script.release("hold:child");
    fixture.script.release("hold:parent");
}

/// Eight delegated tasks run at once under one Session the user started;
/// the ninth is refused until one of them ends.
#[tokio::test]
async fn the_ninth_running_task_of_a_tree_waits_for_one_to_end() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let briefs: Vec<String> = (1..=8).map(|index| format!("hold:task {index}")).collect();
    let mut tasks = vec![];
    for brief in &briefs {
        tasks.push(
            fixture
                .delegate(&token, delegate_call(brief))
                .await
                .unwrap(),
        );
    }
    let limits = fixture.capabilities(&token).await.delegation;
    assert_eq!(
        (
            limits.can_delegate,
            limits.running_tasks,
            limits.max_running_tasks
        ),
        (false, 8, 8)
    );
    assert_eq!(
        code(fixture.delegate(&token, delegate_call("ninth")).await),
        AgentErrorCode::LimitReached
    );
    assert_eq!(fixture.tasks(&parent).len(), 8);

    fixture
        .received_all(&briefs.iter().map(String::as_str).collect::<Vec<_>>())
        .await;
    fixture.script.release(&briefs[0]);
    until(|| {
        fixture
            .tasks(&parent)
            .iter()
            .any(|task| task.id == tasks[0].task_id && task.state != TaskState::Running)
    })
    .await;
    fixture
        .delegate(&token, delegate_call("ninth"))
        .await
        .unwrap();
    assert_eq!(fixture.tasks(&parent).len(), 9);
    for brief in &briefs[1..] {
        fixture.script.release(brief);
    }
    fixture.script.release("hold:parent");
}

/// A child its delegate call gave no title takes its generated title: its
/// own Session, its task (`task_status` reads it) and its line in the
/// parent name it alike, saved (GEN-69). A child given a title keeps it.
#[tokio::test]
async fn a_childs_generated_title_names_its_task_and_its_line() {
    let (fixture, _store) = checked_fixture().await;
    let receipt = fixture.engine.dispatch(Command::SaveSetting {
        command_id: id(),
        setting: Setting {
            key: TITLE_MODEL_SETTING_KEY.into(),
            value: serde_json::json!({
                "providerInstance": "default", "model": "model-a", "effort": "low"
            }),
        },
    });
    assert!(receipt.accepted, "{receipt:?}");
    let (parent, token) = fixture.session("hold:parent").await;
    let untitled = fixture
        .delegate(&token, delegate_call("hold:named:Crate review"))
        .await
        .unwrap();
    let titled = fixture
        .delegate(
            &token,
            DelegateCall {
                title: Some("Given".into()),
                ..delegate_call("hold:named:Not this")
            },
        )
        .await
        .unwrap();
    let title_of = |task_id: &str| {
        fixture
            .tasks(&parent)
            .into_iter()
            .find(|task| task.id == task_id)
            .unwrap()
            .title
    };
    until(|| title_of(&untitled.task_id) == "Crate review").await;
    let line = |child: &str| {
        fixture
            .entries(&parent)
            .into_iter()
            .find(|(_, entry)| entry.child_session_id.as_deref() == Some(child))
            .unwrap()
            .1
            .title
    };
    assert_eq!(line(&untitled.session_id), "Crate review");
    assert_eq!(
        fixture
            .engine
            .read_session_control(&untitled.session_id)
            .unwrap()
            .summary
            .title,
        "Crate review"
    );
    assert_eq!(title_of(&titled.task_id), "Given");
    assert_eq!(line(&titled.session_id), "Given");
    fixture.script.release("hold:named:Crate review");
    fixture.script.release("hold:named:Not this");
    fixture.script.release("hold:parent");
}

#[tokio::test]
async fn implicit_launch_retries_share_work_but_distinct_ids_start_new_jobs() {
    let (fixture, _store) = checked_fixture().await;
    let (caller, token) = fixture.session("hold:caller").await;
    let start = start_call("same brief");
    let first = fixture.start_session(&token, start.clone()).await.unwrap();
    let replay = fixture.start_session(&token, start).await.unwrap();
    assert!(replay.replayed);
    assert_eq!(first.session_id, replay.session_id);
    let call = delegate_call("same brief");
    let task = fixture.delegate(&token, call.clone()).await.unwrap();
    let retry = fixture
        .delegate(
            &token,
            DelegateCall {
                wait: true,
                isolation: Some(AgentIsolation::Shared),
                ..call.clone()
            },
        )
        .await
        .unwrap();
    assert!(retry.replayed);
    assert_eq!(task.task_id, retry.task_id);
    let other = fixture
        .delegate(
            &token,
            DelegateCall {
                request_id: Some("new job".into()),
                ..call
            },
        )
        .await
        .unwrap();
    assert_ne!(task.task_id, other.task_id);
    assert_eq!(fixture.tasks(&caller).len(), 2);
    for child in [first.session_id, task.session_id, other.session_id] {
        fixture.settled(&child, 0).await;
    }
    assert_eq!(fixture.script.prompts.lock().unwrap().len(), 4);
    fixture.script.release("hold:caller");
}

#[tokio::test]
async fn ask_delegates_read_only_and_never_delegates_ask() {
    let (fixture, _store) = checked_fixture().await;
    let (_, token) = fixture.session_in("manual", "hold:parent").await;
    for mode in ["manual", "edits", "full"] {
        let call = DelegateCall {
            permission_level: Some(mode.into()),
            ..delegate_call("restricted")
        };
        assert_eq!(
            code(fixture.delegate(&token, call).await),
            AgentErrorCode::PermissionEscalationDenied
        );
    }
    let task = fixture
        .delegate(&token, delegate_call("hold:inspect"))
        .await
        .unwrap();
    assert_eq!(task.runtime_mode.as_deref(), Some("safe"));
    let change = fixture.engine.dispatch(Command::ConfigureWorkModes {
        command_id: id(),
        session_id: Some(task.session_id),
        expected_provider_instance: "default".into(),
        expected_draft_revision: None,
        modes: modes("manual"),
    });
    assert!(!change.accepted);
    fixture.script.release("hold:inspect");
    fixture.script.release("hold:parent");
}
