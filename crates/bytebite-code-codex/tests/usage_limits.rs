#![cfg(target_os = "macos")]
//! Plan usage limits through the real engine and Codex adapter, with only the
//! Codex app-server scripted.

use bytebite_code_codex::CodexProvider;
use bytebite_code_contracts::{
    Command, ProviderUsageLimits, TurnStatus, UsageLimitsUnavailable, UsageWindowKind,
};
use bytebite_code_engine::Engine;
use std::{
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::Arc,
};
use tempfile::TempDir;
use tokio::time::{Duration, sleep, timeout};

fn quote(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"))
}

fn fixture(root: &Path, scenario: &str) -> (Engine, PathBuf) {
    let control = root.join("control");
    let workspace = root.join("workspace");
    std::fs::create_dir_all(&control).unwrap();
    std::fs::create_dir_all(&workspace).unwrap();
    let current = std::env::current_exe().unwrap();
    let parent = current.parent().unwrap();
    let peer = [
        parent.join("bytebite-code-scripted-codex"),
        parent.join("../bytebite-code-scripted-codex"),
    ]
    .into_iter()
    .find(|path| path.is_file())
    .expect("build scripted Codex first")
    .canonicalize()
    .unwrap();
    let executable = control.join("codex");
    std::fs::write(
        &executable,
        format!(
            "#!/bin/sh\nexport BYTEBITE_CODE_CODEX_SCENARIO='{scenario}'\nexport BYTEBITE_CODE_CODEX_CONTROL_DIR={}\nexec {} \"$@\"\n",
            quote(&control),
            quote(&peer)
        ),
    )
    .unwrap();
    std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut provider = CodexProvider::new(executable);
    provider.trace_dir = Some(root.join("trace"));
    let engine = Engine::open(workspace, Arc::new(provider), root.join("store"));
    (engine, control)
}

