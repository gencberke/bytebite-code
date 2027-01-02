//! Indexed startup recovery; completed history is never hydrated.
use super::{
    history_canonical, history_index,
    history_read::{HistoryRow, VerifyProjection, verify_turn_header},
    history_store::{HistoryStore, write_current_update},
};
use bytebite_code_contracts::{
    ApprovalRequest, EntityUpdate, HistoryItem, HistoryRequest, RequestStatus, SessionSummary,
    TurnStatus, WorkStatus,
};
use rusqlite::{Transaction, params};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

fn ids(
    tx: &Transaction<'_>,
    sql: &str,
    arguments: impl rusqlite::Params,
) -> Result<Vec<String>, String> {
    let mut statement = tx.prepare(sql).map_err(|e| e.to_string())?;
    let rows = statement
        .query_map(arguments, |row| row.get(0))
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}
fn bump(changes: &mut u32) -> Result<(), String> {
    *changes = changes.checked_add(1).ok_or("History sequence exhausted")?;
    Ok(())
}

struct PendingRequest {
    request: ApprovalRequest,
    header: HistoryRequest,
}
struct ActiveTurn {
    session: String,
    header: history_index::TurnHeader,
    pending: Vec<PendingRequest>,
}

#[cfg(test)]
pub(super) fn startup(
    store: &mut HistoryStore,
    summaries: &mut [SessionSummary],
    notice: &str,
    timestamp: f64,
) -> Result<(u32, HashMap<String, super::restart_continuation::Offer>), String> {
    startup_with_registry(store, summaries, None, notice, timestamp)
}

