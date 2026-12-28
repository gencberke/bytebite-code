//! Copy a user message from history without transferring its original files.
//! Retry and recall share this boundary but have different admission rules.
use super::*;
use bytebite_code_contracts::{MessageAttachment, SessionControl, TurnOrigin};
use bytebite_code_engine::Engine;

// Hold the permit in the blocking operation. A cancelled tab can still have
// one attachment in flight, and subsequent copies must wait for it to finish.
static COPIES: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

pub(super) struct CopyJob {
    _lease: Arc<()>,
    _job: Task<()>,
}

impl CopyJob {
    pub(super) fn start(
        window: &mut Window,
        cx: &mut Cx,
        copy: impl FnOnce(&dyn Fn() -> bool) -> Result<Prepared, String> + Send + 'static,
        complete: impl FnOnce(&mut Desktop, Result<Prepared, String>, &mut Window, &mut Cx) + 'static,
    ) -> Self {
        Self::start_with(&COPIES, window, cx, copy, complete)
    }

    pub(super) fn start_with<T: Send + 'static>(
        reads: &'static tokio::sync::Semaphore,
        window: &mut Window,
        cx: &mut Cx,
        copy: impl FnOnce(&dyn Fn() -> bool) -> Result<T, String> + Send + 'static,
        complete: impl FnOnce(&mut Desktop, Result<T, String>, &mut Window, &mut Cx) + 'static,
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

impl Tab {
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

pub(super) fn original(control: &SessionControl) -> Option<&HistoryItem> {
    let turn = control.latest_turn.as_ref()?;
    let item = turn.user_message.as_ref()?;
    (turn.origin == TurnOrigin::User
        && turn.session_id == control.session_id
        && item.session_id == turn.session_id
        && item.turn_id == turn.id
        && item.kind == ItemKind::UserMessage
        && item.completed
        && item.sender_session_id.is_none()
        && item.child_request.is_none()
        && item.child_item_id.is_none()
        && item.attachments.as_ref().is_none_or(|a| a.len() <= 100))
    .then_some(item)
}

// A committed send or a saved draft takes ownership of the new handles.
// Cleanup skips handles already bound to messages or queues.
pub(super) struct Prepared {
    engine: Engine,
    pub(super) session: String,
    pub(super) text: String,
    pub(super) files: Vec<MessageAttachment>,
}

impl Prepared {
    pub(super) fn copy_message(
        engine: Engine,
        epoch: &str,
        message: &HistoryItem,
        destination: crate::history::MessageCopy,
        cancelled: impl Fn() -> bool,
    ) -> Result<Self, String> {
        let text = destination.read(
            &engine,
            epoch,
            &message.session_id,
            &message.text,
            &cancelled,
        )?;
        if cancelled() {
            return Err("Message copy cancelled.".into());
        }
        let mut prepared = Prepared {
            engine,
            session: message.session_id.clone(),
            text,
            files: vec![],
        };
        for file in message.attachments.iter().flatten() {
            if cancelled() {
                return Err("Message copy cancelled.".into());
            }
            let copy = prepared.engine.prepare_saved_attachment(
                &message.session_id,
                &message.id,
                &file.id,
            )?;
            prepared.files.push(copy);
        }
        Ok(prepared)
    }
}

impl Drop for Prepared {
    fn drop(&mut self) {
        if self.files.is_empty() {
            return;
        }
        let engine = self.engine.clone();
        let session = self.session.clone();
        let files = std::mem::take(&mut self.files);
        let cleanup = move || {
            for file in files {
                let _ = engine.remove_draft_attachment(Some(&session), &file.id);
            }
        };
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn_blocking(cleanup);
        } else {
            cleanup();
        }
    }
}
