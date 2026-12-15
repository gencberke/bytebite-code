//! OpenCode plan usage limits: the OpenCode Go allowance of the signed-in
//! Console workspace, as OpenCode's own server reports it.
use bytebite_code_contracts::{
    UsageLimitsReport, UsageLimitsUnavailable, UsageWindow, UsageWindowKind,
};
use bytebite_code_provider::RuntimeRegistry;
use serde_json::Value;
#[cfg(unix)]
use std::{
    io::ErrorKind,
    os::unix::fs::{DirBuilderExt, MetadataExt},
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

const FIVE_HOURS: u32 = 5 * 60;
const WEEK: u32 = 7 * 24 * 60;
const NOT_READ: &str = "OpenCode could not read usage.";

/// OpenCode records a project for every folder one of its servers starts in.
/// Passive checks and usage reads therefore share the same kept,
/// empty folder, which OpenCode records once.
#[cfg(unix)]
pub(super) fn read_directory() -> Result<PathBuf, String> {
    // SAFETY: geteuid takes no arguments.
    let uid = unsafe { libc::geteuid() };
    kept_directory(
        std::env::temp_dir().join("bytebite-code-opencode-usage"),
        uid,
    )
}

/// Without an owner and mode check the shared temporary folder could be
/// redirected through a link or reparse point, so other platforms refuse.
#[cfg(not(unix))]
pub(super) fn read_directory() -> Result<PathBuf, String> {
    Err("The OpenCode usage directory is currently supported only on Unix.".into())
}

#[cfg(unix)]
fn kept_directory(path: PathBuf, uid: u32) -> Result<PathBuf, String> {
    let kept = match std::fs::DirBuilder::new().mode(0o700).create(&path) {
        Ok(()) => true,
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            // Never follow a link someone else left under this name.
            std::fs::symlink_metadata(&path).is_ok_and(|entry| {
                entry.is_dir() && entry.uid() == uid && entry.mode() & 0o022 == 0
            })
        }
        Err(_) => false,
    };
    kept.then_some(path)
        .ok_or_else(|| "Could not create the OpenCode usage directory.".into())
}

/// `opencode --standalone api GET /api/experimental/usage/limits` asks a
/// private server, so OpenCode's background service is not started. It opens
/// no conversation, sends no model request and starts no login.
pub(crate) async fn read(
    executable: &Path,
    workspace: &Path,
    registry: Option<Arc<dyn RuntimeRegistry>>,
) -> Result<UsageLimitsReport, String> {
    bytebite_code_runtime::usage_probe(
        executable,
        workspace,
        &[
            "--standalone",
            "api",
            "GET",
            "/api/experimental/usage/limits",
        ],
        registry,
        "OpenCode",
        report,
    )
    .await
}

/// The Go allowance's three windows, named as T3 Code names them. An account
/// that is not signed in to OpenCode Console, or has no Go allowance, has no
/// plan limits.
pub(crate) fn report(printed: &Value) -> Result<UsageLimitsReport, String> {
    let data = printed.get("data").ok_or(NOT_READ)?;
    let go = &data["go"];
    if go.is_null() {
        return Ok(UsageLimitsReport {
            plan: None,
            windows: Vec::new(),
            unavailable: Some(UsageLimitsUnavailable::Unsupported),
        });
    }
    let windows: Vec<UsageWindow> = [
        (
            "go_rolling",
            "rolling",
            UsageWindowKind::Session,
            Some(FIVE_HOURS),
        ),
        ("go_weekly", "weekly", UsageWindowKind::Weekly, Some(WEEK)),
        ("go_monthly", "monthly", UsageWindowKind::Monthly, None),
    ]
    .into_iter()
    .filter_map(|(id, name, kind, duration)| {
        let window = &go[name];
        let used = window["percent"].as_f64().filter(|used| used.is_finite())?;
        Some(UsageWindow {
            id: id.into(),
            kind,
            scope: None,
            used_percent: used.clamp(0.0, 100.0),
            // Epoch milliseconds already.
            resets_at_ms: window["resetsAt"]
                .as_f64()
                .filter(|resets| resets.is_finite() && *resets > 0.0),
            window_duration_mins: duration,
        })
    })
    .collect();
    if windows.is_empty() {
        return Err(NOT_READ.into());
    }
    Ok(UsageLimitsReport {
        plan: Some("go".into()),
        windows,
        unavailable: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[cfg(unix)]
    #[test]
    fn a_kept_directory_must_be_owned_and_not_a_link_or_writable_by_others() {
        let root = tempfile::tempdir().unwrap();
        let uid = root.path().metadata().unwrap().uid();
        let path = root.path().join("usage");
        let link = root.path().join("link");
        kept_directory(path.clone(), uid).unwrap();
        kept_directory(path.clone(), uid).unwrap();
        assert!(kept_directory(path.clone(), uid.wrapping_add(1)).is_err());
        std::os::unix::fs::symlink(&path, &link).unwrap();
        assert!(kept_directory(link, uid).is_err());
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o777)).unwrap();
        assert!(kept_directory(path, uid).is_err());
    }

    #[test]
    fn an_account_without_a_go_allowance_has_no_plan_limits() {
        let unsupported = Some(UsageLimitsUnavailable::Unsupported);
        // Not signed in to OpenCode Console.
        let signed_out = report(&json!({"location":{"directory":"/tmp"},"data":null})).unwrap();
        assert_eq!(signed_out.unavailable, unsupported);
        // A Console workspace with budgets only.
        let no_go = report(&json!({"data":{"workspace":{"id":"wrk_1"},"budgets":[]}})).unwrap();
        assert_eq!(no_go.unavailable, unsupported);
        assert!(no_go.windows.is_empty());
        // Anything else is not a usage reply.
        assert!(report(&json!({"_tag":"UnauthorizedError","message":"no"})).is_err());
        assert!(report(&json!({"data":{"go":{}}})).is_err());
    }
}
