//! File intake is local to the window. The client owns upload admission.
mod intake;
use super::*;
pub(super) use crate::remote::attachments::{Attachment, Upload};
use crate::remote::attachments::{PER_FILE, TOO_LARGE, TOTAL, validate};
use std::sync::Arc;

pub(super) fn panel(upload: &Upload, cx: &Context<PeerView>) -> Div {
    let transfer = upload.clone();
    div()
        .flex()
        .gap_2()
        .items_center()
        .child(if upload.admitted() {
            "Confirming delivery…"
        } else if upload.staging() {
            "Uploading private attachments…"
        } else {
            "Cancelling upload…"
        })
        .when(upload.staging(), |row| {
            row.child(
                Button::new("cancel-attachments")
                    .small()
                    .label("Cancel upload")
                    .on_click(cx.listener(move |_, _, _, cx| {
                        transfer.cancel();
                        cx.notify();
                    })),
            )
        })
}

// One counter per window, accessed only on the GPUI thread. The network
// receives a slice of immutable files and never owns a second quota charge.
#[derive(Clone, Default)]
pub struct WindowBudget(std::rc::Rc<std::cell::Cell<Usage>>);

#[derive(Clone, Copy, Default)]
struct Usage {
    count: usize,
    bytes: usize,
}

impl Usage {
    fn of(files: &[Attachment]) -> Self {
        Self {
            count: files.len(),
            bytes: files.iter().map(|f| f.bytes.len()).sum(),
        }
    }
}

const FULL: &str = "Draft attachment storage is full. Send or remove files in another draft first.";

// A preflight snapshot may cross to the blocking reader. It is never a
// reservation. Adoption always reads both current limits again.
#[derive(Clone, Copy)]
struct Room {
    message: Usage,
    window: Usage,
}

impl Room {
    fn check(self, count: usize, bytes: usize) -> Result<(), &'static str> {
        if count > 100 - self.message.count || bytes > TOTAL - self.message.bytes {
            return Err(TOO_LARGE);
        }
        if count > 200 - self.window.count || bytes > 2 * TOTAL - self.window.bytes {
            return Err(FULL);
        }
        Ok(())
    }
}

// Never clone a file owner or hand out mutable access to its Vec. Moving it
// from a composer to retained work or back keeps the original window charge.
pub(super) struct DraftFiles {
    budget: WindowBudget,
    files: Vec<Attachment>,
}

impl std::ops::Deref for DraftFiles {
    type Target = [Attachment];
    fn deref(&self) -> &Self::Target {
        &self.files
    }
}

impl WindowBudget {
    pub(super) fn empty(&self) -> DraftFiles {
        DraftFiles {
            budget: self.clone(),
            files: Vec::new(),
        }
    }
}

impl DraftFiles {
    fn room(&self) -> Room {
        Room {
            message: Usage::of(self),
            window: self.budget.0.get(),
        }
    }

    pub(super) fn adopt(&mut self, batch: Vec<Attachment>) -> Result<(), &'static str> {
        let added = Usage::of(&batch);
        let room = self.room();
        room.check(added.count, added.bytes)?;
        self.files.extend(batch);
        self.budget.0.set(Usage {
            count: room.window.count + added.count,
            bytes: room.window.bytes + added.bytes,
        });
        Ok(())
    }

    fn release(&self, removed: Usage) {
        let total = self.budget.0.get();
        self.budget.0.set(Usage {
            count: total.count - removed.count,
            bytes: total.bytes - removed.bytes,
        });
    }

    fn remove(&mut self, index: usize) {
        let file = self.files.remove(index);
        self.release(Usage {
            count: 1,
            bytes: file.bytes.len(),
        });
    }

    pub(super) fn clear(&mut self) {
        self.release(Usage::of(self));
        self.files.clear();
    }
}

impl Drop for DraftFiles {
    fn drop(&mut self) {
        self.clear();
    }
}
