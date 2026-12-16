//! What waits for an agent besides the reply it asked for (GEN-69, D-79):
//! the delegated tasks that ended and whose result it has not read, and
//! the running ones whose child asks something it was not shown. A push
//! takes both into a working Turn; what could not be pushed (a Turn that
//! takes no steering, a provider that refused or never confirmed a push)
//! would otherwise wait for the Turn's end. Named in the next reply of any
//! tool of the app's, the agent fetches it with `task_wait`, which returns
//! at once. Read from the caller's queue in memory: nothing is acknowledged
//! or told by naming it here.
use super::agent_calls::endpoint_error;
use super::agent_credentials::AcceptedCredential;
use super::agent_task_wait::active_delivery_entry_id;
use super::child_request_notices::still_open;
use super::steering::pending_queue_message;
use super::{Engine, State};
use bytebite_code_contracts::agent_calls::{AGENT_WAITED_TASKS, AgentPending};

const NEXT: &str = "Call task_wait: it returns these at once.";

/// The tasks waiting for `session`'s agent in its queue, apart from an
/// entry being pushed now; at most as many of each kind as one `task_wait`
/// names.
fn pending(state: &State, session_id: &str) -> Option<AgentPending> {
    let summary = &state.sessions.get(session_id)?.summary;
    let turn = state.runtime_turn(session_id);
    let active_delivery = active_delivery_entry_id(state, session_id);
    let (mut ended, mut asking) = (vec![], vec![]);
    for entry in &summary.queue.entries {
        if pending_queue_message(summary, &entry.id) || active_delivery == Some(entry.id.as_str()) {
            continue;
        }
        if let Some(task_ids) = &entry.delegated_task_ids {
            // A wait reply already offers these results and tells the caller
            // to confirm them. They remain replayable if that reply was lost.
            ended.extend(
                task_ids
                    .iter()
                    .filter(|id| !turn.is_some_and(|turn| turn.offered_results.contains(*id)))
                    .cloned(),
            );
        } else if let (Some(request_id), Some(child)) =
            (&entry.child_request_id, &entry.sender_session_id)
            && still_open(state, session_id, entry)
            && !state.reported_requests.told(session_id, request_id)
            && let Some(task_id) = state.running_tasks.id_of_child(child)
            && !asking.iter().any(|known| known == task_id)
        {
            asking.push(task_id.to_string());
        }
    }
    ended.truncate(AGENT_WAITED_TASKS);
    asking.truncate(AGENT_WAITED_TASKS);
    (!ended.is_empty() || !asking.is_empty()).then(|| AgentPending {
        ended_task_ids: ended,
        asking_task_ids: asking,
        next: NEXT.into(),
    })
}

impl Engine {
    /// What waits for the caller's agent, for the endpoint to add to a
    /// tool's reply; none when nothing does or its credential no longer
    /// holds.
    pub async fn agent_pending(&self, credential: &AcceptedCredential) -> Option<AgentPending> {
        self.locked(credential, |_, state, scope| {
            pending(state, &scope.session_id).ok_or_else(endpoint_error)
        })
        .await
        .ok()
    }
}