pub(super) fn startup_with_registry(
    store: &mut HistoryStore,
    summaries: &mut [SessionSummary],
    registry: Option<&super::ProviderRegistry>,
    notice: &str,
    timestamp: f64,
) -> Result<(u32, HashMap<String, super::restart_continuation::Offer>), String> {
    let tx = store.connection.transaction().map_err(|e| e.to_string())?;
    let mut sequence: u32 = tx
        .query_row("SELECT sequence FROM metadata WHERE id=1", [], |row| {
            row.get(0)
        })
        .map_err(|e| e.to_string())?;

    // Validate all candidates against indexed identities and bounded text metadata before
    // changing anything. A corrupt header must never be silently repaired by recovery.
    let active_ids = ids(
        &tx,
        "SELECT id FROM paging_turns WHERE status IN ('\"working\"','\"stopping\"') ORDER BY status,session_id,position",
        [],
    )?;
    let mut active = Vec::with_capacity(active_ids.len());
    for turn_id in active_ids {
        let (session, position, status, raw): (String, u32, String, String) = tx.query_row(
            "SELECT session_id,position,status,CASE WHEN length(CAST(header AS BLOB))<=262144 THEN header END FROM paging_turns WHERE id=?1",
            [&turn_id], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?)),
        ).map_err(|e| e.to_string())?;
        if !summaries.iter().any(|summary| summary.id == session) {
            return Err("Active Turn belongs to a missing Session".into());
        }
        let header: history_index::TurnHeader =
            serde_json::from_str(&raw).map_err(|e| format!("Invalid active Turn: {e}"))?;
        let identity = HistoryRow {
            id: turn_id.clone(),
            session_id: session.clone(),
            parent_id: None,
            position,
            kind: None,
            completed: None,
            status: Some(status),
        };
        verify_turn_header(&tx, &identity, &header).map_err(|e| e.message)?;
        if !header.status.is_active() {
            return Err("Invalid active Turn status".into());
        }
        let latest: String = tx
            .query_row(
                "SELECT id FROM paging_turns WHERE session_id=?1 ORDER BY position DESC LIMIT 1",
                [&session],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        if latest != turn_id {
            return Err("Active Turn is not the latest Turn".into());
        }
        let request_ids = ids(
            &tx,
            "SELECT id FROM paging_requests WHERE status='\"pending\"' AND session_id=?1 AND turn_id=?2 ORDER BY position",
            params![session, turn_id],
        )?;
        let mut pending = Vec::with_capacity(request_ids.len());
        for request_id in request_ids {
            let position: u32 = tx.query_row(
                "SELECT position FROM paging_requests WHERE id=?1 AND session_id=?2 AND turn_id=?3",
                params![request_id, session, turn_id], |row| row.get(0),
            ).map_err(|e| e.to_string())?;
            let payload: String = tx
                .query_row(
                    "SELECT payload FROM requests WHERE id=?1 AND session_id=?2 AND turn_id=?3",
                    params![request_id, session, turn_id],
                    |row| row.get(0),
                )
                .map_err(|e| e.to_string())?;
            let request: ApprovalRequest = serde_json::from_str(&payload)
                .map_err(|e| format!("Invalid pending Request: {e}"))?;
            drop(payload);
            if request.id != request_id
                || request.turn_id != turn_id
                || request.status != RequestStatus::Pending
            {
                return Err("Invalid pending Request identity or status".into());
            }
            let projected = history_canonical::verify_request(&tx, &session, position, &request)?;
            let identity = HistoryRow {
                id: request_id,
                session_id: session.clone(),
                parent_id: Some(turn_id.clone()),
                position,
                kind: None,
                completed: None,
                status: Some(serde_json::to_string(&request.status).map_err(|e| e.to_string())?),
            };
            projected.verify(&tx, &identity).map_err(|e| e.message)?;
            pending.push(PendingRequest {
                request,
                header: projected,
            });
        }
        active.push(ActiveTurn {
            session,
            header,
            pending,
        });
    }

    let unfinished_ids = ids(
        &tx,
        "SELECT id FROM paging_items WHERE completed=0 ORDER BY completed,session_id,turn_id,position",
        [],
    )?;
    let mut unfinished = Vec::with_capacity(unfinished_ids.len());
    for item_id in unfinished_ids {
        let (session, turn, position, kind, completed, changes_revision, raw): (String, String, u32, String, bool, Option<String>, String) = tx.query_row(
            "SELECT session_id,turn_id,position,kind,completed,changes_revision,CASE WHEN length(CAST(header AS BLOB))<=262144 THEN header END FROM paging_items WHERE id=?1",
            [&item_id], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?,row.get(5)?,row.get(6)?)),
        ).map_err(|e| e.to_string())?;
        let item: HistoryItem =
            serde_json::from_str(&raw).map_err(|e| format!("Invalid unfinished Item: {e}"))?;
        let identity = HistoryRow {
            id: item_id.clone(),
            session_id: session.clone(),
            parent_id: Some(turn.clone()),
            position,
            kind: Some(kind),
            completed: Some(completed),
            status: None,
        };
        item.verify(&tx, &identity).map_err(|e| e.message)?;
        let parent_exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM paging_turns WHERE session_id=?1 AND id=?2)",
                params![session, turn],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        if !parent_exists
            || item.completed
            || item.text.byte_length != "0"
            || !item.text.preview.is_empty()
            || item.work.is_some() != changes_revision.is_some()
        {
            return Err("Invalid unfinished Item metadata".into());
        }
        let file_count: u32 = tx
            .query_row(
                "SELECT COUNT(*) FROM paging_files WHERE item_id=?1 AND session_id=?2",
                params![item_id, session],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        if let Some(work) = &item.work {
            if work.output.byte_length != "0"
                || !work.output.preview.is_empty()
                || work.output_dropped_bytes != 0
                || work.change_count != file_count
            {
                return Err("Invalid unfinished Item output or work metadata".into());
            }
            let dirty_diff:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM paging_files f JOIN paging_texts t ON t.session_id=f.session_id AND t.owner_id=f.id AND t.field='diff' WHERE f.session_id=?1 AND f.item_id=?2 AND t.byte_length<>0)",params![session,item_id],|row|row.get(0)).map_err(|e|e.to_string())?;
            if dirty_diff {
                return Err("Invalid unfinished Item diff".into());
            }
        } else if file_count != 0 {
            return Err("Invalid unfinished Item files".into());
        }
        unfinished.push(item);
    }

    // All actionable Requests must belong to a validated active Turn. Older
    // summaries lack pendingQuestions; explicit counts must agree before any
    // recovery write, so the first published summary is always authoritative.
    let indexed_pending: i64 = tx
        .query_row(
            "SELECT count(*) FROM paging_requests WHERE status='\"pending\"'",
            [],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    let validated_pending = active.iter().try_fold(0_usize, |count, turn| {
        count
            .checked_add(turn.pending.len())
            .ok_or("Pending Request count exhausted")
    })?;
    if usize::try_from(indexed_pending).ok() != Some(validated_pending) {
        return Err("Pending Request belongs to a non-active turn".into());
    }
    let mut counts = HashMap::with_capacity(active.len());
    for turn in &active {
        let questions = turn
            .pending
            .iter()
            .filter(|request| request.request.question.is_some())
            .count();
        if counts
            .insert(turn.session.as_str(), (turn.pending.len(), questions))
            .is_some()
        {
            return Err("Session has multiple active Turns".into());
        }
    }
    for summary in summaries.iter() {
        let (requests, questions) = counts.get(summary.id.as_str()).copied().unwrap_or_default();
        if summary.pending_requests as usize != requests {
            return Err("Session pending counts do not match actionable Requests".into());
        }
        if summary.pending_questions as usize != questions {
            let count_is_present:bool=tx.query_row(
                "SELECT json_type(payload,'$.pendingQuestions') IS NOT NULL FROM sessions WHERE id=?1",
                [&summary.id], |row|row.get(0),
            ).map_err(|error|error.to_string())?;
            if count_is_present {
                return Err("Session pending counts do not match actionable Requests".into());
            }
        }
    }

    let mut interrupted = HashSet::new();
    let mut offers = HashMap::new();
    let mut changes = 0_u32;
    for mut turn in active {
        let summary = summaries
            .iter()
            .find(|summary| summary.id == turn.session)
            .expect("validated active Session");
        // A compaction is never continued after a restart (GEN-73).
        if turn.header.origin == bytebite_code_contracts::TurnOrigin::User
            && turn.header.compaction.is_none()
            && turn.header.status == TurnStatus::Working
            && turn.pending.is_empty()
            && summary.queue.entries.is_empty()
            && summary
                .provider_conversation_reference
                .as_ref()
                .is_some_and(|id| !id.trim().is_empty())
        {
            // Accepted input alone is not evidence that a provider Turn started.
            let observed: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM paging_items WHERE session_id=?1 AND turn_id=?2 AND kind<>'\"userMessage\"')",
                params![turn.session, turn.header.id], |row| row.get(0),
            ).map_err(|error| error.to_string())?;
            if observed {
                offers.insert(
                    turn.session.clone(),
                    super::restart_continuation::Offer::new(
                        turn.header.id.clone(),
                        turn.header
                            .automatic_restart_chain
                            .clone()
                            .unwrap_or_default(),
                    ),
                );
            }
        }
        for mut pending in turn.pending {
            pending.request.status = RequestStatus::Expired;
            pending.request.uncertain = pending.request.selected_option.is_some()
                || pending
                    .request
                    .question
                    .as_ref()
                    .is_some_and(|question| question.answers.is_some());
            pending.header.status = pending.request.status;
            pending.header.uncertain = pending.request.uncertain;
            let update = EntityUpdate::RequestChanged {
                session_id: turn.session.clone(),
                request: pending.request,
            };
            write_current_update(&tx, &update)?;
            tx.execute(
                "UPDATE paging_requests SET status=?2,header=?3 WHERE id=?1",
                params![
                    pending.header.id,
                    serde_json::to_string(&pending.header.status).map_err(|e| e.to_string())?,
                    serde_json::to_string(&pending.header).map_err(|e| e.to_string())?
                ],
            )
            .map_err(|e| e.to_string())?;
            bump(&mut changes)?;
        }
        turn.header.status = TurnStatus::Interrupted;
        turn.header.error = Some(history_index::put_text(
            &tx,
            &turn.session,
            &turn.header.id,
            "error",
            notice,
        )?);
        turn.header.settled_at_ms = Some(timestamp);
        turn.header.changes = super::turn_changes::lost_boundary(turn.header.changes);
        tx.execute(
            "UPDATE paging_turns SET status=?2,header=?3 WHERE id=?1",
            params![
                turn.header.id,
                serde_json::to_string(&turn.header.status).map_err(|e| e.to_string())?,
                serde_json::to_string(&turn.header).map_err(|e| e.to_string())?
            ],
        )
        .map_err(|e| e.to_string())?;
        interrupted.insert(turn.session);
        bump(&mut changes)?;
    }
    // Pending measurements have no live snapshot boundary after a restart.
    let lost = super::turn_changes::unavailable(
        bytebite_code_contracts::TurnChangesUnavailableReason::LostBoundary,
    );
    let resolved = tx
        .execute(
            "UPDATE paging_turns SET header=json_set(header,'$.changes',json(?1))
         WHERE json_valid(header) AND json_extract(header,'$.changes.status')='pending'",
            [serde_json::to_string(&lost).map_err(|error| error.to_string())?],
        )
        .map_err(|error| error.to_string())?;
    changes = changes
        .checked_add(u32::try_from(resolved).map_err(|_| "History sequence exhausted")?)
        .ok_or("History sequence exhausted")?;
    for mut item in unfinished {
        // A subagent still running at the restart has no live runtime left to report its end.
        // A delegated child is a Session of its own, which its task follows instead.
        if let Some(subagent) = &mut item.subagent
            && subagent.origin != Some(bytebite_code_contracts::SubagentOrigin::Delegated)
        {
            subagent.state = bytebite_code_contracts::SubagentState::Unknown;
            subagent.lost_at = Some(bytebite_code_contracts::SubagentLoss::Restart);
            subagent.progress = None;
            subagent.last_message = None;
            item.completed = true;
            tx.execute(
                "UPDATE paging_items SET completed=1, header=?2 WHERE id=?1",
                params![
                    item.id,
                    serde_json::to_string(&item).map_err(|e| e.to_string())?
                ],
            )
            .map_err(|e| e.to_string())?;
            // Only the Turn's own Items count; a child's child is its parent's work.
            if item.child_item_id.is_none() {
                tx.execute(
                    "UPDATE paging_turns SET unfinished_count=unfinished_count-1 WHERE id=?1 AND session_id=?2",
                    params![item.turn_id, item.session_id],
                )
                .map_err(|e| e.to_string())?;
            }
            bump(&mut changes)?;
            continue;
        }
        // A compaction still running at the restart was stopped with its Turn (GEN-73).
        if item.compaction.is_some() || item.inline_compaction.is_some() {
            use bytebite_code_contracts::CompactionState::{Running, Stopped};
            for state in item
                .compaction
                .as_mut()
                .map(|compaction| &mut compaction.state)
                .into_iter()
                .chain(&mut item.inline_compaction)
            {
                if *state == Running {
                    *state = Stopped;
                }
            }
            item.completed = true;
            tx.execute(
                "UPDATE paging_items SET completed=1, header=?2 WHERE id=?1",
                params![
                    item.id,
                    serde_json::to_string(&item).map_err(|e| e.to_string())?
                ],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "UPDATE paging_turns SET unfinished_count=unfinished_count-1 WHERE id=?1 AND session_id=?2",
                params![item.turn_id, item.session_id],
            )
            .map_err(|e| e.to_string())?;
            bump(&mut changes)?;
            continue;
        }
        if let Some(work) = &mut item.work
            && work.status != WorkStatus::Unconfirmed
        {
            work.status = WorkStatus::Unconfirmed;
            tx.execute(
                "UPDATE paging_items SET header=?2 WHERE id=?1",
                params![
                    item.id,
                    serde_json::to_string(&item).map_err(|e| e.to_string())?
                ],
            )
            .map_err(|e| e.to_string())?;
            bump(&mut changes)?;
        }
    }
    let mut summary_updates = Vec::new();
    // Each answer walks the file system, and a configured home may be relative
    // to the folder, so Sessions of one provider in one folder share it.
    let mut homes: HashMap<(&str, &str), Option<PathBuf>> = HashMap::new();
    for (index, original) in summaries.iter().enumerate() {
        let changed = interrupted.contains(&original.id);
        let mut summary = original.clone();
        if let Some(update) = super::steering::recover_steer(&tx, &mut summary)? {
            // Claim the notice before publishing the shortened queue. Item-only
            // updates transfer ownership without scheduling any file removals.
            super::attachments::claim(&tx, std::slice::from_ref(&update))?;
            write_current_update(&tx, &update)?;
            history_index::index_update(&tx, &update)?;
            bump(&mut changes)?;
        }
        let current_home = homes
            .entry((&original.provider_instance, &original.workspace))
            .or_insert_with(|| {
                registry?
                    .adapter(&original.provider_instance)?
                    .configuration_directory(std::path::Path::new(&original.workspace))
            })
            .clone();
        let bound_legacy = original.provider_config_home.is_none() && current_home.is_some();
        if bound_legacy {
            summary.provider_config_home = current_home.clone();
        }
        const DIRECTORY_CHANGED: &str =
            "Restore the original provider configuration directory to continue this session";
        if let Some(saved) = &summary.provider_config_home
            && registry
                .is_some_and(|registry| registry.adapter(&original.provider_instance).is_some())
        {
            if current_home.as_ref() != Some(saved) {
                summary.continuation_unavailable_reason = Some(DIRECTORY_CHANGED.into());
            } else if summary.continuation_unavailable_reason.as_deref() == Some(DIRECTORY_CHANGED)
                && summary.provider_conversation_reference.is_some()
            {
                summary.continuation_unavailable_reason = None;
            }
        }
        let hold = changed || (!original.queue.entries.is_empty() && !original.queue.paused);
        if hold {
            if changed {
                summary.latest_turn_status = TurnStatus::Interrupted;
            }
            summary.queue = bytebite_code_queue::hold_waiting(
                &summary.queue,
                "Application restarted or closed",
            );
            summary.unread = true;
            summary.pending_requests = 0;
            summary.pending_questions = 0;
            summary.last_activity_at_ms = timestamp;
        }
        if summary != *original {
            let update = EntityUpdate::SessionChanged {
                session: summary.clone(),
            };
            write_current_update(&tx, &update)?;
            history_index::index_update(&tx, &update)?;
            bump(&mut changes)?;
            summary_updates.push((index, summary));
        }
    }
    sequence = sequence
        .checked_add(changes)
        .ok_or("History sequence exhausted")?;
    if changes > 0 {
        tx.execute("UPDATE metadata SET sequence=?1 WHERE id=1", [sequence])
            .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    for (index, summary) in summary_updates {
        summaries[index] = summary;
    }
    Ok((sequence, offers))
}
