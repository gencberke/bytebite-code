use async_trait::async_trait;
use bytebite_code_agent_endpoint::{AgentCallHandler, AgentEndpoint};
use bytebite_code_contracts::{
    Command, InteractionMode, TurnStatus, WorkModes,
    agent_calls::{AgentCall, AgentCallFailure, AgentReply},
};
use bytebite_code_engine::{AcceptedCredential, Engine};
use std::{
    net::SocketAddr,
    sync::{Arc, Mutex},
};
use tokio::time::{Duration, sleep, timeout};

/// Answers like the host does and keeps the caller each `capabilities` reply
/// named, which is what the engine decided the call's Session was.
struct RecordingCalls(Engine, Mutex<Vec<String>>);

#[async_trait]
impl AgentCallHandler for RecordingCalls {
    type Caller = AcceptedCredential;

    async fn accept(&self, token: &str, client: SocketAddr) -> Option<AcceptedCredential> {
        self.0.accept_agent_credential(token, client).await
    }

    async fn handle(
        &self,
        caller: &AcceptedCredential,
        call: Option<AgentCall>,
    ) -> Result<Option<AgentReply>, AgentCallFailure> {
        let reply = self.0.agent_call(caller, call).await;
        if let Ok(Some(AgentReply::Capabilities(capabilities))) = &reply {
            self.1
                .lock()
                .unwrap()
                .push(capabilities.caller.session_id.clone());
        }
        reply
    }
}

/// One engine and the endpoint it hands out, as the host wires them.
pub struct Fixture {
    pub engine: Engine,
    pub endpoint: Arc<AgentEndpoint>,
    calls: Arc<RecordingCalls>,
    deadline: Duration,
}

impl Fixture {
    /// `deadline` bounds each step a test waits for.
    pub fn open(engine: Engine, deadline: Duration) -> Self {
        let endpoint = Arc::new(AgentEndpoint::bind().unwrap());
        engine.set_agent_endpoint(endpoint.url().to_string());
        let calls = Arc::new(RecordingCalls(engine.clone(), Default::default()));
        let serving = endpoint.clone();
        let handler = calls.clone();
        tokio::spawn(async move { serving.serve(handler).await });
        Self {
            engine,
            endpoint,
            calls,
            deadline,
        }
    }

    /// Check the provider and choose a model, with its effort when it offers
    /// one.
    pub async fn ready(&self, selection: Option<(&str, Option<&str>)>) {
        self.engine.start_provider_checks();
        self.draft_ready().await;
        let Some((model, effort)) = selection else {
            return;
        };
        let workspace = self.engine.snapshot().draft.unwrap().workspace;
        let receipt = self.engine.dispatch(Command::Configure {
            command_id: "select-model".into(),
            workspace,
            model: Some(model.into()),
            effort: effort.map(str::to_owned),
            project_id: None,
            modes: vec![],
            provider_instance: None,
        });
        assert!(receipt.accepted, "{receipt:?}");
    }

    pub async fn draft_ready(&self) {
        wait(self.deadline, || {
            self.engine
                .snapshot()
                .draft
                .is_some_and(|setup| !setup.checking && setup.selection.is_some())
        })
        .await;
    }

    pub fn select_modes(&self, runtime_mode: &str, interaction_mode: InteractionMode) {
        let setup = self.engine.subscribe().snapshot.draft.unwrap();
        let changed = self.engine.dispatch(Command::ConfigureWorkModes {
            command_id: format!("mode-{runtime_mode}-{interaction_mode:?}"),
            session_id: None,
            expected_provider_instance: setup.provider_instance,
            expected_draft_revision: Some(setup.work_mode_revision),
            modes: WorkModes {
                runtime_mode: runtime_mode.into(),
                interaction_mode,
            },
        });
        assert!(changed.accepted, "{changed:?}");
    }

    pub async fn start(&self, text: &str) -> String {
        self.draft_ready().await;
        let receipt = self.engine.dispatch(Command::StartSession {
            command_id: format!("start-{text}"),
            text: text.into(),
            expected_draft_revision: None,
        });
        assert!(receipt.accepted, "{receipt:?}");
        receipt.session_id.unwrap()
    }

    pub fn follow(&self, session: &str, text: &str) {
        let receipt = self.engine.dispatch(Command::SendMessage {
            command_id: format!("follow-{text}"),
            session_id: session.into(),
            text: text.into(),
        });
        assert!(receipt.accepted, "{receipt:?}");
    }

    /// The end of the Session's Turn at `position`.
    pub async fn settled(&self, session: &str, position: u32) -> TurnStatus {
        let mut status = None;
        wait(self.deadline, || {
            status = self
                .engine
                .read_session_control(session)
                .ok()
                .and_then(|control| control.latest_turn)
                .filter(|turn| {
                    turn.position == position
                        && !matches!(turn.status, TurnStatus::Working | TurnStatus::Stopping)
                })
                .map(|turn| turn.status);
            status.is_some()
        })
        .await;
        status.unwrap()
    }

    pub fn requests(&self, session: &str) -> usize {
        self.engine.detail(session).unwrap().session.requests.len()
    }

    /// The Session each `capabilities` call was answered as.
    pub fn answered_callers(&self) -> Vec<String> {
        self.calls.1.lock().unwrap().clone()
    }

    pub async fn finish(self) {
        self.endpoint.close();
        self.engine.shutdown().await;
    }
}

#[track_caller]
pub fn wait(
    limit: Duration,
    mut condition: impl FnMut() -> bool,
) -> impl std::future::Future<Output = ()> {
    let caller = std::panic::Location::caller();
    async move {
        timeout(limit, async {
            while !condition() {
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("agent endpoint fixture deadline at {caller}"));
    }
}
