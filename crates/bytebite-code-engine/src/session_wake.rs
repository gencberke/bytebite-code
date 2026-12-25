//! One wall-clock wake for a Session, alive for the current application run.
//! Dropping it cancels it. The ticket lets the command it starts prove that it
//! is still the Session's current wake.
use super::{Engine, id, now};
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinHandle;

/// The monotonic clock stops while the computer sleeps, so a wake reads the
/// wall clock at least this often.
const WAKE_POLL: Duration = Duration::from_secs(30);

pub(super) struct Wake {
    pub(super) ticket: String,
    pub(super) at: f64,
    task: JoinHandle<()>,
}

impl Drop for Wake {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Engine {
    /// Run `due` with the wake's ticket once the wall clock reaches `at`.
    pub(super) fn wake_at(
        &self,
        at: f64,
        due: impl FnOnce(Engine, String) + Send + 'static,
    ) -> Wake {
        let ticket = id();
        let token = ticket.clone();
        let engine = Arc::downgrade(&self.0);
        let task = tokio::spawn(async move {
            loop {
                let left = at - now();
                if left <= 0.0 {
                    break;
                }
                tokio::time::sleep(WAKE_POLL.min(Duration::from_millis(left.ceil() as u64))).await;
            }
            let _ = tokio::task::spawn_blocking(move || {
                if let Some(inner) = engine.upgrade() {
                    due(Self(inner), token);
                }
            })
            .await;
        });
        Wake { ticket, at, task }
    }
}
