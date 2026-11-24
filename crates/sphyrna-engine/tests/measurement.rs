//! A measurement build records lock wait and hold per call site, commit
//! durations, and epoch-stamped events for a send (version probe, provider
//! start, first output) and a Stop (durable acceptance, provider confirmation).
//! Run with `--features measure`. One test per binary: the recorder and the
//! event file are process-wide.

use async_trait::async_trait;
use serde_json::Value;
use sphyrna_contracts::{Command, ProviderCapabilities};
use sphyrna_engine::{Engine, measurement};
use sphyrna_provider::{
    Provider, ProviderControl, ProviderDescriptor,
    protocol::{Outcome, ProviderEvent},
};
use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// Streams one fragment, then waits for Stop and confirms it.
#[derive(Clone)]
struct ScriptedPeer;

#[async_trait]
impl Provider for ScriptedPeer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    fn prepare_version(&self) -> Result<Option<sphyrna_provider::ProviderVersion>, String> {
        std::thread::sleep(Duration::from_millis(5));
        Ok(None)
    }
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "Measured peer".into(),
            requires_setup: false,
            runtime_mode: "test".into(),
            capabilities: ProviderCapabilities {
                interrupt: true,
                ..Default::default()
            },
        }
    }
    async fn open_runtime(
        &self,
        launch: sphyrna_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<sphyrna_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn sphyrna_provider::ProviderRuntime + '_>, String> {
        Ok(sphyrna_provider_test_support::execution::scripted_runtime(
            launch,
            move |_request, mut controls, events| async move {
                let _ = events.send(ProviderEvent::Text {
                    text: "first output".into(),
                });
                loop {
                    match controls.recv().await {
                        Some(ProviderControl::Interrupt) => {
                            let _ = events.send(ProviderEvent::Terminal {
                                outcome: Outcome::Interrupted,
                            });
                            return Ok(());
                        }
                        Some(ProviderControl::Shutdown) | None => return Ok(()),
                        Some(_) => {}
                    }
                }
            },
        ))
    }
}

fn epoch_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs_f64()
        * 1000.0
}

