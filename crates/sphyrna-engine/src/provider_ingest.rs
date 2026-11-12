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
        let mut changes = vec![];
        let mut durable = true;
        let mut summary = session.summary.clone();
        let mut revoke_request = None;
        let terminal = matches!(&event, ProviderEvent::Terminal { .. });
        let resolved = matches!(&event, ProviderEvent::RequestResolved { .. });
        match event {
            ProviderEvent::Text { text } => {
                durable = append(
                    session,
                    turn_id,
                    None,
                    ItemKind::AssistantMessage,
                    text,
                    ContentField::Text,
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
                    ContentField::Text,
                    &mut changes,
                );
            }
            ProviderEvent::OutputDelta { reference, text } => {
                durable = append(
                    session,
                    turn_id,
                    Some(reference),
                    ItemKind::CommandExecution,
                    text,
                    ContentField::Output,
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
                        turn.error = Some(message);
                        TurnStatus::Failed
                    }
                };
                turn.settled_at_ms = Some(now());
                summary.latest_turn_status = turn.status;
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
    field: ContentField,
    changes: &mut Vec<EntityUpdate>,
) -> bool {
    if fragment.is_empty() {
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
