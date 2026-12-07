//! Calls an agent makes through the agent endpoint (GEN-300). `agent_call` is
//! the one entry: it accepts the credential, then answers under the engine
//! lock on a blocking thread, so the endpoint's async tasks never block on the
//! lock themselves.
use super::agent_credentials::CallerScope;
use super::{Engine, State};
use sphyrna_contracts::ProviderCheck;
use sphyrna_contracts::agent_calls::{
    AGENT_LISTED_MODELS, AGENT_WAIT_MAX_SECONDS, AgentCall, AgentCallError, AgentCallFailure,
    AgentCaller, AgentCapabilities, AgentErrorCode, AgentModel, AgentProvider, AgentReply,
};
use std::net::SocketAddr;

impl Engine {
    /// The bound endpoint's address; attachments opened afterwards receive it.
    pub fn set_agent_endpoint(&self, url: String) {
        self.0.agent_credentials.set_endpoint(url);
    }

    /// The endpoint stopped serving: revoke every credential and issue no
    /// more, so attachments open without an address nobody answers.
    pub fn stop_agent_endpoint(&self) {
        self.0.agent_credentials.close();
    }

    /// The endpoint's cheap first gate, before it reads a request's body:
    /// whether the token is a live credential presented by its runtime's root
    /// process. It takes no engine lock; `agent_call` repeats the lookup with
    /// the attachment check, so a connection the gate let through is still
    /// checked by the one acceptance.
    pub fn admits_agent_credential(&self, token: &str, client: SocketAddr) -> bool {
        self.0.agent_credentials.resolve(token, client).is_some()
    }

    /// Accept a request's credential and answer its call. `None` asks only
    /// whether the credential is accepted, for the protocol's own requests.
    /// `client` is the connection's peer address: the token is accepted only
    /// when its runtime's root process holds that connection, and a refused
    /// origin is the same `401` as any other bad credential.
    pub async fn agent_call(
        &self,
        token: &str,
        client: SocketAddr,
        call: Option<AgentCall>,
    ) -> Result<Option<AgentReply>, AgentCallFailure> {
        let scope = self
            .0
            .agent_credentials
            .resolve(token, client)
            .ok_or(AgentCallFailure::InvalidCredential)?;
        let engine = self.clone();
        tokio::task::spawn_blocking(move || engine.answer_agent(&scope, call))
            .await
            .unwrap_or_else(|_| Err(endpoint_error()))
    }

    fn answer_agent(
        &self,
        scope: &CallerScope,
        call: Option<AgentCall>,
    ) -> Result<Option<AgentReply>, AgentCallFailure> {
        let state = self.0.lock_state().map_err(|_| endpoint_error())?;
        // The index drops a credential when its attachment's teardown begins;
        // this also refuses one whose attachment is no longer that live one.
        if state.closing
            || Self::storage_failed(&state)
            || state.runtime(&scope.session_id).is_none_or(|runtime| {
                runtime.generation != scope.generation || runtime.shutdown.is_none()
            })
        {
            return Err(AgentCallFailure::InvalidCredential);
        }
        match call {
            None => Ok(None),
            Some(AgentCall::Capabilities) => {
                capabilities(&state, scope).map(|reply| Some(AgentReply::Capabilities(reply)))
            }
        }
    }
}

fn endpoint_error() -> AgentCallFailure {
    AgentCallFailure::Refused(AgentCallError {
        code: AgentErrorCode::EndpointError,
        message: "The app could not answer this call. Try again.".into(),
        retryable: true,
    })
}

fn capabilities(state: &State, scope: &CallerScope) -> Result<AgentCapabilities, AgentCallFailure> {
    let session = &state
        .sessions
        .get(&scope.session_id)
        .ok_or(AgentCallFailure::InvalidCredential)?
        .detail;
    let latest = session.turns.last();
    let selection = session
        .next_model_selection
        .as_ref()
        .or(latest.map(|turn| &turn.model_selection));
    let modes = session
        .next_work_modes
        .as_ref()
        .or(latest.and_then(|turn| turn.work_modes.as_ref()));
    Ok(AgentCapabilities {
        caller: AgentCaller {
            session_id: session.id.clone(),
            provider_instance: scope.provider_instance.clone(),
            provider: session.provider.clone(),
            model: selection.map(|selection| selection.model.clone()),
            effort: selection.and_then(|selection| selection.effort.clone()),
            runtime_mode: modes.map(|modes| modes.runtime_mode.clone()),
            interaction_mode: modes.map(|modes| modes.interaction_mode),
        },
        providers: state.provider_checks.values().map(provider).collect(),
        wait_max_seconds: AGENT_WAIT_MAX_SECONDS,
    })
}

fn provider(check: &ProviderCheck) -> AgentProvider {
    let models = check
        .availability
        .as_ref()
        .map(|availability| &availability.models)
        .or(check
            .last_successful_catalog
            .as_ref()
            .map(|catalog| &catalog.models));
    let listed: Vec<_> = models
        .into_iter()
        .flatten()
        .take(AGENT_LISTED_MODELS)
        .map(|model| AgentModel {
            id: model.id.clone(),
            label: model.label.clone(),
        })
        .collect();
    let available = check.availability.is_some() && check.error.is_none() && !check.checking;
    AgentProvider {
        provider_instance: check.provider_instance.clone(),
        provider: check.provider.clone(),
        available,
        unavailable_reason: (!available).then(|| {
            check.error.clone().unwrap_or_else(|| {
                if check.checking {
                    "The app is checking this provider.".into()
                } else {
                    "This provider has not passed its check.".into()
                }
            })
        }),
        omitted_models: models.map_or(0, |models| models.len().saturating_sub(listed.len())),
        models: listed,
        runtime_modes: check
            .work_mode_catalog
            .iter()
            .flat_map(|catalog| &catalog.runtime_modes)
            .map(|mode| mode.id.clone())
            .collect(),
    }
}
