//! Local operations for a window's existing host. The caller retains the
//! original worker scheduling, cancellation and stale-result checks.
mod attachments;
pub use attachments::PreparedFiles;
pub mod checkout;
#[cfg(feature = "driver")]
pub mod remote_driver;
pub mod retry;

use bytebite_code_contracts::{
    ArchivedSessionPage, ArchivedSessionQuery, BackgroundTaskOutput, BackgroundTasksSnapshot,
    ExtensionChange, ExtensionInventory, ExternalSessions, HistoryFileChange, HistoryItem,
    HistoryItemCollection, HistoryPage, HistoryQuestionAnswer, HistoryQuestionSelection,
    HistoryReadError, HistoryRequest, HistoryTextChunk, HistoryTextRef, HistoryTextWindow,
    HistoryWindow, ListWorkspaceDirectoryRequest, MarketPlugin, MarketplaceRequest,
    MessageAttachment, MessageAttachmentContent, OutputDeletionPreview, ReadWorkspaceFileRequest,
    ServerSignIn, SessionAttachmentPage, SessionControl, SessionDeletionPreview, SessionFindQuery,
    SessionFindResults, SessionSearchQuery, SessionSearchResults, SettingsSnapshot, TurnOverview,
    UsageHistory, UsageHistoryQuery, WorkspaceChangesSnapshot, WorkspaceCheckoutEntry,
    WorkspaceDirectoryPage, WorkspaceFileContent, WorkspaceFileRead, WorkspaceMentionIndex,
};
use bytebite_code_engine::Engine;
pub use bytebite_code_engine::{LocalArchiveEntry, LocalArchivePage, LocalTarget, NewSkillFile};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Clone)]
pub struct LocalWorkspace {
    engine: Engine,
}

impl LocalWorkspace {
    pub(crate) fn new(engine: Engine) -> Self {
        Self { engine }
    }

    /// An engine of its own in `folder`, for views that need one to open.
    #[cfg(feature = "test-support")]
    pub fn fixture(folder: &Path) -> Self {
        let provider = bytebite_code_codex::CodexProvider::new(folder.join("unused"));
        Self::new(Engine::new(
            folder.to_owned(),
            std::sync::Arc::new(provider),
        ))
    }

