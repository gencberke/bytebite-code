//! Fixtures for testing the one-Turn lifecycle without an external process.

use async_trait::async_trait;
use bytebite_code_contracts::{ModelSelection, WorkModes};
use bytebite_code_provider::{
    Provider, ProviderControl, ProviderRuntime, RuntimeGeneration, RuntimeLaunch, RuntimeRegistry,
    TurnEnd, TurnRequest, attached_input::PreparedAttachment, execution::run_single_turn,
    protocol::ProviderEvent,
};
use std::{future::Future, path::PathBuf, sync::Arc};
use tokio::sync::mpsc;

#[derive(Clone)]
pub struct StartRequest {
    pub attachments: Vec<PreparedAttachment>,
    pub skills: Vec<bytebite_code_contracts::SkillSelection>,
    pub work_modes: Option<WorkModes>,
    pub workspace: PathBuf,
    pub text: String,
    pub model_selection: ModelSelection,
    pub conversation_reference: Option<String>,
    pub runtime_registry: Option<Arc<dyn RuntimeRegistry>>,
}

impl StartRequest {
    pub async fn run(
        self,
        provider: &dyn Provider,
        controls: mpsc::UnboundedReceiver<ProviderControl>,
        events: mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<(), String> {
        self.run_turn(provider, controls, events, false).await
    }

    /// Run it as a compaction Turn (GEN-73).
    pub async fn run_compaction(
        self,
        provider: &dyn Provider,
        controls: mpsc::UnboundedReceiver<ProviderControl>,
        events: mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<(), String> {
        self.run_turn(provider, controls, events, true).await
    }

    async fn run_turn(
        self,
        provider: &dyn Provider,
        controls: mpsc::UnboundedReceiver<ProviderControl>,
        events: mpsc::UnboundedSender<ProviderEvent>,
        compaction: bool,
    ) -> Result<(), String> {
        let launch = RuntimeLaunch {
            fork: None,
            reviewed_transcript: None,
            provider_instance: self.model_selection.provider.clone(),
            generation: RuntimeGeneration::next(),
            workspace: self.workspace,
            runtime_registry: self.runtime_registry,
            conversation_reference: self.conversation_reference,
            model_selection: self.model_selection.clone(),
            work_modes: self.work_modes.clone(),
            agent_endpoint: None,
        };
        let turn = TurnRequest {
            skills: self.skills,
            text: self.text,
            attachments: self.attachments,
            model_selection: self.model_selection,
            work_modes: self.work_modes,
            compaction,
        };
        run_single_turn(provider, launch, turn, controls, events)
            .await
            .1
    }
}

pub fn scripted_runtime<'a, F, Run>(launch: RuntimeLaunch, run: F) -> Box<dyn ProviderRuntime + 'a>
where
    F: FnOnce(
            StartRequest,
            mpsc::UnboundedReceiver<ProviderControl>,
            mpsc::UnboundedSender<ProviderEvent>,
        ) -> Run
        + Send
        + 'a,
    Run: Future<Output = Result<(), String>> + Send + 'a,
{
    Box::new(ScriptedRuntime {
        launch: Some(launch),
        run: Some(run),
    })
}

struct ScriptedRuntime<F> {
    launch: Option<RuntimeLaunch>,
    run: Option<F>,
}

#[async_trait]
impl<F, Run> ProviderRuntime for ScriptedRuntime<F>
where
    F: FnOnce(
            StartRequest,
            mpsc::UnboundedReceiver<ProviderControl>,
            mpsc::UnboundedSender<ProviderEvent>,
        ) -> Run
        + Send,
    Run: Future<Output = Result<(), String>> + Send,
{
    async fn send_turn(
        &mut self,
        turn: TurnRequest,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Option<TurnEnd>, String> {
        let launch = self.launch.take().expect("one Turn per scripted runtime");
        let request = StartRequest {
            workspace: launch.workspace,
            runtime_registry: launch.runtime_registry,
            conversation_reference: launch.conversation_reference,
            model_selection: turn.model_selection,
            work_modes: turn.work_modes,
            text: turn.text,
            attachments: turn.attachments,
            skills: turn.skills,
        };
        let controls = std::mem::replace(controls, mpsc::unbounded_channel().1);
        let run = self.run.take().expect("one Turn per scripted runtime");
        run(request, controls, events.clone()).await?;
        Ok(None)
    }

    async fn close(self: Box<Self>) -> Result<(), String> {
        Ok(())
    }
}
