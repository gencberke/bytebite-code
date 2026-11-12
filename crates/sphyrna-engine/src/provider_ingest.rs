use super::*;
impl Engine {
    pub(super) fn ingest(&self, turn_id: &str, event: ProviderEvent) {
        let mut state = self.0.state.lock().unwrap();
        if state.closing || Self::storage_failed(&state) {
            return;
        }
        let before = state.snapshot.clone();
        let terminal = matches!(&event, ProviderEvent::Terminal { .. });
        let Some(session) = state.snapshot.sessions.first_mut() else {
            return;
        };
        if session.turns[0].id != turn_id || !session.turns[0].status.is_active() {
            return;
        }
        match event {
            ProviderEvent::Text { text } => {
                if text.is_empty() {
                    return;
                }
                if let Some(item) = session
                    .items
                    .iter_mut()
                    .find(|i| i.kind == ItemKind::AssistantMessage)
                {
                    if !item.completed {
                        item.text.push_str(&text);
                    }
                } else {
                    session.items.push(new_item(
                        &session.id,
                        turn_id,
                        ItemKind::AssistantMessage,
                        text,
                        None,
                        None,
                    ));
                }
            }
            ProviderEvent::TextCompleted { text } => {
                if let Some(item) = session.items.iter_mut().find(|i| {
                    i.kind == ItemKind::AssistantMessage && i.provider_reference.is_none()
                }) {
                    item.text = text;
                    item.completed = true;
                } else {
                    let mut item = new_item(
                        &session.id,
                        turn_id,
                        ItemKind::AssistantMessage,
                        text,
                        None,
                        None,
                    );
                    item.completed = true;
                    session.items.push(item);
                }
            }
            ProviderEvent::ItemDelta {
                reference,
                item_kind,
                text,
            } => {
                if let Some(item) = session
                    .items
                    .iter_mut()
                    .find(|i| i.provider_reference.as_ref() == Some(&reference))
                {
                    if !item.completed {
                        item.text.push_str(&text);
                    }
                } else {
                    session.items.push(new_item(
                        &session.id,
                        turn_id,
                        item_kind,
                        text,
                        Some(reference),
                        None,
                    ));
                }
            }
            ProviderEvent::ItemUpdated {
                completed,
                reference,
                item_kind,
                text,
                work,
            } => {
                if let Some(item) = session
                    .items
                    .iter_mut()
                    .find(|i| i.provider_reference.as_ref() == Some(&reference))
                {
                    if item.completed && !completed {
                        return;
                    }
                    item.completed |= completed;
                    item.kind = item_kind;
                    item.text = text;
                    item.work = work;
                } else {
                    let mut item =
                        new_item(&session.id, turn_id, item_kind, text, Some(reference), work);
                    item.completed = completed;
                    session.items.push(item);
                }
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
                if session.turns[0].status != TurnStatus::Working
                    || session
                        .requests
                        .iter()
                        .any(|r| r.provider_reference == reference)
                {
                    return;
                }
                let item = session
                    .items
                    .iter()
                    .find(|i| i.provider_reference.as_ref() == Some(&item_reference));
                let subject = if !is_command && subject == "Provider-proposed file changes" {
                    item.and_then(|i| i.work.as_ref())
                        .map(|w| {
                            w.changes
                                .iter()
                                .map(|c| c.path.clone())
                                .collect::<Vec<_>>()
                                .join("\n")
                        })
                        .filter(|s| !s.is_empty())
                        .unwrap_or(subject)
                } else {
                    subject
                };
                session.requests.push(ApprovalRequest {
                    id: id(),
                    turn_id: turn_id.into(),
                    provider_reference: reference,
                    item_id: item.map(|i| i.id.clone()),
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
                });
            }
            ProviderEvent::ResponseSubmitted { reference } => {
                if let Some(request) = session.requests.iter_mut().find(|r| {
                    r.provider_reference == reference && r.status == RequestStatus::Pending
                }) {
                    request.response_submitted = true;
                } else {
                    return;
                }
            }
            ProviderEvent::RequestResolved { reference } => {
                if let Some(request) = session.requests.iter_mut().find(|r| {
                    r.provider_reference == reference && r.status == RequestStatus::Pending
                }) {
                    request.status = if request.response_submitted {
                        RequestStatus::Resolved
                    } else {
                        RequestStatus::Expired
                    };
                    let request_id = request.id.clone();
                    if let Some(permit) = state.response_permits.remove(&request_id) {
                        permit.revoke();
                    }
                } else {
                    return;
                }
            }
            ProviderEvent::Terminal { outcome } => {
                let turn = &mut session.turns[0];
                turn.status = match outcome {
                    Outcome::Completed => TurnStatus::Completed,
                    Outcome::Interrupted => TurnStatus::Interrupted,
                    Outcome::Failed { message } => {
                        turn.error = Some(message);
                        TurnStatus::Failed
                    }
                };
                turn.settled_at_ms = Some(now());
                for request in &mut session.requests {
                    if request.status == RequestStatus::Pending {
                        request.status = RequestStatus::Expired;
                        request.uncertain = request.selected_option.is_some();
                    }
                }
                for permit in state.response_permits.values() {
                    permit.revoke();
                }
            }
        }
        self.transition(&mut state, before, "provider", None, None, terminal);
    }
}
fn new_item(
    session_id: &str,
    turn_id: &str,
    kind: ItemKind,
    text: String,
    provider_reference: Option<String>,
    work: Option<sphyrna_contracts::WorkItem>,
) -> Item {
    Item {
        completed: false,
        id: id(),
        session_id: session_id.into(),
        turn_id: turn_id.into(),
        kind,
        text,
        created_at_ms: now(),
        provider_reference,
        work,
    }
}
