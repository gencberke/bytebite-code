//! The engine alone accepts credentials, verifies connection ownership and
//! authorizes calls. Keep the call in the listener's cancellation scope.
use async_trait::async_trait;
use bytebite_code_agent_endpoint::{AgentCallHandler, AgentEndpoint};
use bytebite_code_contracts::agent_calls::{AgentCall, AgentCallFailure, AgentPending, AgentReply};
use bytebite_code_engine::{AcceptedCredential, Engine, ErrorLog, LocalError};
use std::{net::SocketAddr, sync::Arc};

struct EngineCalls(Engine);

#[async_trait]
impl AgentCallHandler for EngineCalls {
    type Caller = AcceptedCredential;

    async fn accept(&self, token: &str, client: SocketAddr) -> Option<AcceptedCredential> {
        self.0.accept_agent_credential(token, client).await
    }

    async fn handle(
        &self,
        caller: &AcceptedCredential,
        call: Option<AgentCall>,
    ) -> Result<Option<AgentReply>, AgentCallFailure> {
        self.0.agent_call(caller, call).await
    }

    async fn introduction(&self, caller: &AcceptedCredential) -> Option<String> {
        self.0.agent_introduction(caller).await
    }

    async fn pending(&self, caller: &AcceptedCredential) -> Option<AgentPending> {
        self.0.agent_pending(caller).await
    }
}

pub(super) fn start(engine: &Engine, errors: Option<&ErrorLog>) -> Option<Arc<AgentEndpoint>> {
    let endpoint = AgentEndpoint::bind()
        .inspect_err(|_| {
            if let Some(log) = errors {
                log.record(LocalError::AgentEndpoint);
            }
        })
        .ok()?;
    engine.set_agent_endpoint(endpoint.url().to_string());
    let endpoint = Arc::new(endpoint);
    let serving = endpoint.clone();
    let engine = engine.clone();
    let errors = errors.cloned();
    tokio::spawn(async move {
        if serving
            .serve(Arc::new(EngineCalls(engine.clone())))
            .await
            .is_err()
        {
            engine.stop_agent_endpoint();
            if let Some(log) = errors {
                log.record(LocalError::AgentEndpoint);
            }
        }
    });
    Some(endpoint)
}
