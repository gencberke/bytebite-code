use crate::RuntimeRegistry;
use async_trait::async_trait;
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

pub const FOUND_TTL: Duration = Duration::from_secs(60 * 60);
pub const MISSING_TTL: Duration = Duration::from_secs(60);

/// An adapter-proven install target. Update commands are constructed on the host.
#[async_trait]
pub trait ProviderInstallation: Send + Sync {
    fn identity(&self) -> String;
    fn command(&self) -> String;
    fn can_update(&self) -> bool;
    /// The executable this target was resolved from, when the adapter knows it.
    /// Its own version is what the target's release is compared with.
    fn executable(&self) -> Option<PathBuf> {
        None
    }

    /// The latest release. `None` reuses a lookup within its cache lifetime;
    /// `Some(since)` reuses only a lookup that started at or after `since`, so
    /// every profile in one Refresh shares one lookup and its result.
    async fn latest(
        &self,
        fresh_since: Option<Instant>,
        registry: Arc<dyn RuntimeRegistry>,
    ) -> Option<String>;
    /// Runs the installer. `Ok` carries a note to show with the result, such as
    /// a cleanup failure after the installer itself succeeded; an error carries
    /// the installer's own failure and output, with any cleanup failure added.
    async fn update(
        &self,
        registry: Arc<dyn RuntimeRegistry>,
        progress: &mut (dyn FnMut(String) + Send),
    ) -> Result<Option<String>, String>;
}
