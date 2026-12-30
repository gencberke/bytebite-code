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
