//! Lock-fenced bounded reads merged with the current unsaved provider work.
use super::history_read::LiveText;
use super::history_store::HistoryStore;
use super::live_output::LiveOutputTail;
use super::{ENGINE_FAILED, Engine, State, session_state};
use bytebite_code_contracts::{
    ContentField, HistoryFileChange, HistoryItem, HistoryItemCollection, HistoryPage,
    HistoryQuestionAnswer, HistoryQuestionSelection, HistoryReadError, HistoryReadErrorCode,
    HistoryRequest, HistoryTextChunk, HistoryTextRef, HistoryTextValue, HistoryTextWindow,
    HistoryWindow, Item, SessionControl, TurnOverview,
};
use rusqlite::params;

/// Bound the view itself to a verified earlier prefix, including for a wrapped
/// output ring. Unknown tokens fall through to the ordinary stale-content check.
fn live_field<'a>(
    value: LiveText<'a>,
    revision: &session_state::LiveFieldRevision,
    requested: Option<&str>,
) -> (LiveText<'a>, String) {
    if let Some(token) = requested
        && let Some(end) = revision.prefix_length(token)
    {
        match value {
            LiveText::Str(text) if text.is_char_boundary(end) => {
                return (LiveText::Str(&text[..end]), token.to_owned());
            }
            LiveText::Output(tail, length) if end <= length && tail.is_char_boundary(end) => {
                return (LiveText::Output(tail, end), token.to_owned());
            }
            _ => {}
        }
    }
    (value, revision.token.clone())
}

pub(super) fn live_value(
    stored: &HistoryTextValue,
    text: &str,
    epoch: &str,
    revision: &str,
) -> HistoryTextValue {
    let mut end = text.len().min(512);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    HistoryTextValue {
        preview: text[..end].into(),
        complete: end == text.len(),
        byte_length: text.len().to_string(),
        text_ref: HistoryTextRef {
            id: stored.text_ref.id.clone(),
            revision: format!("{epoch}:{revision}"),
        },
    }
}

pub(super) fn live_output_value(
    stored: &HistoryTextValue,
    output: &LiveOutputTail,
    epoch: &str,
    revision: &str,
) -> HistoryTextValue {
    let (preview, complete) = output.preview(512);
    HistoryTextValue {
        preview,
        complete,
        byte_length: output.len().to_string(),
        text_ref: HistoryTextRef {
            id: stored.text_ref.id.clone(),
            revision: format!("{epoch}:{revision}"),
        },
    }
}

pub(super) fn live_item(
    state: &State,
    session_id: &str,
    header: HistoryItem,
) -> Result<HistoryItem, HistoryReadError> {
    let Some(session) = state.sessions.get(session_id) else {
        return Ok(header);
    };
    let Some(item) = session
        .items
        .get(&header.id)
        .and_then(|index| session.detail.items.get(*index))
    else {
        return Ok(header);
    };
    if item.completed {
        return Ok(header);
    }
    let versions = session
        .live_revisions
        .get(&header.id)
        .ok_or_else(|| HistoryStore::storage_error(session_id, Some(&header.id)))?;
    project_live_item(
        item,
        session.live_outputs.get(&header.id),
        versions,
        header,
        &state.epoch,
    )
}

pub(super) fn project_live_item(
    item: &Item,
    output: Option<&LiveOutputTail>,
    versions: &session_state::LiveRevisions,
    mut header: HistoryItem,
    epoch: &str,
) -> Result<HistoryItem, HistoryReadError> {
    let invalid = || HistoryStore::storage_error(&item.session_id, Some(&item.id));
    header.text = live_value(&header.text, &item.text, epoch, &versions.text.token);
    // A running child's latest progress and usage exist only in live state.
    if header.subagent.is_some() {
        header.subagent.clone_from(&item.subagent);
    }
    match (&mut header.work, &item.work) {
        (Some(projected), Some(work)) => {
            projected.output = match output {
                Some(tail) => {
                    live_output_value(&projected.output, tail, epoch, &versions.output.token)
                }
                None => live_value(
                    &projected.output,
                    &work.output,
                    epoch,
                    &versions.output.token,
                ),
            };
            projected.output_dropped_bytes = work.output_dropped_bytes;
        }
        (None, None) => {}
        _ => return Err(invalid()),
    }
    Ok(header)
}