async fn wait_for(
    engine: &Engine,
    mut condition: impl FnMut(&ProviderUsageLimits) -> bool,
) -> ProviderUsageLimits {
    timeout(Duration::from_secs(10), async {
        loop {
            if let Some(limits) = engine
                .subscribe()
                .snapshot
                .usage_limits
                .into_iter()
                .find(|limits| condition(limits))
            {
                return limits;
            }
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| {
        let snapshot = engine.subscribe().snapshot;
        panic!(
            "usage limits deadline: checks {:?}, limits {:?}",
            snapshot.provider_checks, snapshot.usage_limits
        )
    })
}

fn requests(control: &Path, method: &str) -> usize {
    std::fs::read_to_string(control.join("peer.jsonl"))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|entry| entry["stage"] == "received" && entry["value"]["method"] == method)
        .count()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_successful_check_reads_codex_limits_and_a_turn_updates_them() {
    let root = TempDir::new().unwrap();
    let (engine, control) = fixture(root.path(), "turn-progress");
    engine.start_provider_checks();
    let limits = wait_for(&engine, |limits| limits.checked_at_ms.is_some()).await;
    assert_eq!(limits.provider, "Codex");
    assert!(!limits.reading);
    assert_eq!(limits.plan.as_deref(), Some("plus"));
    assert_eq!(limits.unavailable, None);
    let windows: Vec<_> = limits
        .windows
        .iter()
        .map(|w| {
            (
                w.id.as_str(),
                w.kind,
                w.used_percent,
                w.resets_at_ms,
                w.window_duration_mins,
            )
        })
        .collect();
    assert_eq!(
        windows,
        vec![
            (
                "primary",
                UsageWindowKind::Session,
                42.0,
                Some(1_900_000_000_000.0),
                Some(300)
            ),
            (
                "secondary",
                UsageWindowKind::Weekly,
                7.0,
                Some(1_900_400_000_000.0),
                Some(10080)
            ),
        ]
    );

    // A failed read keeps the account stale. A partial Turn report can
    // refresh its own window without confirming the other one.
    std::fs::write(control.join("usage-failure"), "").unwrap();
    assert!(
        engine
            .dispatch(Command::RefreshUsageLimits {
                command_id: "fail-before-turn".into(),
                provider_instance: None,
            })
            .accepted
    );
    wait_for(&engine, |limits| {
        !limits.reading && limits.unavailable.is_some()
    })
    .await;
    std::fs::remove_file(control.join("usage-failure")).unwrap();

    // A Turn reports a sparse update: only the five-hour share moves and the
    // known reset time stays.
    let started = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "work".into(),
        expected_draft_revision: None,
    });
    assert!(started.accepted, "{started:?}");
    let updated = wait_for(&engine, |limits| {
        limits
            .windows
            .first()
            .is_some_and(|window| window.used_percent == 55.0)
    })
    .await;
    assert_eq!(updated.windows[0].resets_at_ms, Some(1_900_000_000_000.0));
    assert_eq!(updated.windows[1].used_percent, 7.0);
    assert_eq!(updated.plan.as_deref(), Some("plus"));
    assert!(matches!(
        updated.unavailable,
        Some(UsageLimitsUnavailable::ReadFailed { .. })
    ));
    assert_eq!(updated.checked_at_ms, limits.checked_at_ms);
    let session = started.session_id.unwrap();
    timeout(Duration::from_secs(10), async {
        while !engine
            .read_session_control(&session)
            .is_ok_and(|state| state.summary.latest_turn_status == TurnStatus::Completed)
        {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();

    // A refresh reads again; the read reports the provider's own numbers.
    let reads = requests(&control, "account/rateLimits/read");
    let refresh = engine.dispatch(Command::RefreshUsageLimits {
        command_id: "refresh".into(),
        provider_instance: None,
    });
    assert!(refresh.accepted, "{refresh:?}");
    let refreshed = wait_for(&engine, |limits| {
        !limits.reading && limits.windows[0].used_percent == 42.0
    })
    .await;
    assert_eq!(refreshed.unavailable, None);
    assert_eq!(requests(&control, "account/rateLimits/read"), reads + 1);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_api_key_account_has_no_plan_limits_and_a_refresh_does_not_read_it() {
    let root = TempDir::new().unwrap();
    let (engine, control) = fixture(root.path(), "ordinary");
    std::fs::write(control.join("api-key-account"), "").unwrap();
    engine.start_provider_checks();
    let limits = wait_for(&engine, |limits| limits.checked_at_ms.is_some()).await;
    assert_eq!(
        limits.unavailable,
        Some(UsageLimitsUnavailable::Unsupported)
    );
    assert!(limits.windows.is_empty());
    assert_eq!(requests(&control, "account/rateLimits/read"), 0);
    let refresh = engine.dispatch(Command::RefreshUsageLimits {
        command_id: "refresh".into(),
        provider_instance: Some("default".into()),
    });
    assert!(refresh.accepted, "{refresh:?}");
    assert!(!engine.subscribe().snapshot.usage_limits[0].reading);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_read_keeps_the_last_windows_or_says_why_there_are_none() {
    let root = TempDir::new().unwrap();
    let (engine, control) = fixture(root.path(), "ordinary");
    std::fs::write(control.join("usage-failure"), "").unwrap();
    engine.start_provider_checks();
    let failed = wait_for(&engine, |limits| limits.unavailable.is_some()).await;
    assert!(matches!(
        failed.unavailable,
        Some(UsageLimitsUnavailable::ReadFailed { .. })
    ));
    assert_eq!(failed.checked_at_ms, None);

    std::fs::remove_file(control.join("usage-failure")).unwrap();
    engine.dispatch(Command::RefreshUsageLimits {
        command_id: "recover".into(),
        provider_instance: None,
    });
    let read = wait_for(&engine, |limits| limits.checked_at_ms.is_some()).await;
    assert_eq!(read.unavailable, None);

    std::fs::write(control.join("usage-failure"), "").unwrap();
    let reads = requests(&control, "account/rateLimits/read");
    engine.dispatch(Command::RefreshUsageLimits {
        command_id: "fail-again".into(),
        provider_instance: None,
    });
    let kept = wait_for(&engine, |limits| {
        !limits.reading && requests(&control, "account/rateLimits/read") > reads
    })
    .await;
    assert_eq!(kept.windows, read.windows);
    assert_eq!(kept.checked_at_ms, read.checked_at_ms);
    assert!(matches!(
        kept.unavailable,
        Some(UsageLimitsUnavailable::ReadFailed { .. })
    ));
    engine.shutdown().await;

    // The diagnostic log can establish that both probes ran without
    // recording an account, plan, quota payload or provider error text.
    let trace = std::fs::read_to_string(root.path().join("trace/codex.jsonl")).unwrap();
    assert!(trace.contains("account/read") && trace.contains("account/rateLimits/read"));
    assert!(
        !trace.contains("fixture@example.invalid"),
        "account leaked through the usage probe"
    );
    assert!(
        !trace.contains("rateLimitsByLimitId"),
        "raw limits reached the trace"
    );
    assert!(
        !trace.contains("scripted usage read failed"),
        "raw usage error reached the trace"
    );
}
