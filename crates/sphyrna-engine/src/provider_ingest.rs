use super::*;
impl Engine {
    pub(super) fn ingest(&self, session_id: &str, turn_id: &str, event: ProviderEvent) {
        let mut state = self.0.state.lock().unwrap();
        if state.closing || Self::storage_failed(&state) {
            return;
        }
        let Some(session) = state.sessions.get(session_id) else {
            return;
        };
        let Some(index) = session.turns.get(turn_id) else {
            return;
        };
        let turn = &session.detail.turns[*index];
        if !turn.status.is_active() {
            return;
        }
        if let ProviderEvent::VersionDetected { version, tested } = &event {
            // A Turn's provider was bound at acceptance. A later draft inspection
            // belongs to a newer generation and must not be overwritten by it.
            let observed = state
                .runtimes
                .get(session_id)
                .filter(|runtime| runtime.turn_id == turn_id)
                .map(|runtime| (runtime.provider_instance.clone(), runtime.check_generation));
            if let Some((instance, generation)) = observed
                && let Some(update) =
                    provider_checks::note_version(&mut state, &instance, generation, version)
            {
                self.publish(&mut state, update);
            }
            let current = state.runtimes.get(session_id).is_some_and(|runtime| {
                runtime.turn_id == turn_id
                    && runtime.setup_generation == state.setup_generation
                    && runtime.provider_instance == self.0.providers.primary_id()
            });
            if current && let Some(mut setup) = state.setup.clone() {
                if setup
                    .availability
                    .as_ref()
                    .is_some_and(|a| a.version != *version)
                {
                    setup.availability = None;
                    setup.selection = None;
                    setup.error = Some("Provider version changed; recheck is required".into());
                }
                setup.untested_version = (!tested).then(|| version.clone());
                setup.acknowledged_version = state
                    .version_acknowledged(self.0.providers.primary_id(), version)
                    .then(|| version.clone());
                self.publish(
                    &mut state,
                    EntityUpdate::DraftChanged { setup: Some(setup) },
                );
            }
            return;
        }
        let mut changes = vec![];
        let mut durable = true;
        let mut summary = session.summary.clone();
        let mut revoke_request = None;
        let terminal = matches!(&event, ProviderEvent::Terminal { .. });
        let resolved = matches!(&event, ProviderEvent::RequestResolved { .. });
        match event {
            ProviderEvent::VersionDetected { .. } => unreachable!(),
            ProviderEvent::ConversationConfirmed { reference } => {
                if reference.is_empty() {
                    return;
                }
                if let Some(existing) = &session.detail.provider_conversation_reference {
                    if existing != &reference {
                        // Never replace a conversation with another provider handle.
                        if let Some(runtime) = state.runtimes.get(session_id) {
                            let _ = runtime.controls.send(ProviderControl::Shutdown);
                        }
                        drop(state);
                        self.ingest(
                            session_id,
                            turn_id,
                            ProviderEvent::Terminal {
                                outcome: Outcome::Failed {
                                    message: "Provider confirmed a different conversation".into(),
                                },
                            },
                        );
                    }
                    return;
                }
                summary.provider_conversation_reference = Some(reference);
                summary.continuation_unavailable_reason = None;
                summary.last_activity_at_ms = now();
                self.transition(
                    &mut state,
                    vec![EntityUpdate::SessionChanged { session: summary }],
                    None,
                    true,
                );
                return;
            }
            ProviderEvent::Text { text } => {
                durable = append(
                    session,
                    turn_id,
                    None,
                    ItemKind::AssistantMessage,
                    text,
                    (ContentField::Text, 0),
                    &mut changes,
                );
            }
            ProviderEvent::ItemDelta {
                reference,
                item_kind,
                text,
            } => {
                durable = append(
                    session,
                    turn_id,
                    Some(reference),
                    item_kind,
                    text,
                    (ContentField::Text, 0),
                    &mut changes,
                );
            }
            ProviderEvent::OutputDelta {
                reference,
                text,
                trim_start_bytes,
            } => {
                durable = append(
                    session,
                    turn_id,
                    Some(reference),
                    ItemKind::CommandExecution,
                    text,
                    (ContentField::Output, trim_start_bytes),
                    &mut changes,
                );
            }
            ProviderEvent::TextCompleted { text } => {
                let mut item = existing_item(session, turn_id, None)
                    .cloned()
                    .unwrap_or_else(|| {
                        new_item(session, turn_id, ItemKind::AssistantMessage, None)
                    });
                item.text = text;
                item.completed = true;
                changes.push(EntityUpdate::ItemChanged {
                    session_id: session_id.into(),
                    item,
                });
            }
            ProviderEvent::ItemUpdated {
                completed,
                reference,
                item_kind,
                text,
                work,
            } => {
                let old = existing_item(session, turn_id, Some(&reference));
                if old.is_some_and(|i| i.completed && !completed) {
                    return;
                }
                let mut item = old
                    .cloned()
                    .unwrap_or_else(|| new_item(session, turn_id, item_kind, Some(reference)));
                item.completed |= completed;
                item.kind = item_kind;
                item.text = text;
                item.work = work;
                changes.push(EntityUpdate::ItemChanged {
                    session_id: session_id.into(),
                    item,
                });
            }
            ProviderEvent::Approval {
                reference,
                item_reference,
                title,
                subject,
                is_command,
                reason,
                scope,
                details,
                options,
            } => {
                if turn.status != TurnStatus::Working
                    || session
                        .request_references
                        .contains_key(&(turn_id.into(), reference.clone()))
                {
                    return;
                }
                let item_id =
                    existing_item(session, turn_id, Some(&item_reference)).map(|i| i.id.clone());
                let request = ApprovalRequest {
                    question: None,
                    id: id(),
                    turn_id: turn_id.into(),
                    provider_reference: reference,
                    item_id,
                    title,
                    subject,
                    is_command,
                    reason,
                    scope,
                    details,
                    options,
                    status: RequestStatus::Pending,
                    selected_option: None,
                    response_submitted: false,
                    uncertain: false,
                };
                changes.push(EntityUpdate::RequestChanged {
                    session_id: session_id.into(),
                    request,
                });
                summary.pending_requests += 1;
                if state.selected_session.as_deref() != Some(session_id) {
                    summary.unread = true;
                }
            }
            ProviderEvent::Question {
                reference,
                title,
                questions,
            } => {
                if turn.status != TurnStatus::Working
                    || session
                        .request_references
                        .contains_key(&(turn_id.into(), reference.clone()))
                {
                    return;
                }
                if reference.is_empty() || !question::valid_questions(&questions) {
                    if let Some(runtime) = state.runtimes.get(session_id) {
                        let _ = runtime.controls.send(ProviderControl::Shutdown);
                    }
                    drop(state);
                    self.ingest(
                        session_id,
                        turn_id,
                        ProviderEvent::Terminal {
                            outcome: Outcome::Failed {
                                message: "Provider sent an invalid question Request".into(),
                            },
                        },
                    );
                    return;
                }
                let request = ApprovalRequest {
                    id: id(),
                    turn_id: turn_id.into(),
                    provider_reference: reference,
                    item_id: None,
                    title,
                    subject: String::new(),
                    is_command: false,
                    reason: String::new(),
                    scope: String::new(),
                    details: String::new(),
                    options: vec![],
                    status: RequestStatus::Pending,
                    selected_option: None,
                    response_submitted: false,
                    uncertain: false,
                    question: Some(QuestionRequest {
                        questions,
                        answers: None,
                    }),
                };
                changes.push(EntityUpdate::RequestChanged {
                    session_id: session_id.into(),
                    request,
                });
                summary.pending_requests += 1;
                if state.selected_session.as_deref() != Some(session_id) {
                    summary.unread = true;
                }
            }
            ProviderEvent::ResponseSubmitted { reference }
            | ProviderEvent::RequestResolved { reference } => {
                let Some(index) = session.request_references.get(&(turn_id.into(), reference))
                else {
                    return;
                };
                let mut request = session.detail.requests[*index].clone();
                if request.status != RequestStatus::Pending {
                    return;
                }
                if !resolved
                    && request.selected_option.is_none()
                    && request
                        .question
                        .as_ref()
                        .is_none_or(|q| q.answers.is_none())
                {
                    return;
                }
                if resolved {
                    request.status = if request.response_submitted {
                        RequestStatus::Resolved
                    } else {
                        RequestStatus::Expired
                    };
                    summary.pending_requests -= 1;
                    revoke_request = Some(request.id.clone());
                } else {
                    request.response_submitted = true;
                }
                changes.push(EntityUpdate::RequestChanged {
                    session_id: session_id.into(),
                    request,
                });
            }
            ProviderEvent::Terminal { outcome } => {
                let mut turn = turn.clone();
                turn.status = match outcome {
                    Outcome::Completed => TurnStatus::Completed,
                    Outcome::Interrupted => TurnStatus::Interrupted,
                    Outcome::Failed { message } => {
                        turn.error = Some(if turn.position > 0 {
                            format!("{message} This Turn may exist only in Sphyrna history.")
                        } else {
                            message
                        });
                        TurnStatus::Failed
                    }
                };
                turn.settled_at_ms = Some(now());
                if turn.status != TurnStatus::Completed {
                    summary.queue.paused = true;
                    summary.queue.pause_reason =
                        Some("The previous Turn did not complete normally".into());
                }
                summary.latest_turn_status = turn.status;
                if state.selected_session.as_deref() != Some(session_id) {
                    summary.unread = true;
                }
                changes.push(EntityUpdate::TurnChanged {
                    session_id: session_id.into(),
                    turn,
                });
                close_requests(session, turn_id, RequestStatus::Expired, &mut changes);
                summary.pending_requests = 0;
            }
        }
        if changes.is_empty() {
            return;
        }
        if durable {
            summary.last_activity_at_ms = now();
            changes.push(EntityUpdate::SessionChanged { session: summary });
        }
        if self.transition(&mut state, changes, None, durable) {
            if terminal {
                revoke(&mut state, session_id);
            }
            if let Some(request_id) = revoke_request.take()
                && let Some(permit) = state
                    .response_permits
                    .get_mut(session_id)
                    .and_then(|p| p.remove(&request_id))
            {
                permit.revoke();
            }
        }
    }
}
fn existing_item<'a>(
    session: &'a SessionState,
    turn_id: &str,
    reference: Option<&str>,
) -> Option<&'a Item> {
    session
        .item_references
        .get(&(turn_id.into(), reference.unwrap_or_default().into()))
        .map(|i| &session.detail.items[*i])
}
/// Returns whether a new Item's metadata must be stored. Existing deltas do no SQL.
fn append(
    session: &SessionState,
    turn_id: &str,
    reference: Option<String>,
    kind: ItemKind,
    fragment: String,
    (field, trim_start_bytes): (ContentField, u32),
    changes: &mut Vec<EntityUpdate>,
) -> bool {
    if fragment.is_empty() && trim_start_bytes == 0 {
        return false;
    }
    let existing = existing_item(session, turn_id, reference.as_deref());
    if existing.is_some_and(|i| i.completed) {
        return false;
    }
    let item_id = if let Some(item) = existing {
        item.id.clone()
    } else {
        let mut item = new_item(session, turn_id, kind, reference);
        if field == ContentField::Output {
            item.work = Some(WorkItem {
                title: "Command".into(),
                status: WorkStatus::Running,
                output: String::new(),
                output_dropped_bytes: 0,
                changes: vec![],
            });
        }
        let id = item.id.clone();
        changes.push(EntityUpdate::ItemChanged {
            session_id: session.summary.id.clone(),
            item,
        });
        id
    };
    changes.push(EntityUpdate::ContentAppended {
        session_id: session.summary.id.clone(),
        item_id,
        field,
        fragment,
        trim_start_bytes,
    });
    existing.is_none()
}
fn new_item(
    session: &SessionState,
    turn_id: &str,
    kind: ItemKind,
    provider_reference: Option<String>,
) -> Item {
    Item {
        completed: false,
        id: id(),
        session_id: session.summary.id.clone(),
        turn_id: turn_id.into(),
        position: session.detail.items.last().map_or(0, |i| {
            i.position.checked_add(1).expect("Item position exhausted")
        }),
        kind,
        text: String::new(),
        created_at_ms: now(),
        provider_reference,
        work: None,
    }
}
