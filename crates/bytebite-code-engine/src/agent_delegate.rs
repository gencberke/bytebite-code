//! `delegate` (GEN-69): an agent hands a brief to a child Session it owns as
//! a delegated task. The child starts as `start_session`'s Session does
//! (`agent_session_start`): the same settings, admission and Turn fence. Its
//! task, the child Session, the child's first Turn, the child entry in the
//! caller's Turn and the call's receipt commit in one transaction. The child
//! receives only the brief, with a role line for a role other than `general`
//! (T3 `taskPrompt`); nothing of the parent's history is copied.
use super::agent_calls::{endpoint_error, invalid};
use super::agent_credentials::{CallerScope, TokenHash};
use super::agent_session_start::{Started, caller_request_id};
use super::agent_task_wait::WaitHold;
use super::delegated_tasks::{self, DelegatedTask, DeliveryState, TaskState};
use super::{Engine, State, id};
use bytebite_code_contracts::agent_calls::{
    AGENT_MESSAGE_CHARACTERS, AGENT_TITLE_CHARACTERS, AgentCall, AgentCallError, AgentCallFailure,
    AgentDelegate, AgentDelegationLimits, AgentErrorCode, AgentIsolation, AgentStart,
    AgentTaskRole, DelegateCall, StartSessionCall,
};
use bytebite_code_contracts::{
    DelegatedBy, EntityUpdate, Item, ItemKind, Subagent, SubagentOrigin, SubagentState,
};
use sha2::{Digest, Sha256};

/// What `delegate` tells the agent to do next (spec; T3
/// `ORCHESTRATOR_MCP_RUNNING_TASK_NEXT`): wait for it in this Turn when the
/// work needs it (the owner's answer of 2026-12-08).
pub(super) const NEXT: &str = "Call task_wait when you need its result to go on in this Turn. A result you have not read when your Turn ends comes to you as a message.";

/// What a child Session's start carries beyond `start_session`'s input.
pub(super) struct Delegation {
    /// The child's first message: the brief with its role line.
    pub(super) prompt: String,
    brief: String,
    role: Option<AgentTaskRole>,
    isolation: AgentIsolation,
    /// A waiting `delegate`'s place, recorded open in the commit that
    /// starts the task, so no push of its result comes first.
    pub(super) hold: Option<WaitHold>,
}

impl Delegation {
    /// A later task on a child Session that keeps its context: the message
    /// is the whole brief, in the role and workspace of the child's
    /// `earlier` task.
    pub(super) fn follow_up(message: &str, earlier: Option<&DelegatedTask>) -> Self {
        Self {
            prompt: message.to_string(),
            brief: message.to_string(),
            role: earlier.and_then(|task| task.role),
            isolation: earlier.map(|task| task.isolation).unwrap_or_default(),
            hold: None,
        }
    }
}

impl Engine {
    /// Where the caller stands against the delegation limits: its depth
    /// below the Session the user started, and the tasks running in that
    /// Session's tree (`capabilities`).
    pub(super) fn delegation_limits(
        &self,
        state: &mut State,
        scope: &CallerScope,
    ) -> Result<AgentDelegationLimits, AgentCallFailure> {
        let limits = state.delegation_limits;
        let depth = delegated_tasks::depth(state, &scope.session_id);
        let root = delegated_tasks::root(state, &scope.session_id).to_string();
        let running = match delegated_tasks::running_in_tree(state, &root) {
            Ok(running) => running,
            Err(error) => {
                self.fail_storage_read(state, &error);
                return Err(endpoint_error());
            }
        };
        Ok(AgentDelegationLimits {
            can_delegate: depth < limits.depth && running < limits.running,
            depth,
            max_depth: limits.depth,
            running_tasks: running,
            max_running_tasks: limits.running,
        })
    }