    /// The same with a saved Session that works in `folder`, for tests that
    /// read its files.
    #[cfg(feature = "test-support")]
    pub fn fixture_with_session(
        folder: &Path,
        store: &Path,
        session: &bytebite_code_contracts::SessionSummary,
    ) -> Self {
        let open = || {
            let provider = bytebite_code_codex::CodexProvider::new(folder.join("unused"));
            let provider = std::sync::Arc::new(provider);
            Engine::open(folder.to_owned(), provider, store.to_owned())
        };
        drop(open());
        // A fork that has not run yet is the one Session without a Turn.
        let mut saved = session.clone();
        saved.fork = Some(Box::new(bytebite_code_contracts::SessionFork {
            source_id: "source".into(),
            source_reference: "source".into(),
            turn_id: "source".into(),
            position: 1,
            boundary: None,
        }));
        let saved = serde_json::to_string(&saved).unwrap();
        let store_file = rusqlite::Connection::open(store.join("history.sqlite3")).unwrap();
        store_file
            .execute("INSERT INTO sessions VALUES (?1,?2)", [&session.id, &saved])
            .unwrap();
        store_file
            .execute(
                "INSERT INTO paging_positions(session_id) VALUES (?1)",
                [&session.id],
            )
            .unwrap();
        drop(store_file);
        // The first engine gives its store back a moment after it is dropped.
        let mut last = None;
        for _ in 0..50 {
            let engine = open();
            match engine.read_session_control(&session.id) {
                Ok(_) => return Self::new(engine),
                Err(error) => last = Some((error, engine.snapshot().storage.and_then(|s| s.error))),
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("the saved Session did not open: {last:?}");
    }
}

// Session activity and history
impl LocalWorkspace {
    pub(crate) fn read_history_text(
        &self,
        session_id: &str,
        text_ref: HistoryTextRef,
        start: usize,
    ) -> Result<HistoryTextChunk, HistoryReadError> {
        self.engine.read_history_text(
            session_id,
            text_ref,
            HistoryTextWindow::LivePrefix {
                byte_offset: start.to_string(),
            },
        )
    }

    pub fn read_session_control(
        &self,
        session_id: &str,
    ) -> Result<SessionControl, HistoryReadError> {
        self.engine.read_session_control(session_id)
    }

    pub fn read_session_activity(
        &self,
        session_id: &str,
    ) -> Result<SessionControl, HistoryReadError> {
        self.engine.read_session_activity(session_id)
    }

    pub fn read_session_history(
        &self,
        session_id: &str,
        window: HistoryWindow,
    ) -> Result<HistoryPage<TurnOverview>, HistoryReadError> {
        self.engine.read_session_history(session_id, window)
    }

    pub fn read_turn_items(
        &self,
        session_id: &str,
        turn_id: &str,
        collection: HistoryItemCollection,
        window: HistoryWindow,
    ) -> Result<HistoryPage<HistoryItem>, HistoryReadError> {
        self.engine
            .read_turn_items(session_id, turn_id, collection, window)
    }

    pub fn read_turn_requests(
        &self,
        session_id: &str,
        turn_id: &str,
        window: HistoryWindow,
    ) -> Result<HistoryPage<HistoryRequest>, HistoryReadError> {
        self.engine.read_turn_requests(session_id, turn_id, window)
    }

    pub fn read_request_questions(
        &self,
        session_id: &str,
        request_id: &str,
        window: HistoryWindow,
    ) -> Result<HistoryPage<HistoryQuestionAnswer>, HistoryReadError> {
        self.engine
            .read_request_questions(session_id, request_id, window)
    }

    pub fn read_question_selections(
        &self,
        session_id: &str,
        request_id: &str,
        question_id: &str,
        window: HistoryWindow,
    ) -> Result<HistoryPage<HistoryQuestionSelection>, HistoryReadError> {
        self.engine
            .read_question_selections(session_id, request_id, question_id, window)
    }

    pub fn read_item_changes(
        &self,
        session_id: &str,
        item_id: &str,
        window: HistoryWindow,
    ) -> Result<HistoryPage<HistoryFileChange>, HistoryReadError> {
        self.engine.read_item_changes(session_id, item_id, window)
    }

    pub fn read_session_subagent_list(
        &self,
        session_id: &str,
        window: HistoryWindow,
    ) -> Result<HistoryPage<HistoryItem>, HistoryReadError> {
        self.engine.read_session_subagent_list(session_id, window)
    }

    pub fn read_session_subagents(
        &self,
        session_id: &str,
        window: HistoryWindow,
    ) -> Result<HistoryPage<HistoryItem>, HistoryReadError> {
        self.engine.read_session_subagents(session_id, window)
    }

    pub fn read_subagent_activity(
        &self,
        session_id: &str,
        child_item_id: &str,
        window: HistoryWindow,
    ) -> Result<HistoryPage<HistoryItem>, HistoryReadError> {
        self.engine
            .read_subagent_activity(session_id, child_item_id, window)
    }
}

// Background tasks
impl LocalWorkspace {
    pub fn read_background_tasks(
        &self,
        session_id: &str,
    ) -> Result<BackgroundTasksSnapshot, HistoryReadError> {
        self.engine.read_background_tasks(session_id)
    }

    pub fn read_background_tasks_for_item(
        &self,
        session_id: &str,
        item_id: &str,
    ) -> Result<BackgroundTasksSnapshot, HistoryReadError> {
        self.engine
            .read_background_tasks_for_item(session_id, item_id)
    }

    pub fn read_background_tasks_for_task(
        &self,
        session_id: &str,
        task_id: &str,
    ) -> Result<BackgroundTasksSnapshot, HistoryReadError> {
        self.engine
            .read_background_tasks_for_task(session_id, task_id)
    }

    pub fn read_background_task_output(
        &self,
        session_id: &str,
        task_id: &str,
    ) -> Result<BackgroundTaskOutput, HistoryReadError> {
        self.engine.read_background_task_output(session_id, task_id)
    }

    /// The output unless it still has the revision in `seen`.
    pub fn read_background_task_output_after(
        &self,
        session_id: &str,
        task_id: &str,
        seen: Option<&str>,
    ) -> Result<Option<BackgroundTaskOutput>, HistoryReadError> {
        self.engine
            .read_background_task_output_after(session_id, task_id, seen)
    }
}

// Search, archive and deletion previews
impl LocalWorkspace {
    pub fn search_session_titles(
        &self,
        input: SessionSearchQuery,
    ) -> Result<SessionSearchResults, String> {
        self.engine.search_session_titles(input)
    }

    pub fn search_sessions_until_cancelled(
        &self,
        input: SessionSearchQuery,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<SessionSearchResults, String> {
        self.engine
            .search_sessions_until_cancelled(input, cancelled)
    }

    pub fn find_in_session_until_cancelled(
        &self,
        input: SessionFindQuery,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<SessionFindResults, String> {
        self.engine
            .find_in_session_until_cancelled(input, cancelled)
    }

    pub(crate) fn find_page(
        &self,
        session: &str,
        item: &str,
        text: &HistoryTextRef,
        query: &str,
        occurrence: u32,
        size: usize,
    ) -> Result<Option<(usize, std::ops::Range<usize>)>, String> {
        self.engine
            .find_page(session, item, text, query, occurrence, size)
    }

    pub fn read_archived_sessions(
        &self,
        query: ArchivedSessionQuery,
    ) -> Result<ArchivedSessionPage, String> {
        self.engine.read_archived_sessions(query)
    }

    pub fn read_local_archived_sessions(
        &self,
        query: ArchivedSessionQuery,
    ) -> Result<LocalArchivePage, String> {
        self.engine.read_local_archived_sessions(query)
    }

    pub fn preview_session_deletion(
        &self,
        session_id: String,
    ) -> Result<SessionDeletionPreview, String> {
        self.engine.preview_session_deletion(session_id)
    }

    pub fn preview_output_deletion(&self, days: u32) -> Result<OutputDeletionPreview, String> {
        self.engine.preview_output_deletion(days)
    }
}

// Files, changes and previews
impl LocalWorkspace {
    pub const WORKSPACE_CHANGES_LIMIT: Duration = Engine::WORKSPACE_CHANGES_LIMIT;
    pub const WORKSPACE_CHANGES_TIMED_OUT: &str = Engine::WORKSPACE_CHANGES_TIMED_OUT;

    pub fn read_session_checkouts(&self) -> Result<Vec<WorkspaceCheckoutEntry>, String> {
        self.engine.read_session_checkouts()
    }

    pub fn read_workspace_changes_until(
        &self,
        session_id: &str,
        deadline: Instant,
        counts_only: bool,
    ) -> Result<WorkspaceChangesSnapshot, String> {
        self.engine
            .read_workspace_changes_until(session_id, deadline, counts_only)
    }

    /// Each uncommitted path once. See `Engine::read_uncommitted_changes_until`.
    pub fn read_uncommitted_changes_until(
        &self,
        session_id: &str,
        path: Option<&str>,
        deadline: Instant,
    ) -> Result<(WorkspaceChangesSnapshot, std::collections::HashSet<String>), String> {
        self.engine
            .read_uncommitted_changes_until(session_id, path, deadline)
    }

    pub async fn read_workspace_directory(
        &self,
        request: ListWorkspaceDirectoryRequest,
    ) -> WorkspaceDirectoryPage {
        self.engine.read_workspace_directory(request).await
    }

    pub async fn read_workspace_file(
        &self,
        request: ReadWorkspaceFileRequest,
    ) -> WorkspaceFileRead {
        self.engine.read_workspace_file(request).await
    }

    pub async fn read_workspace_file_complete(
        &self,
        session_id: String,
        path: String,
    ) -> Result<String, WorkspaceFileContent> {
        self.engine
            .read_workspace_file_complete(session_id, path)
            .await
    }

    pub async fn read_workspace_file_range(
        &self,
        session_id: String,
        path: String,
        start: u64,
        limit: usize,
        revision: Option<String>,
    ) -> Result<(Vec<u8>, u64), WorkspaceFileContent> {
        self.engine
            .read_workspace_file_range(session_id, path, start, limit, revision)
            .await
    }

    pub async fn read_workspace_mentions(
        &self,
        session_id: Option<String>,
        workspace: String,
    ) -> Option<WorkspaceMentionIndex> {
        self.engine
            .read_workspace_mentions(session_id, workspace)
            .await
    }

    pub fn set_page_previews(&self, enabled: bool) -> Result<(), String> {
        self.engine.set_page_previews(enabled)
    }
}

// Attachment intake and display
impl LocalWorkspace {
    pub fn session_attachments(
        &self,
        session_id: &str,
        offset: u32,
    ) -> Result<SessionAttachmentPage, String> {
        self.engine.session_attachments(session_id, offset)
    }

    pub fn draft_attachment_metadata(
        &self,
        session: Option<&str>,
        id: &str,
    ) -> Result<MessageAttachment, String> {
        self.engine.draft_attachment_metadata(session, id)
    }

    pub fn read_draft_attachment(
        &self,
        draft_session_id: Option<&str>,
        attachment_id: &str,
    ) -> Result<MessageAttachmentContent, String> {
        self.engine
            .read_draft_attachment(draft_session_id, attachment_id)
    }

    pub fn read_message_attachment(
        &self,
        session_id: &str,
        item_id: &str,
        attachment_id: &str,
    ) -> Result<MessageAttachmentContent, String> {
        self.engine
            .read_message_attachment(session_id, item_id, attachment_id)
    }

    pub fn read_queued_attachment(
        &self,
        session_id: &str,
        queued_message_id: &str,
        attachment_id: &str,
    ) -> Result<MessageAttachmentContent, String> {
        self.engine
            .read_queued_attachment(session_id, queued_message_id, attachment_id)
    }
}

// External sessions
impl LocalWorkspace {
    pub fn preview_external_sessions(
        &self,
        project_id: &str,
        instance: &str,
    ) -> Result<ExternalSessions, String> {
        self.engine.preview_external_sessions(project_id, instance)
    }

    pub fn import_external_session_until_cancelled(
        &self,
        project_id: &str,
        instance: &str,
        revision: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<String, String> {
        self.engine
            .import_external_session_until_cancelled(project_id, instance, revision, cancelled)
    }

    pub fn refresh_external_session_until_cancelled(
        &self,
        id: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<u32, String> {
        self.engine
            .refresh_external_session_until_cancelled(id, cancelled)
    }
}

// Providers and extensions
impl LocalWorkspace {
    pub async fn check_provider_updates_on_focus(&self) {
        self.engine.check_provider_updates_on_focus().await
    }

    pub fn read_command_catalog(
        &self,
        instance: String,
        workspace: String,
        force: bool,
    ) -> Result<(), String> {
        self.engine.read_command_catalog(instance, workspace, force)
    }

    pub fn extension_inventory(&self) -> Result<ExtensionInventory, String> {
        self.engine.extension_inventory()
    }

    pub async fn plugin_marketplace(
        &self,
        request: MarketplaceRequest,
    ) -> Result<Vec<MarketPlugin>, String> {
        self.engine.plugin_marketplace(request).await
    }

    pub async fn apply_extension(&self, change: ExtensionChange) -> Result<(), String> {
        self.engine.apply_extension(change).await
    }

    pub fn change_skill_access(
        &self,
        changes: Vec<ExtensionChange>,
        guards: Vec<(String, String)>,
    ) -> Result<Option<String>, String> {
        self.engine.change_skill_access(changes, guards)
    }

    pub fn add_skill_folder(&self, folder: &Path) -> Result<String, String> {
        self.engine.add_skill_folder(folder)
    }

    pub fn add_skill_files(&self, name: &str, files: &[NewSkillFile]) -> Result<String, String> {
        self.engine.add_skill_files(name, files)
    }

    pub async fn sign_in_to_server(
        &self,
        request: ServerSignIn,
        revision: String,
    ) -> Result<(), String> {
        self.engine
            .sign_in_to_reviewed_server(request, revision)
            .await
    }

    pub fn resolve_extension_proposal(
        &self,
        session_id: &str,
        proposal_id: &str,
        accepted: bool,
    ) -> Result<(), String> {
        self.engine
            .resolve_extension_proposal(session_id, proposal_id, accepted)
    }
}

// Preferences and lifetime
impl LocalWorkspace {
    pub fn read_settings(&self) -> Result<SettingsSnapshot, String> {
        self.engine.read_settings()
    }

    pub fn read_usage_history(&self, query: UsageHistoryQuery) -> Result<UsageHistory, String> {
        self.engine.read_usage_history(query)
    }

    pub fn provider_log_directory(&self) -> Result<PathBuf, String> {
        self.engine.provider_log_directory()
    }

    pub fn has_live_work(&self) -> bool {
        self.engine.has_live_work()
    }
}

#[cfg(feature = "driver")]
impl LocalWorkspace {
    /// Another local window replaces the wait while the first holds Cancel.
    pub fn replace_archive_wait(&self, session: &str) -> Result<u32, String> {
        use bytebite_code_contracts::{ArchiveDelegatedTasks, ArchiveWaitState, Command};
        let read = || self.read_session_control(session).map_err(|e| e.message);
        let original = read()?;
        if original.summary.running_delegated_tasks != Some(2)
            || !original
                .summary
                .archive_wait
                .as_ref()
                .is_some_and(|w| w.state == ArchiveWaitState::Waiting)
        {
            return Err("Expected a waiting parent with two tasks".into());
        }
        for command in [
            Command::CancelArchiveWait {
                session_id: session.to_owned(),
                command_id: uuid::Uuid::new_v4().to_string(),
            },
            Command::ArchiveWithDelegatedTasks {
                session_id: session.to_owned(),
                command_id: uuid::Uuid::new_v4().to_string(),
                tasks: ArchiveDelegatedTasks::AfterTheyEnd,
            },
        ] {
            let receipt = self.engine.dispatch(command);
            if !receipt.accepted {
                return Err(format!(
                    "Could not replace the archive wait: {:?}",
                    receipt.error
                ));
            }
        }
        let current = read()?;
        if current.sequence <= original.sequence
            || current.summary.archive_wait != original.summary.archive_wait
        {
            return Err("The wait no longer names the same Turn".into());
        }
        Ok(current.sequence)
    }

    /// A second local writer in the driver's isolated profile. Keep the worktree.
    pub async fn delete_during_gap(&self, session: String) -> Result<(), String> {
        let receipt = self
            .engine
            .dispatch_delete(uuid::Uuid::new_v4().to_string(), session.clone(), false)
            .await;
        if !receipt.accepted || receipt.session_id.as_ref() != Some(&session) {
            return Err(format!("competing deletion failed: {:?}", receipt.error));
        }
        Ok(())
    }

    /// A competing writer in this launch's disposable profile. Both changes
    /// still pass normal admission. This cannot submit a message.
    pub fn rearchive_only_session(&self) -> Result<(), String> {
        use bytebite_code_contracts::Command;
        let page = self
            .read_archived_sessions(ArchivedSessionQuery {
                cursor: None,
                limit: Some(2),
            })
            .map_err(|e| format!("{e:?}"))?;
        let [entry] = page.sessions.as_slice() else {
            return Err("expected one archived session".into());
        };
        for command in [
            Command::RestoreSession {
                command_id: uuid::Uuid::new_v4().to_string(),
                session_id: entry.session_id.clone(),
            },
            Command::ArchiveSession {
                command_id: uuid::Uuid::new_v4().to_string(),
                session_id: entry.session_id.clone(),
            },
        ] {
            let receipt = self.engine.dispatch(command);
            if !receipt.accepted || receipt.session_id.as_ref() != Some(&entry.session_id) {
                return Err(format!(
                    "competing archive transition failed: {:?}",
                    receipt.error
                ));
            }
        }
        Ok(())
    }
}
