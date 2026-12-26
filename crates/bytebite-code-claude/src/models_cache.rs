//! Observe Claude Code's own catalog freshness, never use it as a model list.
use serde_json::Value;
use std::{
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{fs, io::AsyncReadExt, time};

pub(super) struct Watch {
    directory: PathBuf,
    prefix: String,
}

pub(super) async fn watch(home: Option<PathBuf>, auth: &Value) -> Option<Watch> {
    let org = auth["orgId"].as_str().filter(|id| !id.is_empty())?;
    let watch = Watch {
        directory: home?.join("cache/model-catalog"),
        prefix: format!("{org}-"),
    };
    (!watch.fresh().await?).then_some(watch)
}

impl Watch {
    // Only the signed-in organization's terminal catalog. Ignore Desktop
    // (-ccd), badge files and other accounts sharing the configuration home.
    async fn fresh(&self) -> Option<bool> {
        let mut entries = match fs::read_dir(&self.directory).await {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Some(false),
            Err(_) => return None,
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_millis();
        while let Some(entry) = entries.next_entry().await.ok()? {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !name.starts_with(&self.prefix)
                || !name.ends_with("-cc.json")
                || !entry.file_type().await.ok()?.is_file()
            {
                continue;
            }
            let mut bytes = Vec::new();
            fs::File::open(entry.path())
                .await
                .ok()?
                .take(1024 * 1024)
                .read_to_end(&mut bytes)
                .await
                .ok()?;
            let cache: Value = serde_json::from_slice(&bytes).ok()?;
            if u128::from(cache["staleAt"].as_u64()?) > now {
                return Some(true);
            }
        }
        Some(false)
    }

    pub(super) async fn refreshed(self) -> bool {
        time::timeout(Duration::from_secs(2), async {
            loop {
                if self.fresh().await == Some(true) {
                    return true;
                }
                time::sleep(Duration::from_millis(150)).await;
            }
        })
        .await
        .unwrap_or(false)
    }
}
