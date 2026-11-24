use super::*;
use async_trait::async_trait;
use std::sync::{Condvar, mpsc as std_mpsc};
use tokio::time::{Duration, timeout};

#[derive(Clone)]
struct CompletedProvider;

#[async_trait]
impl Provider for CompletedProvider {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }

    async fn open_runtime(
        &self,
        launch: sphyrna_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<sphyrna_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn sphyrna_provider::ProviderRuntime + '_>, String> {
        Ok(sphyrna_provider_test_support::execution::scripted_runtime(
            launch,
            move |_, _, events| async move {
                events
                    .send(ProviderEvent::ConversationConfirmed {
                        reference: "conversation".into(),
                    })
                    .unwrap();
                events
                    .send(ProviderEvent::Terminal {
                        outcome: Outcome::Completed,
                    })
                    .unwrap();
                Ok(())
            },
        ))
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutdown_waits_for_queue_kick_before_releasing_store() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let engine = Engine::open(
        workspace.path().into(),
        Arc::new(CompletedProvider),
        directory.path().into(),
    );
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let (entered_tx, entered_rx) = std_mpsc::channel();
    *engine.0.queue_start_hook.lock().unwrap() = Some(Arc::new({
        let gate = gate.clone();
        move || {
            entered_tx.send(()).unwrap();
            let (released, ready) = &*gate;
            let mut released = released.lock().unwrap();
            while !*released {
                released = ready.wait(released).unwrap();
            }
        }
    }));
    let first = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    assert!(first.accepted);
    tokio::task::spawn_blocking(move || entered_rx.recv_timeout(Duration::from_secs(5)).unwrap())
        .await
        .unwrap();
    *engine.0.queue_start_hook.lock().unwrap() = None;
    let mut first_shutdown = tokio::spawn({
        let engine = engine.clone();
        async move { engine.shutdown().await }
    });
    let mut second_shutdown = tokio::spawn({
        let engine = engine.clone();
        async move { engine.shutdown().await }
    });
    let first_early = timeout(Duration::from_millis(150), &mut first_shutdown)
        .await
        .is_ok();
    let second_early = timeout(Duration::from_millis(150), &mut second_shutdown)
        .await
        .is_ok();
    let (released, ready) = &*gate;
    *released.lock().unwrap() = true;
    ready.notify_all();
    if !first_early {
        timeout(Duration::from_secs(5), first_shutdown)
            .await
            .unwrap()
            .unwrap();
    }
    if !second_early {
        timeout(Duration::from_secs(5), second_shutdown)
            .await
            .unwrap()
            .unwrap();
    }
    assert!(
        !first_early && !second_early,
        "a shutdown returned while a queue kick still owned the store"
    );
    drop(engine);
    let reopened = Engine::open(
        workspace.path().into(),
        Arc::new(CompletedProvider),
        directory.path().into(),
    );
    assert_eq!(reopened.snapshot().storage.unwrap().error, None);
    assert!(
        reopened
            .detail(first.session_id.as_deref().unwrap())
            .is_ok()
    );
    reopened.shutdown().await;
}