/// Applying a fragment changes one body and leaves its previous published header in place.
pub(super) fn project_live_append(
    session: &mut session_state::SessionState,
    item_id: &str,
    epoch: &str,
    field: ContentField,
) -> Result<(String, HistoryTextValue, Option<u32>), String> {
    let header = session
        .live_headers
        .get_mut(item_id)
        .ok_or("Live Item header is missing")?;
    let item = session
        .items
        .get(item_id)
        .and_then(|index| session.detail.items.get(*index))
        .ok_or("Live Item is missing")?;
    let revisions = session
        .live_revisions
        .get(item_id)
        .ok_or("Live Item revision is missing")?;
    let output_tail = session.live_outputs.get(item_id);
    let (target, value, dropped_bytes) = match (field, &mut header.work, &item.work) {
        (ContentField::Output, None, _) => return Err("Live work header is missing".into()),
        (_, Some(_), None) | (_, None, Some(_)) => {
            return Err(HistoryStore::storage_error(&item.session_id, Some(item_id)).message);
        }
        (ContentField::Text, _, _) => {
            let value = live_value(&header.text, &item.text, epoch, &revisions.text.token);
            (&mut header.text, value, None)
        }
        (ContentField::Output, Some(projected), Some(work)) => {
            projected.output_dropped_bytes = work.output_dropped_bytes;
            let value = match output_tail {
                Some(tail) => {
                    live_output_value(&projected.output, tail, epoch, &revisions.output.token)
                }
                None => live_value(
                    &projected.output,
                    &work.output,
                    epoch,
                    &revisions.output.token,
                ),
            };
            (
                &mut projected.output,
                value,
                Some(work.output_dropped_bytes),
            )
        }
    };
    let previous = std::mem::replace(target, value.clone()).text_ref.revision;
    Ok((previous, value, dropped_bytes))
}

impl Engine {
    pub(super) fn history_read<T>(
        &self,
        session_id: &str,
        read: impl FnOnce(&State, &HistoryStore) -> Result<T, HistoryReadError>,
    ) -> Result<T, HistoryReadError> {
        let Ok(mut state) = self.0.lock_state() else {
            return Err(HistoryStore::read_error(
                session_id,
                None,
                HistoryReadErrorCode::StorageUnavailable,
                ENGINE_FAILED,
            ));
        };
        let result = match state.store.as_ref() {
            Some(store) if Self::history_readable(&state) => read(&state, store),
            _ => Err(HistoryStore::storage_error(session_id, None)),
        };
        if let Err(error) = &result
            && error.code == HistoryReadErrorCode::StorageUnavailable
            && Self::history_readable(&state)
        {
            if Self::storage_failed(&state) {
                self.fail_storage_read_after_write(&mut state);
            } else {
                self.fail_storage_read(&mut state, &error.message);
            }
        }
        result
    }

    pub fn read_session_control(
        &self,
        session_id: &str,
    ) -> Result<SessionControl, HistoryReadError> {
        self.read_control_with_checkout(session_id, super::draft::checkout_for)
    }

    /// Read live controls independently of the workspace filesystem. This
    /// lets the client offer Stop while the transcript waits for a checkout.
    pub fn read_session_activity(
        &self,
        session_id: &str,
    ) -> Result<SessionControl, HistoryReadError> {
        self.history_read(session_id, |state, store| {
            let session = state.sessions.get(session_id).ok_or_else(|| {
                HistoryStore::read_error(
                    session_id,
                    None,
                    HistoryReadErrorCode::SessionNotFound,
                    "Session not found",
                )
            })?;
            let latest_turn = if session.next_turn == 0 && session.summary.fork.is_some() {
                None
            } else {
                let latest_turn = store.latest_turn(session_id)?;
                if u64::from(latest_turn.position) + 1 != session.next_turn
                    || latest_turn.status != session.summary.latest_turn_status
                {
                    return Err(HistoryStore::storage_error(
                        session_id,
                        Some(&latest_turn.id),
                    ));
                }
                Some(latest_turn)
            };
            Ok(SessionControl {
                restart_continuation: state.restart_view(session_id),
                extension_proposal: state
                    .live(session_id)
                    .and_then(|live| live.extension_proposal.clone()),
                checkout: None,
                epoch: state.epoch.clone(),
                sequence: state.sequence,
                session_id: session_id.into(),
                summary: session.visible_summary(),
                latest_turn,
                runtime_present: state.runtime_blocks(session_id),
                has_background_tasks: Some(state.has_background_tasks(session_id)),
                waiting_for_background_tasks: Some(state.waiting_for_background_tasks(session_id)),
                pending_requests: session.detail.requests.clone(),
            })
        })
    }

