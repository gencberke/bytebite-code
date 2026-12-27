//! Reserve the immutable intent before any unlocked I/O. Only its first owner
//! may dispatch. A missing engine receipt can never authorize another dispatch:
//! the app could have died before commit, or the Session could have been deleted.
use super::*;
use bytebite_code_contracts::RemoteSendStatus as Status;

pub(super) fn revision(state: &State, s: &SessionState) -> Result<String, String> {
    let v = &s.summary;
    digest((
        &state.epoch,
        &v.id,
        s.next_turn,
        (
            v.latest_turn_status,
            &v.steerable_turn_id,
            v.steering_unavailable,
        ),
        &v.provider_instance,
        (&v.workspace, &v.project_id, &v.worktree),
        state.providers.binding_revision(&v.provider_instance),
        crate::provider_checks::session_catalog(state, v).map(|(_, revision)| revision),
        Engine::remote_template(state, v),
        &v.latest_model_selection,
        &v.next_model_selection,
        &v.next_work_modes,
        v.archive.is_some(),
        &v.queue,
    ))
}

pub(crate) struct SendFence<'a> {
    session: &'a str,
    expected: &'a str,
    pub(crate) harness: Option<&'a str>,
    cancelled: &'a dyn Fn() -> bool,
}

impl SendFence<'_> {
    pub(crate) fn current(&self, state: &State) -> bool {
        !(self.cancelled)()
            && !state.closing
            && state.sessions.get(self.session).is_some_and(|s| {
                s.summary.archive.is_none() && revision(state, s).is_ok_and(|r| r == self.expected)
            })
    }
}

fn reply(intent: &str, status: Status, turn_id: Option<String>) -> Reply {
    Reply::Receipt {
        intent_id: intent.into(),
        status,
        turn_id,
        session_id: None,
    }
}

const RETENTION_MS: f64 = 30.0 * 86400.0 * 1000.0;

// A normal intent always has a hexadecimal digest. This reservation can
// never match a late payload, even after the client restarts.
const CLOSED_UNSEEN: &str = "closed-unseen";

pub(super) fn reserved(state: &State, principal: &str, intent: &str) -> Result<bool, String> {
    metadata(state)?
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM remote_intents WHERE principal=?1 AND intent=?2)",
            params![principal, intent],
            |row| row.get(0),
        )
        .map_err(|_| STORAGE.into())
}

fn lookup(
    state: &State,
    principal: &str,
    intent: &str,
    expected: Option<&str>,
) -> Result<Option<Reply>, String> {
    let row=metadata(state)?.query_row(
        "SELECT digest,command,queued,created,refused FROM remote_intents WHERE principal=?1 AND intent=?2",
        params![principal,intent],
        |r| Ok((
            r.get::<_,String>(0)?,
            r.get::<_,String>(1)?,
            r.get::<_,bool>(2)?,
            r.get::<_,f64>(3)?,
            r.get::<_,bool>(4)?,
        )),
    ).optional().map_err(|_|STORAGE)?;
    let Some((hash, command, queued, created, refused)) = row else {
        return Ok(None);
    };
    let mut session_id = None;
    let (status, turn) = if hash == CLOSED_UNSEEN {
        (Status::ClosedUnseen, None)
    } else if expected.is_some_and(|value| value != hash) {
        (Status::Conflict, None)
    } else if now() - created > RETENTION_MS {
        // Leave the reservation as a tombstone after receipt expiry.
        (Status::Expired, None)
    } else if let Some(receipt) = store(state)?.receipt(&command).map_err(|_| STORAGE)? {
        let status = if !receipt.accepted {
            Status::Refused
        } else if queued {
            Status::Queued
        } else {
            Status::Admitted
        };
        if receipt.accepted {
            session_id = receipt.session_id;
        }
        (status, receipt.turn_id)
    } else if refused {
        (Status::Refused, None)
    } else {
        (Status::Uncertain, None)
    };
    Ok(Some(Reply::Receipt {
        intent_id: intent.into(),
        status,
        turn_id: turn,
        session_id,
    }))
}

