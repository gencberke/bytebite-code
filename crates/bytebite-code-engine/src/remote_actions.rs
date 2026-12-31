//! A control mutation is admitted once per authenticated principal and intent.
//! The reservation precedes canonical dispatch. A missing receipt (crash or
//! deleted Session) never authorizes another dispatch. Message delivery has
//! a different protocol with polling and CloseUnseen, so it has its own IDs.
use super::*;

const CONFLICT: &str = "This command ID was already used for a different change.";
const UNCONFIRMED: &str =
    "The host could not confirm this change. Refresh the session before trying again.";

fn actions(state: &State) -> Result<&Connection, String> {
    let db = metadata(state)?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS remote_actions (
           principal TEXT NOT NULL, intent TEXT NOT NULL, digest TEXT NOT NULL,
           command TEXT UNIQUE, error TEXT, PRIMARY KEY(principal,intent));",
    )
    .map_err(|_| STORAGE)?;
    Ok(db)
}

fn accepted(intent: &str, session: &str) -> CommandReceipt {
    CommandReceipt {
        command_id: intent.into(),
        session_id: Some(session.into()),
        accepted: true,
        error: None,
        project_id: None,
        provider_profile_id: None,
        archive_blocker: None,
        refusal: None,
        turn_id: None,
    }
}

fn finish(
    call: &Call,
    intent: &str,
    session: &str,
    receipt: CommandReceipt,
) -> Result<Reply, String> {
    match call {
        Call::SessionAction { .. } => Ok(Reply::SessionAction {
            receipt: Box::new(lifecycle::sanitize(receipt, session, intent)),
        }),
        _ if receipt.accepted => Ok(Reply::Accepted),
        Call::QueueAction { .. } => Err(queue::refusal(receipt.refusal)),
        _ => Err(models::MODEL_REFUSED.into()),
    }
}

impl Engine {
    pub(super) fn remote_action(
        &self,
        principal: &str,
        account: Option<&str>,
        call: Call,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Reply, String> {
        let session_id = call.session_id().ok_or(MISSING)?;
        let intent = match &call {
            Call::SetModel { intent_id, .. }
            | Call::SessionAction { intent_id, .. }
            | Call::QueueAction { intent_id, .. } => intent_id,
            _ => return Err(STALE.into()),
        };
        if !valid_intent(intent) {
            return Err("Invalid action ID".into());
        }
        // A confirmed refusal retires a pending client intent, whereas
        // a lost connection must leave it recoverable after a restart.
        let refused = |reason: String| {
            if matches!(&call, Call::SessionAction { .. }) {
                Ok(lifecycle::refusal(session_id, intent, &reason))
            } else {
                Err(reason)
            }
        };
        let hash = digest((account, &call))?;
        let state = self.0.lock_state().map_err(|_| STORAGE)?;
        if cancelled() || state.closing || Self::storage_failed(&state) {
            return Err(STALE.into());
        }
        let db = actions(&state)?;
        let row = db
            .query_row(
                "SELECT digest,command,error FROM remote_actions WHERE principal=?1 AND intent=?2",
                params![principal, intent],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, Option<String>>(2)?,
                    ))
                },
            )
            .optional()
            .map_err(|_| STORAGE)?;
        if let Some((saved, command, error)) = row {
            if saved != hash {
                if matches!(call, Call::SessionAction { .. }) {
                    return Ok(lifecycle::refusal(
                        session_id,
                        intent,
                        "This action ID was already used for a different action.",
                    ));
                }
                return Err(CONFLICT.into());
            }
            if let Some(error) = error {
                return refused(error);
            }
            let receipt = match command {
                Some(id) => store(&state)?
                    .receipt(&id)
                    .map_err(|_| STORAGE)?
                    .ok_or(UNCONFIRMED)?,
                None => accepted(intent, session_id),
            };
            return finish(&call, intent, session_id, receipt);
        }

        let session = state.sessions.get(session_id).ok_or(MISSING)?;
        if session.summary.side_chat_parent_id.is_some()
            || state.deleting_sessions.contains(session_id)
        {
            return Err(MISSING.into());
        }
        let command_id = id();
        let reserve = |db: &Connection, command: Option<&str>, error: Option<&str>| {
            db.execute(
                "INSERT INTO remote_actions(principal,intent,digest,command,error) VALUES (?1,?2,?3,?4,?5)",
                params![principal,intent,hash,command,error],
            ).map_err(|_| STORAGE)
        };
        let plan = match &call {
            Call::SessionAction {
                action: RemoteSessionAction::MarkUnread { unread },
                ..
            } if account.is_some() => {
                // Independent readers commit their progress with its replay
                // marker. The owner uses the canonical command below.
                let account = account.ok_or(STALE)?;
                let seen = activity(session)?;
                let tx = db.unchecked_transaction().map_err(|_| STORAGE)?;
                reserve(&tx, None, None)?;
                if *unread {
                    tx.execute(
                        "DELETE FROM remote_reads WHERE account=?1 AND session_id=?2",
                        params![account, session_id],
                    )
                    .map_err(|_| STORAGE)?;
                } else {
                    record_read(&tx, account, session_id, &seen)?;
                }
                if cancelled() {
                    return Err(STALE.into());
                }
                tx.commit().map_err(|_| STORAGE)?;
                return finish(&call, intent, session_id, accepted(intent, session_id));
            }
            Call::SessionAction { action, .. } => {
                lifecycle::canonical(&state, session, command_id.clone(), action.clone())
            }
            Call::QueueAction {
                revision, action, ..
            } => queue::plan_action(&state, session_id, revision, action, command_id.clone()),
            Call::SetModel {
                revision,
                selection,
                ..
            } => models::plan_model(&state, session, revision, selection, command_id.clone()),
            _ => return Err(STALE.into()),
        };
        let command = match plan {
            Ok(command) => command,
            Err(reason) => {
                reserve(db, None, Some(&reason))?;
                return refused(reason);
            }
        };
        if cancelled() {
            return Err(STALE.into());
        }
        reserve(db, Some(&command_id), None)?;
        if cancelled() {
            db.execute(
                "UPDATE remote_actions SET error=?1 WHERE command=?2",
                params![STALE, command_id],
            )
            .map_err(|_| STORAGE)?;
            return Err(STALE.into());
        }
        let receipt = self.dispatch_locked(
            state,
            command,
            None,
            &mut None,
            None,
            crate::CommandReads {
                keep_selection: true,
                ..Default::default()
            },
        );
        finish(&call, intent, session_id, receipt)
    }
}