    pub(super) fn read_control_with_checkout(
        &self,
        session_id: &str,
        inspect: impl Fn(&str) -> Option<bytebite_code_contracts::WorkspaceCheckout>,
    ) -> Result<SessionControl, HistoryReadError> {
        let mut control = self.read_session_activity(session_id)?;
        control.checkout = inspect(&control.summary.workspace);
        self.history_read(session_id, |state, _| {
            match state.sessions.get(session_id) {
                Some(session) if session.summary.workspace == control.summary.workspace => {
                    Ok(control)
                }
                Some(_) => Err(HistoryStore::read_error(
                    session_id,
                    None,
                    HistoryReadErrorCode::ReadUnavailable,
                    "Session workspace changed during checkout lookup",
                )),
                None => Err(HistoryStore::read_error(
                    session_id,
                    None,
                    HistoryReadErrorCode::SessionNotFound,
                    "Session not found",
                )),
            }
        })
    }
    pub fn read_session_history(
        &self,
        session_id: &str,
        window: HistoryWindow,
    ) -> Result<HistoryPage<TurnOverview>, HistoryReadError> {
        self.history_read(session_id, |state, store| {
            store.read_turns(session_id, state.sequence, window)
        })
    }
    pub fn read_turn_items(
        &self,
        session_id: &str,
        turn_id: &str,
        collection: HistoryItemCollection,
        window: HistoryWindow,
    ) -> Result<HistoryPage<HistoryItem>, HistoryReadError> {
        self.history_read(session_id, |state, store| {
            store.read_items_with(
                session_id,
                turn_id,
                state.sequence,
                collection,
                window,
                |item| live_item(state, session_id, item),
            )
        })
    }
    /// The Session's subagents across every Turn, loaded or not, with live progress.
    pub fn read_session_subagents(
        &self,
        session_id: &str,
        window: HistoryWindow,
    ) -> Result<HistoryPage<HistoryItem>, HistoryReadError> {
        self.history_read(session_id, |state, store| {
            store.read_subagents_with(session_id, state.sequence, window, false, |item| {
                live_item(state, session_id, item)
            })
        })
    }

