//! The requests of one running prompt: which wait for the user, which answers
//! the agent has not acted on yet and which calls the user denied. What is
//! asked at all, and what Stop does to an open request, is the adapter's.
use crate::{
    Connection, PermissionRequest, elicitation_declined, form_elicitation, permission_request,
    permission_selected,
    request::{Pending, RequestWording, form, reference},
};
use bytebite_code_contracts::QuestionAnswer;
use bytebite_code_provider::{ResponsePermit, protocol::ProviderEvent};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use tokio::sync::mpsc;

/// Requests are kept under the app's reference for them ([`reference`]).
pub struct OpenRequests {
    wording: &'static RequestWording,
    /// Requests shown to the user and not yet answered.
    pending: HashMap<String, Pending>,
    seen: HashSet<String>,
    /// Answered requests the agent has not yet acted on.
    submitted: HashMap<String, Submitted>,
    /// Tool calls the user denied.
    denied: HashSet<String>,
}

/// What an answered request waits for: the agent moving its call on.
struct Submitted {
    tool_call_id: String,
    child: Option<String>,
}

impl OpenRequests {
    pub fn new(wording: &'static RequestWording) -> Self {
        Self {
            wording,
            pending: HashMap::new(),
            seen: HashSet::new(),
            submitted: HashMap::new(),
            denied: HashSet::new(),
        }
    }

    /// The reference of a request that just arrived. An id used twice is a
    /// protocol failure.
    pub fn register(&mut self, native_id: &Value) -> Result<String, String> {
        let reference = reference(native_id);
        if !self.seen.insert(reference.clone()) {
            return Err(format!("Duplicate {} request id", self.wording.agent));
        }
        Ok(reference)
    }

    /// Read a `session/request_permission` of `session`. `None` when it
    /// belongs to another one and was refused.
    pub async fn permission(
        &mut self,
        connection: &mut Connection,
        native_id: &Value,
        params: &Value,
        session: &str,
    ) -> Result<Option<(String, PermissionRequest)>, String> {
        let request = permission_request(params)
            .map_err(|problem| format!("{} protocol: {problem}", self.wording.agent))?;
        let reference = self.register(native_id)?;
        if request.session != session {
            connection.refuse(native_id).await?;
            return Ok(None);
        }
        Ok(Some((reference, request)))
    }

    /// Read an `elicitation/create` of `session` as a question card. `None`
    /// when it was already answered: a form this app cannot show is declined
    /// and the agent asks in the chat; another session's is refused.
    pub async fn form(
        &mut self,
        connection: &mut Connection,
        native_id: &Value,
        params: &Value,
        session: &str,
    ) -> Result<Option<(String, Pending, ProviderEvent)>, String> {
        let reference = self.register(native_id)?;
        let Ok(asked) = form_elicitation(params) else {
            connection
                .respond(native_id, elicitation_declined())
                .await?;
            return Ok(None);
        };
        if asked.session.as_deref() != Some(session) {
            connection.refuse(native_id).await?;
            return Ok(None);
        }
        let Some((pending, event)) = form(native_id, &asked, self.wording) else {
            connection
                .respond(native_id, elicitation_declined())
                .await?;
            return Ok(None);
        };
        Ok(Some((reference, pending, event)))
    }

    /// Keep a request the user is shown until it is answered.
    pub fn ask(&mut self, reference: String, pending: Pending) {
        self.pending.insert(reference, pending);
    }

    /// Answer an approval with the app's `allow` or `deny`. Returns the tool
    /// call a written answer denied.
    pub async fn approve(
        &mut self,
        connection: &mut Connection,
        reference: String,
        option_id: &str,
        permit: &ResponsePermit,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Option<String>, String> {
        let mut denied = None;
        if permit.is_live()
            && let Some(request) = self.pending.get(&reference)
        {
            let response = permission_selected(request.approval(option_id)?);
            // Claim where the write begins; a Stop recorded first
            // keeps the request pending and nothing is written.
            if permit.try_submit() {
                connection.respond(&request.native_id, response).await?;
                if option_id == "deny" {
                    denied = Some(request.tool_call_id.clone());
                }
                self.denied.extend(denied.clone());
                self.answered(reference, events);
            }
        }
        Ok(denied)
    }

    /// Answer a question or a form.
    pub async fn answer(
        &mut self,
        connection: &mut Connection,
        reference: String,
        answers: &[QuestionAnswer],
        permit: &ResponsePermit,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<(), String> {
        if permit.is_live()
            && let Some(request) = self.pending.get(&reference)
        {
            let response = request.answer(answers)?;
            if permit.try_submit() {
                connection.respond(&request.native_id, response).await?;
                self.answered(reference, events);
            }
        }
        Ok(())
    }

    fn answered(&mut self, reference: String, events: &mpsc::UnboundedSender<ProviderEvent>) {
        if let Some(request) = self.pending.remove(&reference) {
            self.submitted.insert(
                reference.clone(),
                Submitted {
                    tool_call_id: request.tool_call_id,
                    child: request.child,
                },
            );
        }
        let _ = events.send(ProviderEvent::ResponseSubmitted { reference });
    }

    /// The agent moving a call on shows it received the answer. Only a
    /// non-empty tool call id of the child (or conversation) that asked can
    /// settle a submitted request.
    pub fn moved_on(
        &mut self,
        child: Option<&str>,
        tool_call_id: &str,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) {
        if tool_call_id.is_empty() {
            return;
        }
        self.submitted.retain(|reference, submitted| {
            if submitted.child.as_deref() != child || submitted.tool_call_id != tool_call_id {
                return true;
            }
            let _ = events.send(ProviderEvent::RequestResolved {
                reference: reference.clone(),
            });
            false
        });
    }

    /// An answer the agent never referred to again is settled by its result.
    pub fn settle_answers(&mut self, events: &mpsc::UnboundedSender<ProviderEvent>) {
        for (reference, _) in self.submitted.drain() {
            let _ = events.send(ProviderEvent::RequestResolved { reference });
        }
    }

    /// The agent withdrew the request itself: it gets no response and closes
    /// as cancelled.
    pub fn withdraw(&mut self, reference: String, events: &mpsc::UnboundedSender<ProviderEvent>) {
        if self.pending.remove(&reference).is_some() || self.submitted.remove(&reference).is_some()
        {
            let _ = events.send(ProviderEvent::RequestCancelled { reference });
        }
    }

    /// Take every request still open, to answer each as cancelled.
    pub fn take_pending(&mut self) -> impl Iterator<Item = Pending> {
        self.pending.drain().map(|(_, request)| request)
    }

    /// A request still open when the prompt ends has no one left to answer
    /// it: it is cancelled, never allowed.
    pub async fn cancel_pending(&mut self, connection: &mut Connection) {
        for request in self.take_pending() {
            let _ = connection
                .respond(&request.native_id, request.cancelled())
                .await;
        }
    }

    pub fn deny(&mut self, tool_call_id: &str) {
        self.denied.insert(tool_call_id.into());
    }

    pub fn denied(&self, tool_call_id: &str) -> bool {
        self.denied.contains(tool_call_id)
    }

    pub fn any_denied(&self) -> bool {
        !self.denied.is_empty()
    }
}