    /// `limit_reached` when the caller is a delegated child past the depth
    /// limit (the owner's depth 1: a child does not delegate), or its tree
    /// already runs the most tasks. Checked at entry and again at commit.
    pub(super) fn check_delegation_limits(
        &self,
        state: &mut State,
        scope: &CallerScope,
    ) -> Result<(), AgentCallFailure> {
        let limits = self.delegation_limits(state, scope)?;
        if limits.depth >= limits.max_depth {
            return Err(AgentCallError::new(
                AgentErrorCode::LimitReached,
                "You work for a delegated task, and a delegated task cannot delegate further. \
                 Do the work in this Session.",
            )
            .into());
        }
        if limits.running_tasks >= limits.max_running_tasks {
            return Err(AgentCallError::new(
                AgentErrorCode::LimitReached,
                format!(
                    "{} delegated tasks already run under this Session. Wait for one to end, \
                     or cancel one with task_cancel.",
                    limits.running_tasks
                ),
            )
            .into());
        }
        Ok(())
    }

    /// Runs on a blocking thread: the version check in between holds no lock.
    pub(super) fn agent_delegate(
        &self,
        scope: &CallerScope,
        hash: &TokenHash,
        delegate: DelegateCall,
        hold: Option<WaitHold>,
    ) -> Result<AgentDelegate, AgentCallFailure> {
        if delegate.brief.trim().is_empty() {
            return Err(invalid("Give the task a brief."));
        }
        if delegate.brief.chars().count() > AGENT_MESSAGE_CHARACTERS {
            return Err(invalid(format!(
                "A brief is at most {AGENT_MESSAGE_CHARACTERS} characters."
            )));
        }
        caller_request_id(delegate.request_id.as_deref())?;
        if let Some(title) = &delegate.title
            && (title.trim().is_empty() || title.chars().count() > AGENT_TITLE_CHARACTERS)
        {
            return Err(invalid(format!(
                "Leave `title` out or give it 1 to {AGENT_TITLE_CHARACTERS} characters."
            )));
        }
        let isolation = delegate.isolation.unwrap_or_default();
        if isolation == AgentIsolation::Worktree {
            // A child in its own worktree waits for the worktree slice.
            return Err(invalid(
                "A task in its own worktree is not available yet; use `shared`.",
            ));
        }
        // Hashed before the lock: a brief can be up to the endpoint's 1 MiB.
        let digest = delegate.request_id.as_ref().map(|_| digest(&delegate));
        let delegation = Delegation {
            prompt: prompt(&delegate.brief, delegate.role),
            brief: delegate.brief.clone(),
            role: delegate.role,
            isolation,
            hold,
        };
        let start = StartSessionCall {
            message: delegate.brief,
            provider_instance: delegate.provider_instance,
            model: delegate.model,
            effort: delegate.effort,
            permission_level: delegate.permission_level,
            title: delegate.title,
            request_id: delegate.request_id,
        };
        match self.start_agent_session(scope, hash, start, digest, Some(delegation))? {
            Started::Delegated(reply) => Ok(reply),
            Started::Session(_) => Err(endpoint_error()),
        }
    }
}

