//! Observes Codex's `models_cache.json` during passive inspection.
//!
//! `codex app-server` serves the first `model/list` from disk while refreshing
//! `models_cache.json` online in the background. After a CLI upgrade (when
//! `client_version` changes) or once the cache ages, waiting briefly for that
//! write lets `inspect_with_version` list newly released models immediately
//! without keeping the server alive when the cache is already current.

use serde::Deserialize;
use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

const REFRESH_POLL: Duration = Duration::from_millis(100);
const REFRESH_TIMEOUT: Duration = Duration::from_secs(3);
const CACHE_FRESH_WINDOW: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, PartialEq, Eq)]
struct FileStamp {
    len: u64,
    modified: Option<SystemTime>,
}

#[derive(Deserialize)]
struct CacheHeader {
    fetched_at: Option<String>,
    client_version: Option<String>,
}

pub(crate) struct Snapshot {
    path: PathBuf,
    has_auth: bool,
    stamp: Option<FileStamp>,
    fetched_at: Option<String>,
    client_version: Option<String>,
}

async fn file_stamp(path: &Path) -> Option<FileStamp> {
    let meta = tokio::fs::metadata(path).await.ok()?;
    Some(FileStamp {
        len: meta.len(),
        modified: meta.modified().ok(),
    })
}

async fn read_header(path: &Path) -> Option<CacheHeader> {
    let bytes = tokio::fs::read(path).await.ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub(crate) fn normalized_cli_version(version: &str) -> &str {
    version
        .trim()
        .strip_prefix("codex-cli ")
        .unwrap_or(version.trim())
        .trim()
        .strip_prefix('v')
        .unwrap_or(
            version
                .trim()
                .strip_prefix("codex-cli ")
                .unwrap_or(version.trim())
                .trim(),
        )
}

pub(crate) async fn snapshot(codex_home: Option<&Path>) -> Option<Snapshot> {
    let home = codex_home?;
    let path = home.join("models_cache.json");
    let has_auth = tokio::fs::metadata(home.join("auth.json")).await.is_ok();
    let stamp = file_stamp(&path).await;
    let header = if stamp.is_some() {
        read_header(&path).await
    } else {
        None
    };
    Some(Snapshot {
        path,
        has_auth,
        stamp,
        fetched_at: header.as_ref().and_then(|h| h.fetched_at.clone()),
        client_version: header.and_then(|h| h.client_version),
    })
}

impl Snapshot {
    fn needs_wait(&self, cli_version: &str, now: SystemTime) -> bool {
        if self.stamp.is_none() && !self.has_auth {
            return false;
        }
        let Some(stamp) = &self.stamp else {
            return true;
        };
        if self.client_version.as_deref() != Some(cli_version) {
            return true;
        }
        let stale_mtime = stamp
            .modified
            .and_then(|modified| now.duration_since(modified).ok())
            .is_none_or(|age| age >= CACHE_FRESH_WINDOW);
        stale_mtime || self.fetched_at.is_none()
    }

    /// Waits up to 3 seconds for `codex app-server` to write a refreshed
    /// `models_cache.json`. Returns `true` only when a newer cache landed and
    /// callers should query `model/list` again.
    pub(crate) async fn wait_for_refresh(&self, cli_version: &str, spawned_at: SystemTime) -> bool {
        self.wait_for_refresh_within(cli_version, spawned_at, REFRESH_TIMEOUT)
            .await
    }

    async fn wait_for_refresh_within(
        &self,
        cli_version: &str,
        spawned_at: SystemTime,
        limit: Duration,
    ) -> bool {
        if !self.needs_wait(cli_version, spawned_at) {
            return false;
        }
        let deadline = tokio::time::Instant::now() + limit;
        let mut last_seen = self.stamp.clone();
        loop {
            let current = file_stamp(&self.path).await;
            if current.is_some() && current != last_seen {
                last_seen.clone_from(&current);
                if let Some(header) = read_header(&self.path).await {
                    let version_ok = header
                        .client_version
                        .as_deref()
                        .is_none_or(|v| v == cli_version);
                    let fetched_changed =
                        header.fetched_at.is_some() && header.fetched_at != self.fetched_at;
                    let version_changed =
                        self.client_version.as_deref() != Some(cli_version) && version_ok;
                    if fetched_changed || version_changed {
                        return true;
                    }
                }
            }
            let now = tokio::time::Instant::now();
            if now >= deadline {
                return false;
            }
            tokio::time::sleep((deadline - now).min(REFRESH_POLL)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn empty_home_without_auth_or_cache_never_waits() {
        let dir = tempfile::tempdir().unwrap();
        let before = snapshot(Some(dir.path())).await.unwrap();
        let started = tokio::time::Instant::now();
        assert!(
            !before
                .wait_for_refresh_within("0.179.0", SystemTime::now(), Duration::from_secs(2))
                .await
        );
        assert!(started.elapsed() < Duration::from_millis(100));
    }

    #[tokio::test]
    async fn fresh_matching_cache_skips_waiting() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("models_cache.json");
        std::fs::write(
            &path,
            r#"{"fetched_at":"2026-12-21T21:00:00Z","client_version":"0.179.0","models":[]}"#,
        )
        .unwrap();
        let before = snapshot(Some(dir.path())).await.unwrap();
        let started = tokio::time::Instant::now();
        assert!(
            !before
                .wait_for_refresh_within("0.179.0", SystemTime::now(), Duration::from_secs(2))
                .await
        );
        assert!(started.elapsed() < Duration::from_millis(100));
    }

    #[tokio::test]
    async fn version_upgrade_waits_for_the_refreshed_cache_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("models_cache.json");
        std::fs::write(
            &path,
            r#"{"fetched_at":"2026-12-20T00:00:00Z","client_version":"0.178.0","models":[]}"#,
        )
        .unwrap();
        let before = snapshot(Some(dir.path())).await.unwrap();
        let writer_path = path.clone();
        let writer = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(80)).await;
            std::fs::write(
                &writer_path,
                r#"{"fetched_at":"2026-12-21T21:05:00Z","client_version":"0.179.0","models":[]}"#,
            )
            .unwrap();
        });
        assert!(
            before
                .wait_for_refresh_within("0.179.0", SystemTime::now(), Duration::from_secs(2))
                .await
        );
        writer.await.unwrap();
    }
}
