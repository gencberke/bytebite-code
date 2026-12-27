//! A connection owns a bounded, short-lived inbox. Blocks can neither name a
//! host path nor start work. Only the first owner of a reserved send intent
//! can turn them into the engine's private, freshly identified attachments.
use super::*;
use crate::{attachment_content::FILE_LIMIT, attachments::MAX_PER_MESSAGE};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::{sync::Mutex, time::Duration};
use tokio::time::Instant;

const BLOCK: usize = 128 * 1024;
const MAX_BYTES: usize = 80 * 1024 * 1024;
const EXPIRY: Duration = Duration::from_secs(10 * 60);
const REFUSED: &str = "Check the selected files and send the message again.";

/// One authenticated link, discarded on reconnect or grant changes. Only
/// the durable principal, never the link's staging area, survives a retry.
#[derive(Clone)]
pub struct RemoteOwner {
    pub(super) principal: String,
    inbox: Arc<Mutex<Inbox>>,
}

#[derive(Default)]
struct Inbox {
    files: Vec<Upload>,
    cleaning: bool,
}

struct Upload {
    session: String,
    intent: String,
    index: u16,
    last: Instant,
    chunks: Vec<Vec<u8>>,
    length: usize,
}

impl RemoteOwner {
    pub fn new(principal: String) -> Self {
        Self {
            principal,
            inbox: Default::default(),
        }
    }

    fn expire(&self, inbox: &mut Inbox) {
        if inbox.cleaning {
            return;
        }
        inbox.cleaning = true;
        let weak = Arc::downgrade(&self.inbox);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(EXPIRY).await;
                let Some(inbox) = weak.upgrade() else { break };
                let Ok(mut pending) = inbox.lock() else { break };
                pending.files.retain(|file| file.last.elapsed() < EXPIRY);
                if pending.files.is_empty() {
                    pending.cleaning = false;
                    break;
                }
            }
        });
    }

    pub(super) fn append(
        &self,
        session: &str,
        intent: &str,
        index: u16,
        offset: u32,
        data: String,
    ) -> Result<Reply, String> {
        if !valid_intent(intent)
            || index as usize >= MAX_PER_MESSAGE
            || data.len() > BLOCK.div_ceil(3) * 4
        {
            return Err(REFUSED.into());
        }
        let bytes = STANDARD.decode(data).map_err(|_| REFUSED)?;
        let offset = offset as usize;
        if bytes.is_empty()
            || bytes.len() > BLOCK
            || offset + bytes.len() > FILE_LIMIT
            || !offset.is_multiple_of(BLOCK)
        {
            return Err(REFUSED.into());
        }
        let mut inbox = self.inbox.lock().map_err(|_| STORAGE)?;
        inbox.files.retain(|file| file.last.elapsed() < EXPIRY);
        if inbox.files.iter().map(|file| file.length).sum::<usize>() + bytes.len() > MAX_BYTES {
            return Err(REFUSED.into());
        }
        let pos = inbox
            .files
            .iter()
            .position(|f| f.intent == intent && f.index == index);
        let file = if let Some(pos) = pos {
            &mut inbox.files[pos]
        } else {
            if offset != 0 || inbox.files.len() >= MAX_PER_MESSAGE {
                return Err(REFUSED.into());
            }
            self.expire(&mut inbox);
            inbox.files.push(Upload {
                session: session.into(),
                intent: intent.into(),
                index,
                last: Instant::now(),
                chunks: Vec::new(),
                length: 0,
            });
            inbox.files.last_mut().unwrap()
        };
        if file.session != session || file.length != offset {
            return Err(REFUSED.into());
        }
        file.length += bytes.len();
        file.chunks.push(bytes);
        let received = file.length as u32;
        // Files are sent in order. A long upload of the last file keeps its
        // earlier siblings alive, never another, abandoned intent.
        let now = Instant::now();
        for member in inbox.files.iter_mut().filter(|f| f.intent == intent) {
            member.last = now;
        }
        Ok(Reply::MessageBlock { received })
    }

    pub(super) fn discard(&self, intent: &str) {
        if let Ok(mut pending) = self.inbox.lock() {
            pending.files.retain(|file| file.intent != intent)
        }
    }

    fn take(&self, intent: &str) -> Option<Vec<Upload>> {
        let mut pending = self.inbox.lock().ok()?;
        let (mut files, remaining): (Vec<_>, _) = std::mem::take(&mut pending.files)
            .into_iter()
            .partition(|file| file.intent == intent);
        pending.files = remaining;
        files.sort_unstable_by_key(|file| file.index);
        Some(files)
    }
}

/// Claimed rows belong to the durable message or queue. Release anything
/// else, including a partially prepared batch and work refused at admission.
pub(super) struct PreparedFiles<'a> {
    engine: &'a Engine,
    draft: Option<&'a str>,
    pub(super) ids: Vec<String>,
}

impl<'a> PreparedFiles<'a> {
    pub(super) fn prepare(
        engine: &'a Engine,
        owner: Option<&RemoteOwner>,
        intent: &str,
        session: &'a str,
        start: bool,
        manifest: Option<Vec<RemoteMessageFile>>,
        cancelled: &dyn Fn() -> bool,
    ) -> Option<Self> {
        let mut prepared = Self {
            engine,
            draft: (!start).then_some(session),
            ids: Vec::new(),
        };
        let Some(files) = manifest else {
            return Some(prepared);
        };
        let uploads = owner?.take(intent)?;
        if files.is_empty() || files.len() != uploads.len() {
            return None;
        }
        for (index, (file, upload)) in files.into_iter().zip(uploads).enumerate() {
            if cancelled()
                || upload.session != session
                || index != upload.index as usize
                || file.size_bytes as usize != upload.length
                || upload.last.elapsed() >= EXPIRY
            {
                return None;
            }
            let bytes = upload.chunks.concat();
            if format!("{:x}", Sha256::digest(&bytes)) != file.sha256 {
                return None;
            }
            let attachment = engine
                .prepare_message_attachment(prepared.draft, &file.name, bytes)
                .ok()?;
            prepared.ids.push(attachment.id);
        }
        Some(prepared)
    }
}

impl Drop for PreparedFiles<'_> {
    fn drop(&mut self) {
        for id in &self.ids {
            let _ = self.engine.remove_draft_attachment(self.draft, id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn an_active_multifile_message_outlives_an_abandoned_upload() {
        let link = RemoteOwner::new("phone".into());
        link.append("chat", "old", 0, 0, STANDARD.encode(b"orphan"))
            .unwrap();
        link.append("chat", "active", 0, 0, STANDARD.encode(b"first"))
            .unwrap();
        tokio::task::yield_now().await;
        tokio::time::advance(EXPIRY * 3 / 4).await;
        link.append("chat", "active", 1, 0, STANDARD.encode(vec![0; BLOCK]))
            .unwrap();
        tokio::time::advance(EXPIRY / 2).await;
        link.append("chat", "active", 1, BLOCK as u32, STANDARD.encode(b"last"))
            .unwrap();
        assert!(link.take("old").unwrap().is_empty());
        let batch = link.take("active").unwrap();
        assert_eq!(batch.len(), 2);
        assert_eq!(batch[0].chunks.concat(), b"first");
        assert_eq!(batch[1].length, BLOCK + 4);
    }
}