/// The child's lineage, its entry in the caller's working Turn
/// `caller_turn`, its task and the receipt, for the commit that starts the
/// child's Turn `started`: the first of a new child Session, or a later
/// one of a child whose earlier task has settled.
pub(super) fn delegated_parts(
    state: &State,
    scope: &CallerScope,
    caller_turn: &str,
    title: &str,
    delegation: Delegation,
    started: &AgentStart,
    timestamp: f64,
) -> Result<(DelegatedBy, EntityUpdate, DelegatedTask, AgentDelegate), AgentCallFailure> {
    let parent = state
        .sessions
        .get(&scope.session_id)
        .ok_or_else(endpoint_error)?;
    // After the caller's own Items so far: two calls in one Turn keep their order.
    let position = u32::try_from(parent.next_item).map_err(|_| endpoint_error())?;
    let task_id = id();
    let entry = Item {
        delegated_task_ids: None,
        child_request: None,
        attachments: None,
        skills: None,
        position,
        completed: false,
        id: id(),
        session_id: scope.session_id.clone(),
        turn_id: caller_turn.to_string(),
        kind: ItemKind::Subagent,
        text: String::new(),
        created_at_ms: timestamp,
        provider_reference: None,
        work: None,
        subagent: Some(Subagent {
            origin: Some(SubagentOrigin::Delegated),
            task_id: Some(task_id.clone()),
            child_session_id: Some(started.session_id.clone()),
            provider_instance: Some(started.provider_instance.clone()),
            provider: Some(started.provider.clone()),
            state: SubagentState::Running,
            title: title.to_string(),
            role: delegation.role.map(|role| role_name(role).to_string()),
            brief: super::subagents::entry_brief(delegation.brief),
            model: Some(started.model.clone()),
            effort: started.effort.clone(),
            progress: None,
            last_message: None,
            result: None,
            failure: None,
            total_tokens: None,
            background: false,
            started_at_ms: timestamp,
            ended_at_ms: None,
            unreported: vec![],
            lost_at: None,
        }),
        child_item_id: None,
        sender_session_id: None,
        compaction: None,
    };
    let task = DelegatedTask {
        id: task_id.clone(),
        parent_session_id: scope.session_id.clone(),
        origin_turn_id: caller_turn.to_string(),
        entry_item_id: entry.id.clone(),
        child_session_id: started.session_id.clone(),
        child_turn_id: started.turn_id.clone(),
        parent_task_id: parent
            .summary
            .delegated_by
            .as_ref()
            .map(|lineage| lineage.task_id.clone()),
        brief: delegation.prompt,
        role: delegation.role,
        title: title.to_string(),
        provider_instance: started.provider_instance.clone(),
        provider: started.provider.clone(),
        model: started.model.clone(),
        effort: started.effort.clone(),
        runtime_mode: started.runtime_mode.clone(),
        interaction_mode: started.interaction_mode,
        isolation: delegation.isolation,
        state: TaskState::Running,
        result: None,
        result_item_id: None,
        result_truncated: false,
        failure: None,
        started_at_ms: timestamp,
        settled_at_ms: None,
        delivery: DeliveryState::Pending,
        delivery_entry_id: None,
    };
    let reply = AgentDelegate {
        task_id: task_id.clone(),
        session_id: started.session_id.clone(),
        turn_id: started.turn_id.clone(),
        provider_instance: started.provider_instance.clone(),
        provider: started.provider.clone(),
        model: started.model.clone(),
        effort: started.effort.clone(),
        runtime_mode: started.runtime_mode.clone(),
        interaction_mode: started.interaction_mode,
        replayed: false,
        task: None,
        next: Some(NEXT.into()),
    };
    let lineage = DelegatedBy {
        parent_session_id: scope.session_id.clone(),
        task_id,
    };
    let entry = EntityUpdate::ItemChanged {
        session_id: scope.session_id.clone(),
        item: entry,
    };
    Ok((lineage, entry, task, reply))
}

/// The child's first message (T3 `taskPrompt`).
fn prompt(brief: &str, role: Option<AgentTaskRole>) -> String {
    match role {
        None | Some(AgentTaskRole::General) => brief.to_string(),
        Some(role) => format!(
            "Act as the {} sub-agent for this task.\n\n{brief}",
            role_name(role)
        ),
    }
}

fn role_name(role: AgentTaskRole) -> &'static str {
    match role {
        AgentTaskRole::Implementation => "implementation",
        AgentTaskRole::Research => "research",
        AgentTaskRole::Review => "review",
        AgentTaskRole::Design => "design",
        AgentTaskRole::Test => "test",
        AgentTaskRole::General => "general",
    }
}

/// The digest of the tool and everything but the `request_id` and `wait`,
/// with the default isolation spelled out so leaving it out repeats
/// `shared`. A retry that waits, or no longer waits, is the same request.
fn digest(delegate: &DelegateCall) -> String {
    let call = AgentCall::Delegate(DelegateCall {
        request_id: None,
        wait: false,
        isolation: Some(delegate.isolation.unwrap_or_default()),
        ..delegate.clone()
    });
    let encoded = serde_json::to_vec(&call).unwrap_or_default();
    Sha256::digest(&encoded)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