    /// The bounded Session list includes running children even if they launched long ago.
    pub fn read_session_subagent_list(
        &self,
        session_id: &str,
        window: HistoryWindow,
    ) -> Result<HistoryPage<HistoryItem>, HistoryReadError> {
        self.history_read(session_id, |state, store| {
            store.read_subagents_with(session_id, state.sequence, window, true, |item| {
                live_item(state, session_id, item)
            })
        })
    }
    /// One subagent's own Items, loaded or not, with their live text and output.
    pub fn read_subagent_activity(
        &self,
        session_id: &str,
        child_item_id: &str,
        window: HistoryWindow,
    ) -> Result<HistoryPage<HistoryItem>, HistoryReadError> {
        self.history_read(session_id, |state, store| {
            store.read_subagent_activity_with(
                session_id,
                child_item_id,
                state.sequence,
                window,
                |item| live_item(state, session_id, item),
            )
        })
    }
    pub fn read_turn_requests(
        &self,
        session_id: &str,
        turn_id: &str,
        window: HistoryWindow,
    ) -> Result<HistoryPage<HistoryRequest>, HistoryReadError> {
        self.history_read(session_id, |state, store| {
            store.read_requests(session_id, turn_id, state.sequence, window)
        })
    }
    pub fn read_request_questions(
        &self,
        session_id: &str,
        request_id: &str,
        window: HistoryWindow,
    ) -> Result<HistoryPage<HistoryQuestionAnswer>, HistoryReadError> {
        self.history_read(session_id, |state, store| {
            store.read_questions(session_id, request_id, state.sequence, window)
        })
    }
    pub fn read_question_selections(
        &self,
        session_id: &str,
        request_id: &str,
        question_id: &str,
        window: HistoryWindow,
    ) -> Result<HistoryPage<HistoryQuestionSelection>, HistoryReadError> {
        self.history_read(session_id, |state, store| {
            store.require_parent(session_id,"paging_requests",request_id)?;
            let belongs: bool = store.connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM paging_questions WHERE session_id=?1 AND request_id=?2 AND id=?3)",
                params![session_id,request_id,question_id], |row| row.get(0),
            ).map_err(|error| HistoryStore::sql_read_error(error, HistoryStore::storage_error(session_id,Some(question_id))))?;
            if !belongs { return Err(HistoryStore::read_error(session_id,Some(question_id),HistoryReadErrorCode::EntityNotFound,"History question not found")); }
            store.read_selections(session_id, question_id, state.sequence, window)
        })
    }
    pub fn read_item_changes(
        &self,
        session_id: &str,
        item_id: &str,
        window: HistoryWindow,
    ) -> Result<HistoryPage<HistoryFileChange>, HistoryReadError> {
        self.history_read(session_id, |state, store| {
            let live = state
                .sessions
                .get(session_id)
                .and_then(|session| {
                    session
                        .items
                        .get(item_id)
                        .and_then(|index| session.detail.items.get(*index))
                        .map(|item| (session, item))
                })
                .filter(|(_, item)| !item.completed)
                .map(|(session, item)| {
                    let version = session
                        .live_revisions
                        .get(item_id)
                        .ok_or_else(|| HistoryStore::storage_error(session_id, Some(item_id)))?;
                    Ok((item.work.as_ref(), version.files.as_str()))
                })
                .transpose()?;
            store.read_files_with(
                session_id,
                item_id,
                state.sequence,
                window,
                live.map(|(_, files)| files),
                |mut file| {
                    if let Some((work, files)) = live {
                        let change = work
                            .ok_or_else(|| HistoryStore::storage_error(session_id, Some(item_id)))?
                            .changes
                            .get(file.position as usize)
                            .ok_or_else(|| {
                                HistoryStore::storage_error(session_id, Some(&file.id))
                            })?;
                        file.diff = live_value(
                            &file.diff,
                            &change.diff,
                            &state.epoch,
                            &format!("{files}:{}", file.id),
                        );
                    }
                    Ok(file)
                },
            )
        })
    }
    pub fn read_history_text(
        &self,
        session_id: &str,
        text_ref: HistoryTextRef,
        window: HistoryTextWindow,
    ) -> Result<HistoryTextChunk, HistoryReadError> {
        self.history_read(session_id, |state, store| {
            let owner = store.text_owner(session_id, &text_ref.id)?;
            if let (Some(session), Some((owner, field))) = (state.sessions.get(session_id), owner) {
                let target = if field == "text" || field == "output" {
                    session.items.get(&owner).map(|index| (owner, *index, None))
                } else if field == "diff" {
                    store
                        .file_owner(session_id, &owner)?
                        .and_then(|(item, position)| {
                            session
                                .items
                                .get(&item)
                                .map(|index| (item, *index, Some((owner, position))))
                        })
                } else {
                    None
                };
                if let Some((item_id, index, file)) = target
                    && let Some(item) = session.detail.items.get(index)
                    && !item.completed
                {
                    let canonical_id = match (field.as_str(), &file) {
                        ("text", None) => {
                            store
                                .stored_item(session_id, &item.turn_id, &item.id, item.kind, false)?
                                .text
                                .text_ref
                                .id
                        }
                        ("output", None) => {
                            store
                                .stored_item(session_id, &item.turn_id, &item.id, item.kind, false)?
                                .work
                                .ok_or_else(|| {
                                    HistoryStore::storage_error(session_id, Some(&item_id))
                                })?
                                .output
                                .text_ref
                                .id
                        }
                        ("diff", Some((file, position))) => {
                            let projected = store.read_one_file(session_id, &item_id, file)?;
                            if projected.position != *position {
                                return Err(HistoryStore::storage_error(session_id, Some(file)));
                            }
                            projected.diff.text_ref.id
                        }
                        _ => return Err(HistoryStore::storage_error(session_id, Some(&item_id))),
                    };
                    if canonical_id != text_ref.id {
                        return Err(HistoryStore::storage_error(session_id, Some(&item_id)));
                    }
                    let versions = session
                        .live_revisions
                        .get(&item_id)
                        .ok_or_else(|| HistoryStore::storage_error(session_id, Some(&item_id)))?;
                    let requested = text_ref
                        .revision
                        .split_once(':')
                        .filter(|(epoch, _)| {
                            *epoch == state.epoch
                                && matches!(window, HistoryTextWindow::LivePrefix { .. })
                        })
                        .map(|(_, token)| token);
                    let (value, revision) = match (field.as_str(), file) {
                        ("text", None) => {
                            live_field(LiveText::Str(&item.text), &versions.text, requested)
                        }
                        ("output", None) => {
                            let work = item.work.as_ref().ok_or_else(|| {
                                HistoryStore::storage_error(session_id, Some(&item_id))
                            })?;
                            let value = match session.live_outputs.get(&item_id) {
                                Some(tail) => LiveText::Output(tail, tail.len()),
                                None => LiveText::Str(&work.output),
                            };
                            live_field(value, &versions.output, requested)
                        }
                        ("diff", Some((file, position))) => {
                            let change = item
                                .work
                                .as_ref()
                                .and_then(|work| work.changes.get(position as usize))
                                .ok_or_else(|| {
                                    HistoryStore::storage_error(session_id, Some(&file))
                                })?;
                            (
                                LiveText::Str(change.diff.as_str()),
                                format!("{}:{}", versions.files, file),
                            )
                        }
                        _ => return Err(HistoryStore::storage_error(session_id, Some(&item_id))),
                    };
                    return store.read_live_text(
                        session_id,
                        state.sequence,
                        text_ref,
                        &revision,
                        value,
                        window,
                    );
                }
            }
            store.read_text(session_id, state.sequence, text_ref, window)
        })
    }
}
