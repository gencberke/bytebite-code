//! Asks a slash menu read to stop (GEN-75). The read then ends promptly but
//! still cleans up what it started, so Antigravity's probe conversation is
//! closed; its answer is ignored.
use tokio::sync::watch;

/// What a stopped read reports, the same from every adapter.
pub const CATALOG_READ_STOPPED: &str = "The slash menu read was stopped.";

/// The read's side: whether it has been asked to stop.
#[derive(Clone, Debug)]
pub struct CatalogCancel(watch::Receiver<bool>);

/// The engine's side: asks the read to stop.
#[derive(Debug)]
pub struct CatalogStop(watch::Sender<bool>);

impl CatalogCancel {
    pub fn new() -> (CatalogStop, Self) {
        let (stop, cancel) = watch::channel(false);
        (CatalogStop(stop), Self(cancel))
    }

    /// A read nobody stops.
    pub fn never() -> Self {
        Self::new().1
    }

    pub fn is_cancelled(&self) -> bool {
        *self.0.borrow()
    }

    /// Resolves once the read is asked to stop; never when its asker is gone
    /// without asking.
    pub async fn cancelled(&mut self) {
        if self.0.wait_for(|stopped| *stopped).await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

impl CatalogStop {
    pub fn stop(&self) {
        self.0.send_replace(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn a_stop_reaches_the_read_and_a_dropped_asker_never_does() {
        let (stop, mut cancel) = CatalogCancel::new();
        assert!(!cancel.is_cancelled());
        stop.stop();
        cancel.cancelled().await;
        assert!(cancel.is_cancelled());

        let mut never = CatalogCancel::never();
        assert!(
            tokio::time::timeout(Duration::from_millis(20), never.cancelled())
                .await
                .is_err()
        );
    }
}
