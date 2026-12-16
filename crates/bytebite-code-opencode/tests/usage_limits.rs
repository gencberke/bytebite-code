#![cfg(target_os = "macos")]
//! Plan usage limits through the real engine and OpenCode adapter, with only
//! the `opencode` executable scripted.

use bytebite_code_contracts::{
    Command, ProviderUsageLimits, UsageLimitsUnavailable, UsageWindowKind,
};
use bytebite_code_engine::{Engine, ProviderRegistry};
use bytebite_code_opencode::OpenCodeProvider;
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

fn fixture(root: &Path) -> (Engine, PathBuf) {
    let control = root.join("control");
    let workspace = root.join("workspace");
    std::fs::create_dir_all(&control).unwrap();
    std::fs::create_dir_all(&workspace).unwrap();
    let current = std::env::current_exe().unwrap();
    let parent = current.parent().unwrap();
    let peer = std::env::var("BYTEBITE_CODE_TEST_OPENCODE")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            [
                parent.join("bytebite-code-scripted-opencode"),
                parent.join("../bytebite-code-scripted-opencode"),
            ]
            .into_iter()
            .find(|path| path.is_file())
            .expect("build the scripted OpenCode peer first")
            .canonicalize()
            .unwrap()
        });
    let executable = control.join("opencode");
    std::fs::write(
        &executable,
        format!(
            "#!/bin/sh\nexport BYTEBITE_CODE_OPENCODE_SCENARIO=text\nexport BYTEBITE_CODE_OPENCODE_CONTROL_DIR={}\nexec {} \"$@\"\n",
            quote(&control),
            quote(&peer)
        ),
    )
    .unwrap();
    std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
    let registry =
        ProviderRegistry::new("opencode", Arc::new(OpenCodeProvider::new(executable))).unwrap();
    let engine = Engine::open_with_registry(workspace, registry, root.join("store"));
    (engine, control)
}

fn reads(control: &Path) -> usize {
    std::fs::read_to_string(control.join("usage-reads.jsonl"))
        .unwrap_or_default()
        .lines()
        .count()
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

#[tokio::test(flavor = "multi_thread")]
async fn a_successful_check_reads_the_go_allowance_and_a_failed_refresh_keeps_it() {
    let root = TempDir::new().unwrap();
    let (engine, control) = fixture(root.path());
    engine.start_provider_checks();
    let limits = wait_for(&engine, |limits| limits.checked_at_ms.is_some()).await;
    assert_eq!(limits.provider, "OpenCode");
    assert!(!limits.reading);
    assert_eq!(limits.plan.as_deref(), Some("go"));
    assert_eq!(limits.unavailable, None);
    let now = limits.checked_at_ms.unwrap();
    let windows: Vec<_> = limits
        .windows
        .iter()
        .map(|w| {
            (
                w.id.as_str(),
                w.kind,
                w.scope.as_deref(),
                w.used_percent,
                w.resets_at_ms.is_some_and(|resets| resets > now),
                w.window_duration_mins,
            )
        })
        .collect();
    assert_eq!(
        windows,
        vec![
            (
                "go_rolling",
                UsageWindowKind::Session,
                None,
                12.0,
                true,
                Some(300)
            ),
            (
                "go_weekly",
                UsageWindowKind::Weekly,
                None,
                30.0,
                true,
                Some(10080)
            ),
            (
                "go_monthly",
                UsageWindowKind::Monthly,
                None,
                55.0,
                true,
                None
            ),
        ]
    );
    assert_eq!(reads(&control), 1);

    // A refresh that fails keeps the windows and when they were confirmed.
    std::fs::write(control.join("usage-fails"), "").unwrap();
    let refresh = engine.dispatch(Command::RefreshUsageLimits {
        command_id: "refresh".into(),
        provider_instance: None,
    });
    assert!(refresh.accepted, "{refresh:?}");
    let mut kept = wait_for(&engine, |limits| !limits.reading && reads(&control) == 2).await;
    assert!(matches!(
        kept.unavailable.take(),
        Some(UsageLimitsUnavailable::ReadFailed { .. })
    ));
    assert_eq!(kept, limits);

    // OpenCode records a project per folder, so every read runs in the same one.
    let folders: Vec<serde_json::Value> =
        std::fs::read_to_string(control.join("usage-reads.jsonl"))
            .unwrap()
            .lines()
            .map(|line| {
                serde_json::from_str::<serde_json::Value>(line).unwrap()["directory"].take()
            })
            .collect();
    assert_eq!(folders[0], folders[1]);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn refresh_discovers_a_new_go_allowance_without_a_provider_recheck() {
    let root = TempDir::new().unwrap();
    let (engine, control) = fixture(root.path());
    std::fs::write(control.join("no-go-allowance"), "").unwrap();
    engine.start_provider_checks();
    let limits = wait_for(&engine, |limits| limits.checked_at_ms.is_some()).await;
    assert_eq!(
        limits.unavailable,
        Some(UsageLimitsUnavailable::Unsupported)
    );
    assert!(limits.windows.is_empty());
    assert_eq!(limits.plan, None);
    std::fs::remove_file(control.join("no-go-allowance")).unwrap();
    let refresh = engine.dispatch(Command::RefreshUsageLimits {
        command_id: "refresh".into(),
        provider_instance: Some("opencode".into()),
    });
    assert!(refresh.accepted, "{refresh:?}");
    let limits = wait_for(&engine, |limits| {
        !limits.reading && !limits.windows.is_empty()
    })
    .await;
    assert_eq!(limits.plan.as_deref(), Some("go"));
    assert_eq!(reads(&control), 2);
    engine.shutdown().await;
}
