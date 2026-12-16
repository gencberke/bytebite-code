//! A Session's summary says when its latest Turn started, and the Turn's own
//! events leave that alone: lists order running work by it (activity-view spec).
use async_trait::async_trait;
use bytebite_code_contracts::{Command, SessionSummary, TurnStatus};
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

/// A Turn that reports an event some time after it starts, then works until
/// the test releases it.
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
            sleep(Duration::from_millis(20)).await;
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

async fn summary_when(engine: &Engine, ready: impl Fn(&SessionSummary) -> bool) -> SessionSummary {
    timeout(Duration::from_secs(5), async {
        loop {
            if let Some(summary) = engine.subscribe().snapshot.sessions.into_iter().next()
                && ready(&summary)
            {
                return summary;
            }
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap_or_else(|_| {
        panic!(
            "the Session did not reach the expected state: {:?}",
            engine.subscribe().snapshot.sessions
        )
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_turns_events_move_last_activity_but_not_its_start() {
    let workspace = tempfile::tempdir().unwrap();
    let release = Arc::new(Notify::new());
    let engine = Engine::new(workspace.path().into(), Arc::new(HeldTurn(release.clone())));
    let start = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "work".into(),
        expected_draft_revision: None,
    });
    assert!(start.accepted, "{start:?}");
    let confirmed = summary_when(&engine, |summary| {
        summary.provider_conversation_reference.is_some()
    })
    .await;
    let first = confirmed.latest_turn_started_at_ms;
    assert_eq!(first, Some(confirmed.created_at_ms));
    assert!(
        confirmed.last_activity_at_ms > confirmed.created_at_ms,
        "the Turn's event is newer activity"
    );

    release.notify_one();
    let settled = summary_when(&engine, |summary| {
        summary.latest_turn_status == TurnStatus::Completed
    })
    .await;
    assert_eq!(settled.latest_turn_started_at_ms, first);

    let send = engine.dispatch(Command::SendMessage {
        command_id: "followup".into(),
        session_id: settled.id.clone(),
        text: "more".into(),
    });
    assert!(send.accepted, "{send:?}");
    let second = summary_when(&engine, |summary| {
        summary.latest_turn_status == TurnStatus::Working
    })
    .await;
    assert!(
        second.latest_turn_started_at_ms > first,
        "a new Turn has a newer start"
    );
    release.notify_one();
    summary_when(&engine, |summary| {
        summary.latest_turn_status == TurnStatus::Completed
    })
    .await;
    engine.shutdown().await;
}
