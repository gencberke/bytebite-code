//! Only newly created handles and a saved editor transition confer cleanup authority.
use super::LocalWorkspace;
use crate::delivery::{Composers, Editor};
use crate::drafts::{Draft, LOCAL};
use bytebite_code_contracts::MessageAttachment;
use bytebite_code_engine::Engine;
use std::fs::File;

impl LocalWorkspace {
    pub fn prepare_files(&self, session: Option<&str>) -> PreparedFiles {
        PreparedFiles {
            engine: self.engine.clone(),
            session: session.map(str::to_owned),
            files: Vec::new(),
        }
    }
}

/// A single, non-cloneable owner for a batch of freshly prepared files.
/// There is no constructor from metadata or attachment ids.
pub struct PreparedFiles {
    engine: Engine,
    session: Option<String>,
    files: Vec<MessageAttachment>,
}

impl PreparedFiles {
    pub fn file(&mut self, name: &str, file: File) -> Result<(), String> {
        let copy =
            self.engine
                .prepare_message_attachment_file(self.session.as_deref(), name, file)?;
        self.files.push(copy);
        Ok(())
    }

    pub fn clipboard(&mut self, name: &str, bytes: Vec<u8>) -> Result<(), String> {
        let copy = self
            .engine
            .prepare_message_attachment(self.session.as_deref(), name, bytes)?;
        self.files.push(copy);
        Ok(())
    }

    pub fn copy_saved(&mut self, item: &str, source: &str) -> Result<(), String> {
        let session = self.session.as_deref().ok_or("Missing source session.")?;
        let copy = self
            .engine
            .prepare_saved_attachment(session, item, source)?;
        self.files.push(copy);
        Ok(())
    }

    pub fn metadata(&self) -> &[MessageAttachment] {
        &self.files
    }

    /// Intake takes ownership even if saving the in-memory edit later fails.
    pub fn adopt(mut self) -> Vec<MessageAttachment> {
        std::mem::take(&mut self.files)
    }

    /// A recovered fork can have dropped some chips during admission.
    pub fn adopt_saved(mut self, draft: &Draft) -> Vec<MessageAttachment> {
        self.files
            .extract_if(.., |file| draft.attachment_ids.contains(&file.id))
            .collect()
    }
}

impl Drop for PreparedFiles {
    fn drop(&mut self) {
        if !self.files.is_empty() {
            release(
                self.engine.clone(),
                self.session.take(),
                std::mem::take(&mut self.files).into_iter().map(|f| f.id),
            );
        }
    }
}

fn release(
    engine: Engine,
    session: Option<String>,
    ids: impl Iterator<Item = String> + Send + 'static,
) {
    // On runtime teardown leave abandoned files to startup reclamation.
    if let Ok(runtime) = tokio::runtime::Handle::try_current() {
        runtime.spawn_blocking(move || {
            for id in ids {
                let _ = engine.remove_draft_attachment(session.as_deref(), &id);
            }
        });
    }
}

impl Composers {
    /// The editor selects a durable row. The index selects a chip in that
    /// exact revision. Only the client decides whether cleanup is safe.
    pub fn remove_local_chip(
        &self,
        editor: &Editor,
        before: &Draft,
        index: usize,
    ) -> Result<Draft, String> {
        self.verify(editor)?;
        let (mut draft, pending) = self.store.composer(LOCAL, editor.key())?;
        if draft != *before || index >= draft.attachment_ids.len() {
            return Err("The draft changed. Check the attachment again.".into());
        }
        let removed = draft.attachment_ids.remove(index);
        self.store.save(LOCAL, editor.key(), &draft)?;
        if !pending && !draft.attachment_ids.contains(&removed) {
            release(
                self.engine.clone(),
                editor.session().map(str::to_owned),
                std::iter::once(removed),
            );
        }
        Ok(draft)
    }
}
