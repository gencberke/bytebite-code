#![cfg(target_os = "macos")]
//! Plan usage limits through the real engine and Antigravity adapter, with
//! only the `agy` executable scripted.

use bytebite_code_antigravity::AntigravityProvider;
use bytebite_code_contracts::{
    Command, ProviderUsageLimits, UsageLimitsUnavailable, UsageWindowKind,
};
use bytebite_code_engine::{Engine, ProviderRegistry};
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
    let peer = std::env::var("BYTEBITE_CODE_TEST_ANTIGRAVITY")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            [
                parent.join("bytebite-code-scripted-antigravity"),
                parent.join("../bytebite-code-scripted-antigravity"),
            ]
            .into_iter()
            .find(|path| path.is_file())
            .expect("build the scripted Antigravity peer first")
            .canonicalize()
            .unwrap()
        });
    let executable = control.join("agy");
    std::fs::write(
        &executable,
        format!(
            "#!/bin/sh\nexport BYTEBITE_CODE_ANTIGRAVITY_SCENARIO=text\nexport BYTEBITE_CODE_ANTIGRAVITY_CONTROL_DIR={}\nexec {} \"$@\"\n",
            quote(&control),
            quote(&peer)
        ),
    )
    .unwrap();
    std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
    let registry = ProviderRegistry::new(
        "antigravity",
        Arc::new(AntigravityProvider::new(executable)),
    )
    .unwrap();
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
async fn a_successful_check_reads_each_quota_group_and_a_failed_refresh_keeps_them() {
    let root = TempDir::new().unwrap();
    let (engine, control) = fixture(root.path());
    engine.start_provider_checks();
    let limits = wait_for(&engine, |limits| limits.checked_at_ms.is_some()).await;
    assert_eq!(limits.provider, "Antigravity");
    assert!(!limits.reading);
    assert_eq!(limits.plan, None);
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
                w.used_percent.round(),
                w.resets_at_ms.map(|resets| resets > now),
                w.window_duration_mins,
            )
        })
        .collect();
    // Argon has a separate five-hour allowance and no weekly row. Untouched
    // windows have no reset, even when the CLI prints a whole window ahead.
    let (session, weekly) = (UsageWindowKind::Session, UsageWindowKind::Weekly);
    assert_eq!(
        windows,
        vec![
            (
                "3p-5h",
                session,
                Some("Claude and GPT"),
                0.0,
                None,
                Some(300)
            ),
            (
                "gemini-5h",
                session,
                Some("Gemini"),
                60.0,
                Some(true),
                Some(300)
            ),
            (
                "gemini-argon-5h",
                session,
                Some("Gemini Argon"),
                0.0,
                None,
                Some(300)
            ),
            (
                "3p-weekly",
                weekly,
                Some("Claude and GPT"),
                0.0,
                None,
                Some(10080)
            ),
            (
                "gemini-weekly",
                weekly,
                Some("Gemini"),
                25.0,
                Some(true),
                Some(10080)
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
    engine.shutdown().await;
}
