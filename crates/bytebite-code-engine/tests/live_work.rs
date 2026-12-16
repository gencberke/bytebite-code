//! The host's question before a window close shuts the engine down: would it
//! interrupt live work (window-close-and-quit spec, GEN-76)?
use async_trait::async_trait;
use bytebite_code_contracts::{Command, TurnStatus};
use bytebite_code_engine::Engine;
use bytebite_code_provider::{
    Provider, ProviderRuntime, RuntimeLaunch,
    protocol::{Outcome, ProviderEvent},
};
use bytebite_code_provider_test_support::execution::scripted_runtime;
use std::sync::Arc;
use tokio::{
    sync::{Notify, mpsc::UnboundedSender},
    time::{Duration, sleep, timeout},
};

/// A Turn that works until the test releases it, then completes.
#[derive(Clone)]
struct HeldTurn(Arc<Notify>);

#[async_trait]
impl Provider for HeldTurn {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }

    async fn open_runtime(
        &self,
        launch: RuntimeLaunch,
        _: &UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
        let release = self.0.clone();
        Ok(scripted_runtime(launch, move |_, _, events| async move {
            events
                .send(ProviderEvent::ConversationConfirmed {
                    reference: "conversation".into(),
                })
                .unwrap();
            release.notified().await;
            events
                .send(ProviderEvent::Terminal {
                    outcome: Outcome::Completed,
                })
                .unwrap();
            Ok(())
        }))
    }
}

async fn turn_status(engine: &Engine, wanted: TurnStatus) {
    timeout(Duration::from_secs(5), async {
        while engine
            .subscribe()
            .snapshot
            .sessions
            .first()
            .map(|session| session.latest_turn_status)
            != Some(wanted)
        {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("the Turn did not reach {wanted:?}"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_working_turn_is_live_work_until_it_settles() {
    let workspace = tempfile::tempdir().unwrap();
    let release = Arc::new(Notify::new());
    let engine = Engine::new(workspace.path().into(), Arc::new(HeldTurn(release.clone())));
    assert!(
        !engine.has_live_work(),
        "a fresh engine has nothing to interrupt"
    );

    let start = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "work".into(),
        expected_draft_revision: None,
    });
    assert!(start.accepted, "{start:?}");
    turn_status(&engine, TurnStatus::Working).await;
    assert!(engine.has_live_work(), "a working Turn is live work");

    release.notify_one();
    turn_status(&engine, TurnStatus::Completed).await;
    assert!(
        !engine.has_live_work(),
        "a settled Turn and its idle runtime are not live work"
    );
    engine.shutdown().await;
}
