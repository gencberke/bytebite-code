//! Running the agent endpoint (GEN-300): bound while the engine starts, so
//! every attachment opened afterwards receives its address, answered by the
//! engine, and closed as soon as Quit begins.
use async_trait::async_trait;
use bytebite_code_agent_endpoint::{AgentCallHandler, AgentEndpoint};
use bytebite_code_contracts::agent_calls::{AgentCall, AgentCallFailure, AgentReply};
use bytebite_code_engine::{AcceptedCredential, Engine, ErrorLog, LocalError};
use std::net::SocketAddr;
use std::sync::Arc;

/// The running endpoint, or nothing when it could not bind.
#[derive(Default)]
pub struct AgentEndpointHost(Option<Arc<AgentEndpoint>>);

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

    async fn pending(
        &self,
        caller: &AcceptedCredential,
    ) -> Option<bytebite_code_contracts::agent_calls::AgentPending> {
        self.0.agent_pending(caller).await
    }
}

impl AgentEndpointHost {
    /// Bind before any work is admitted. A failure leaves the app working
    /// without agent tools and is recorded in the local error log.
    pub fn start(engine: &Engine, errors: Option<&ErrorLog>) -> Self {
        let endpoint = match AgentEndpoint::bind() {
            Ok(endpoint) => Arc::new(endpoint),
            Err(_) => {
                if let Some(log) = errors {
                    log.record(LocalError::AgentEndpoint);
                }
                return Self(None);
            }
        };
        engine.set_agent_endpoint(endpoint.url().to_string());
        let serving = endpoint.clone();
        let handler = Arc::new(EngineCalls(engine.clone()));
        let errors = errors.cloned();
        let engine = engine.clone();
        tauri::async_runtime::spawn(async move {
            if serving.serve(handler).await.is_err() {
                // Nobody answers the address any more; stop handing it out.
                engine.stop_agent_endpoint();
                if let Some(log) = errors {
                    log.record(LocalError::AgentEndpoint);
                }
            }
        });
        Self(Some(endpoint))
    }

    /// Quit: stop listening and drop every open call.
    pub fn close(&self) {
        if let Some(endpoint) = &self.0 {
            endpoint.close();
        }
    }
}
