//! Copy a user message from history without transferring its original files.
//! Retry and recall share this boundary but have different admission rules.
use super::*;
pub(super) use bytebite_code_native_client::workspace_access::retry::{Prepared, original};

// Hold the permit in the blocking operation. A cancelled tab can still have
// one attachment in flight, and subsequent copies must wait for it to finish.
static COPIES: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

pub(super) struct CopyJob {
    _lease: Arc<()>,
    _job: Task<()>,
}

impl CopyJob {
    pub(super) fn start<V: 'static, T: Send + 'static>(
        window: &mut Window,
        cx: &mut Context<V>,
        copy: impl FnOnce(&dyn Fn() -> bool) -> Result<T, String> + Send + 'static,
        complete: impl FnOnce(&mut V, Result<T, String>, &mut Window, &mut Context<V>) + 'static,
    ) -> Self {
        Self::start_with(&COPIES, window, cx, copy, complete)
    }

    pub(super) fn start_with<V: 'static, T: Send + 'static>(
        reads: &'static tokio::sync::Semaphore,
        window: &mut Window,
        cx: &mut Context<V>,
        copy: impl FnOnce(&dyn Fn() -> bool) -> Result<T, String> + Send + 'static,
        complete: impl FnOnce(&mut V, Result<T, String>, &mut Window, &mut Context<V>) + 'static,
    ) -> Self {
        let lease = Arc::new(());
        let owner = Arc::downgrade(&lease);
        let job = cx.spawn_in(window, async move |this, cx| {
            let Ok(permit) = reads.acquire().await else {
                return;
            };
            let weak = owner.clone();
            let result = tokio::task::spawn_blocking(move || {
                let _permit = permit;
                let cancelled = || weak.upgrade().is_none();
                if cancelled() {
                    return Err("Message copy cancelled.".into());
                }
                copy(&cancelled)
            })
            .await
            .map_err(|_| "Could not prepare the message.".to_owned())
            .and_then(|v| v);
            let _ = this.update_in(cx, |this, w, cx| {
                if owner.upgrade().is_some() {
                    complete(this, result, w, cx);
                }
            });
        });
        Self {
            _lease: lease,
            _job: job,
        }
    }
}

impl Conversation {
    pub(in crate::desktop) fn cancel_message_copies(&mut self) -> bool {
        let interrupted = self
            .conversation
            .copying
            .take()
            .is_some_and(|p| p.is_current());
        self.cancel_recall();
        self.conversation.retry.preparing = None;
        interrupted
    }
}

#[cfg(feature = "driver")]
impl Desktop {
    pub(in crate::desktop) fn hold_message_copy() -> Option<tokio::sync::SemaphorePermit<'static>> {
        COPIES.try_acquire().ok()
    }
}