impl Engine {
    pub(super) fn remote_send(
        &self,
        principal: &str,
        owner: Option<&RemoteOwner>,
        call: Call,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Reply, String> {
        let intent = match &call {
            Call::Start { intent_id, .. }
            | Call::Send { intent_id, .. }
            | Call::Receipt { intent_id }
            | Call::CloseUnseen { intent_id } => intent_id.clone(),
            _ => return Err(STALE.into()),
        };
        if !valid_intent(&intent) {
            return Err("Invalid intent ID".into());
        }
        let hash = matches!(call, Call::Send { .. } | Call::Start { .. })
            .then(|| digest(&call))
            .transpose()?;
        let state = self.0.lock_state().map_err(|_| STORAGE)?;
        if let Some(receipt) = lookup(&state, principal, &intent, hash.as_deref())? {
            return Ok(receipt);
        }
        if matches!(call, Call::CloseUnseen { .. }) {
            if cancelled() {
                return Err(STALE.into());
            }
            // Under the same lock as admission, retire only an ID with no prior
            // reservation. A reserved ID with a missing receipt stays uncertain.
            metadata(&state)?.execute(
                "INSERT INTO remote_intents(principal,intent,digest,command,queued,created,refused) VALUES (?1,?2,?3,?4,0,?5,1)",
                params![principal, intent, CLOSED_UNSEEN, id(), now()],
            ).map_err(|_|STORAGE)?;
            if let Some(owner) = owner {
                owner.discard(&intent);
            }
            return Ok(reply(&intent, Status::ClosedUnseen, None));
        }
        let (session_id, revision, text, queue, start, selection, files, harness) = match call {
            Call::Send {
                session_id,
                revision,
                text,
                queue,
                files,
                ..
            } => (session_id, revision, text, queue, false, None, files, None),
            Call::Start {
                session_id,
                revision,
                text,
                selection,
                harness_revision,
                files,
                ..
            } => (
                session_id,
                revision,
                text,
                false,
                true,
                selection,
                files,
                harness_revision,
            ),
            _ => return Ok(reply(&intent, Status::Uncertain, None)),
        };
        if cancelled() {
            return Err(STALE.into());
        }
        let fence = SendFence {
            session: &session_id,
            expected: &revision,
            harness: harness.as_deref(),
            cancelled,
        };
        let command_id = id();
        let eligible = state.sessions.get(&session_id).filter(|s| {
            fence.current(&state)
                && text.len() <= 65536
                && (!text.trim().is_empty() || files.is_some())
                && (files.is_none()
                    || (owner.is_some()
                        && (harness.is_some()
                            || state
                                .providers
                                .descriptor(&s.summary.provider_instance)
                                .is_some_and(|provider| provider.capabilities.attachments))))
                && (!queue
                    || s.summary.latest_turn_status.is_active()
                    || !s.summary.queue.entries.is_empty())
        });
        metadata(&state)?.execute(
            "INSERT INTO remote_intents(principal,intent,digest,command,queued,created,refused) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![principal,intent,hash,command_id,queue,now(),eligible.is_none()],
        ).map_err(|_|STORAGE)?;
        let Some(s) = eligible else {
            if let Some(owner) = owner {
                owner.discard(&intent);
            }
            return Ok(reply(&intent, Status::Refused, None));
        };
        let target = if queue {
            AttachedMessageTarget::Queue {
                session_id: session_id.clone(),
                model_selection: s
                    .summary
                    .next_model_selection
                    .clone()
                    .unwrap_or_else(|| s.summary.latest_model_selection.clone()),
                stopping_turn_id: s
                    .detail
                    .turns
                    .last()
                    .filter(|t| t.status == TurnStatus::Stopping)
                    .map(|t| t.id.clone()),
            }
        } else {
            AttachedMessageTarget::Session {
                session_id: session_id.clone(),
            }
        };
        drop(state);
        let prepared = attachments::PreparedFiles::prepare(
            self,
            owner,
            &intent,
            &session_id,
            start,
            files,
            cancelled,
        );
        let accepted = prepared.is_some_and(|files| {
            if start {
                return self.remote_start(
                    &session_id,
                    &command_id,
                    text,
                    selection,
                    &files.ids,
                    &fence,
                );
            }
            let command = Command::SubmitAttachedMessage {
                command_id: command_id.clone(),
                target,
                text,
                attachment_ids: files.ids.clone(),
                skills: None,
            };
            // Keep the normal text-only path and the engine's rules for
            // dispatching files to an existing Session or its queue.
            let command = if files.ids.is_empty() {
                crate::attachments::message_operation(&command)
                    .0
                    .into_owned()
            } else {
                command
            };
            let images = self.command_images(&command);
            self.dispatch_reading(
                command,
                None,
                None,
                None,
                None,
                crate::CommandReads {
                    remote: Some(&fence),
                    images,
                    ..Default::default()
                },
            )
            .accepted
        });
        let state = self.0.lock_state().map_err(|_| STORAGE)?;
        // Early refusals (e.g. failed folder checks) may have no receipt.
        // An actual engine receipt always wins, including after a publication failure.
        if !accepted && !Self::storage_failed(&state) {
            metadata(&state)?
                .execute(
                    "UPDATE remote_intents SET refused=1 WHERE command=?1
                 AND NOT EXISTS(SELECT 1 FROM receipts WHERE command_id=?1)",
                    [&command_id],
                )
                .map_err(|_| STORAGE)?;
        }
        Ok(lookup(&state, principal, &intent, None)?
            .unwrap_or_else(|| reply(&intent, Status::Uncertain, None)))
    }
}
