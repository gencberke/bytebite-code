//! Private message files never use workspace I/O. Hold a bounded immutable
//! copy locally so a later change to a picked path cannot change a send.
mod intake;
use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use bytebite_code_contracts::RemoteMessageFile;
use sha2::{Digest, Sha256};
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};

const BLOCK: usize = 128 * 1024;
const PER_FILE: usize = 50 * 1024 * 1024;
const TOTAL: usize = 80 * 1024 * 1024;
const TOO_LARGE: &str = "Choose up to 100 nonempty files, 50 MiB each and 80 MiB in total.";

#[derive(Clone)]
pub(super) struct Attachment {
    pub(super) name: String,
    pub(super) bytes: Arc<Vec<u8>>,
}
fn validate(name: &str, size: usize) -> Result<(), &'static str> {
    if name.trim().is_empty()
        || name.len() > 255
        || name.contains(['/', '\\'])
        || name.contains(char::is_control)
    {
        return Err("Choose a file with a valid name of up to 255 UTF-8 bytes.");
    }
    if !(1..=PER_FILE).contains(&size) {
        return Err(TOO_LARGE);
    }
    Ok(())
}

#[derive(Clone, Default)]
pub(super) struct Upload(Arc<AtomicU8>);
impl Upload {
    pub(super) fn cancel(&self) -> bool {
        self.0
            .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }
    fn staging(&self) -> bool {
        self.0.load(Ordering::Acquire) == 0
    }
    // The same transition decides whether Cancel won or one Send may start.
    pub(super) fn admit(&self) -> bool {
        self.0
            .compare_exchange(0, 2, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    pub(super) async fn stage(
        &self,
        remote: &Remote,
        key: &DraftKey,
        intent: &str,
        files: &[Attachment],
    ) -> Option<Vec<RemoteMessageFile>> {
        if !key.peer.manage() {
            return None;
        }
        self.blocks(&key.session, intent, files, |call| {
            remote.agent(&key.peer, call)
        })
        .await
    }
    async fn blocks<F: Future<Output = Result<Reply, String>>>(
        &self,
        session: &str,
        intent: &str,
        files: &[Attachment],
        mut send: impl FnMut(Call) -> F,
    ) -> Option<Vec<RemoteMessageFile>> {
        if files.is_empty()
            || files.len() > 100
            || files.iter().map(|f| f.bytes.len()).sum::<usize>() > TOTAL
        {
            return None;
        }
        let mut manifest = Vec::with_capacity(files.len());
        for (index, file) in files.iter().enumerate() {
            validate(&file.name, file.bytes.len()).ok()?;
            let mut digest = Sha256::new();
            let mut offset = 0;
            for part in file.bytes.chunks(BLOCK) {
                if !self.staging() {
                    return None;
                }
                let call = Call::MessageBlock {
                    session_id: session.to_owned(),
                    intent_id: intent.into(),
                    index: index as u16,
                    offset,
                    data_base64: STANDARD.encode(part),
                };
                let Reply::MessageBlock { received } = send(call).await.ok()? else {
                    return None;
                };
                offset += part.len() as u32;
                if received != offset {
                    return None;
                }
                digest.update(part);
            }
            manifest.push(RemoteMessageFile {
                name: file.name.clone(),
                size_bytes: offset,
                sha256: format!("{:x}", digest.finalize()),
            });
        }
        self.staging().then_some(manifest)
    }

    pub(super) fn panel(&self, cx: &Context<PeerView>) -> Div {
        let transfer = self.clone();
        div()
            .flex()
            .gap_2()
            .items_center()
            .child(match self.0.load(Ordering::Acquire) {
                1 => "Cancelling upload…",
                2 => "Confirming delivery…",
                _ => "Uploading private attachments…",
            })
            .when(self.staging(), |row| {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn cancellation_and_dispatch_are_mutually_exclusive() {
        let transfer = Upload::default();
        let sender = transfer.clone();
        assert!(transfer.cancel());
        assert!(!sender.admit());
        let transfer = Upload::default();
        assert!(transfer.admit());
        assert!(!transfer.cancel());
        assert!(!transfer.admit());
    }
    #[::core::prelude::v1::test]
    fn validates_wire_names_by_utf8_bytes_and_limits_before_staging() {
        for invalid in ["", "  ", "sub/file", "sub\\file", "x\ny"] {
            assert!(validate(invalid, 1).is_err())
        }
        assert!(validate(&"ş".repeat(128), 1).is_err());
        assert!(validate("a", PER_FILE).is_ok());
        assert!(validate("a", 0).is_err());
        assert!(validate("a", PER_FILE + 1).is_err());
    }

    #[tokio::test]
    async fn staged_manifest_requires_contiguous_acknowledgements_for_the_reviewed_target() {
        use std::future::ready;
        let files = [
            Attachment {
                name: "sample.bin".into(),
                bytes: Arc::new(vec![71; BLOCK + 1]),
            },
            Attachment {
                name: "note.txt".into(),
                bytes: Arc::new(vec![1, 2, 3]),
            },
        ];
        let mut received = [Vec::new(), Vec::new()];
        let upload = Upload::default();
        let result = upload
            .blocks("selected", "intent", &files, |call| {
                let Call::MessageBlock {
                    session_id,
                    intent_id,
                    index,
                    offset,
                    data_base64,
                } = call
                else {
                    panic!("Only staging is allowed")
                };
                assert_eq!(session_id, "selected");
                assert_eq!(intent_id, "intent");
                let buffer = &mut received[index as usize];
                assert_eq!(offset as usize, buffer.len());
                let bytes = STANDARD.decode(data_base64).unwrap();
                assert!(bytes.len() <= BLOCK);
                buffer.extend(bytes);
                ready(Ok(Reply::MessageBlock {
                    received: buffer.len() as u32,
                }))
            })
            .await
            .unwrap();
        assert_eq!(result.len(), 2);
        for (index, file) in files.iter().enumerate() {
            assert_eq!(&received[index], file.bytes.as_ref());
            assert_eq!(result[index].name, file.name);
            assert_eq!(result[index].size_bytes as usize, received[index].len());
            assert_eq!(
                result[index].sha256,
                format!("{:x}", Sha256::digest(&received[index]))
            );
        }
        let mut sent = 0;
        assert!(
            upload
                .blocks("selected", "new", &files, |_| {
                    sent += 1;
                    ready(Ok(Reply::MessageBlock { received: 1 }))
                })
                .await
                .is_none()
        );
        assert_eq!(sent, 1);
        let other = upload.clone();
        let mut sent = 0;
        assert!(
            upload
                .blocks("selected", "cancel", &files, |_| {
                    sent += 1;
                    other.cancel();
                    ready(Ok(Reply::MessageBlock {
                        received: BLOCK as u32,
                    }))
                })
                .await
                .is_none()
        );
        assert_eq!(sent, 1);
    }
}
