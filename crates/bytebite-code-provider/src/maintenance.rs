use crate::RuntimeRegistry;
use async_trait::async_trait;
use std::{sync::Arc, time::Duration};

pub const FOUND_TTL: Duration = Duration::from_secs(60 * 60);
pub const MISSING_TTL: Duration = Duration::from_secs(60);

/// An adapter-proven install target. Update commands are constructed on the host.
#[async_trait]
pub trait ProviderInstallation: Send + Sync {
    fn identity(&self) -> String;
    fn command(&self) -> String;
    fn can_update(&self) -> bool;

    async fn latest(&self, fresh: bool, registry: Arc<dyn RuntimeRegistry>) -> Option<String>;
    /// Runs the installer. `Ok` carries a note to show with the result, such as
    /// a cleanup failure after the installer itself succeeded; an error carries
    /// the installer's own failure and output, with any cleanup failure added.
    async fn update(
        &self,
        registry: Arc<dyn RuntimeRegistry>,
        progress: &mut (dyn FnMut(String) + Send),
    ) -> Result<Option<String>, String>;
}