fn events(directory: &Path) -> Vec<Value> {
    std::fs::read_to_string(directory.join("events.jsonl"))
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

async fn wait_for(directory: &Path, predicate: impl Fn(&Value) -> bool) -> Vec<Value> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let lines = events(directory);
        if lines.iter().any(&predicate) {
            return lines;
        }
        assert!(Instant::now() < deadline, "event never arrived: {lines:#?}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn find<'a>(lines: &'a [Value], name: &str, matches: impl Fn(&Value) -> bool) -> &'a Value {
    lines
        .iter()
        .find(|line| line["event"] == name && matches(line))
        .unwrap_or_else(|| panic!("no {name} event in {lines:#?}"))
}

fn at(line: &Value) -> f64 {
    line["at"].as_f64().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn measured_send_and_stop_record_locks_commits_and_events() {
    let root = tempfile::tempdir().unwrap();
    let measured = root.path().join("measure");
    // SAFETY: set before the engine starts any thread that reads the environment.
    unsafe { std::env::set_var("SPHYRNA_MEASURE_DIR", &measured) };
    let started = epoch_ms();
    let engine = Engine::open(
        root.path().into(),
        Arc::new(ScriptedPeer),
        root.path().join("store"),
    );

    let send = engine.dispatch(Command::StartSession {
        command_id: "send-1".into(),
        text: "measure this".into(),
        expected_draft_revision: None,
    });
    assert!(send.accepted, "{send:?}");
    let session_id = send.session_id.clone().unwrap();
    let turn_id = send.turn_id.clone().unwrap();
    wait_for(&measured, |line| {
        line["event"] == "send.provider.firstOutput"
    })
    .await;

    let stop = engine.dispatch(Command::Interrupt {
        command_id: "stop-1".into(),
        session_id: session_id.clone(),
        turn_id: turn_id.clone(),
    });
    assert!(stop.accepted, "{stop:?}");
    let lines = wait_for(&measured, |line| line["event"] == "turn.terminal").await;
    let finished = epoch_ms();

    // Every line carries a sub-millisecond epoch time from this run.
    for line in &lines {
        assert!((started..=finished).contains(&at(line)), "{line}");
    }
    let opened = find(&lines, "startup.storeOpened", |_| true);
    assert_eq!(opened["detail"]["created"], true);
    assert_eq!(opened["detail"]["migrated"], false);
    assert_eq!(opened["detail"]["toSchema"], 9);
    let ready = find(&lines, "startup.engineReady", |_| true);
    assert!(at(opened) <= at(ready));

    let for_send = |line: &Value| line["commandId"] == "send-1";
    let probe_start = find(&lines, "send.versionProbe.start", for_send);
    let probe_end = find(&lines, "send.versionProbe.end", for_send);
    assert_eq!(probe_end["detail"]["result"], "completed");
    assert!(at(probe_end) - at(probe_start) >= 5.0, "probe slept 5 ms");
    let send_durable = find(&lines, "command.durable", for_send);
    assert_eq!(send_durable["detail"]["kind"], "startSession");
    assert_eq!(send_durable["detail"]["accepted"], true);
    assert_eq!(send_durable["turnId"], turn_id.as_str());
    let for_turn = |line: &Value| line["turnId"] == turn_id.as_str();
    let provider_started = find(&lines, "send.provider.started", for_turn);
    let first_output = find(&lines, "send.provider.firstOutput", for_turn);
    assert_eq!(first_output["sessionId"], session_id.as_str());
    assert_eq!(first_output["detail"]["providerEvent"], "text");
    assert!(at(probe_start) <= at(probe_end));
    assert!(at(probe_end) <= at(send_durable));
    assert!(at(send_durable) <= at(provider_started));
    assert!(at(provider_started) <= at(first_output));

    let stop_durable = find(&lines, "command.durable", |line| {
        line["commandId"] == "stop-1"
    });
    assert_eq!(stop_durable["detail"]["kind"], "interrupt");
    let confirmed = find(&lines, "turn.stop.providerConfirmed", for_turn);
    assert!(at(stop_durable) <= at(confirmed));
    assert_eq!(
        find(&lines, "turn.terminal", for_turn)["detail"]["outcome"],
        "interrupted"
    );

    let aggregates = measurement::take();
    // Dispatch locks the engine at its own call site in lib.rs.
    let sites: Vec<_> = aggregates
        .lock
        .keys()
        .filter(|site| site.contains("sphyrna-engine/src/lib.rs:"))
        .collect();
    assert!(sites.len() >= 3, "{:#?}", aggregates.lock);
    assert!(
        aggregates.lock_all.count >= 10,
        "{:#?}",
        aggregates.lock_all
    );
    assert!(aggregates.lock_all.hold_max_us > 0.0);
    assert!(aggregates.lock_all.hold_p99_us <= aggregates.lock_all.hold_max_us);
    assert_eq!(
        aggregates.lock.values().map(|site| site.count).sum::<u64>(),
        aggregates.lock_all.count
    );
    // Send, provider output and Stop each commit at least once.
    assert!(aggregates.commit.count >= 3, "{:#?}", aggregates.commit);
    assert!(aggregates.commit.max_us > 0.0);
    // Taking resets.
    assert_eq!(measurement::take().commit.count, 0);

    engine.shutdown().await;
    measurement::finish();
    let written: Value =
        serde_json::from_slice(&std::fs::read(measured.join("aggregates.json")).unwrap()).unwrap();
    for key in ["lock", "lockAll", "commit", "dropped"] {
        assert!(written.get(key).is_some(), "{written}");
    }
    assert!(
        written["lockAll"]["count"].as_u64().unwrap() > 0,
        "shutdown locks were recorded"
    );
}
