//! Whether a shown file is still the one that was read. The engine compares
//! the revision without reading the body.
use bytebite_code_contracts::WorkspaceFileContent as Content;
use bytebite_code_native_client::workspace_access::LocalWorkspace;
use gpui::BackgroundExecutor;
use std::time::Duration;

const RETRY_AFTER: Duration = Duration::from_secs(3);

/// Ask once more when the first answer says nothing about the file. The
/// trigger that asked may be the only one that follows a write.
pub(crate) async fn check(
    engine: &LocalWorkspace,
    session: String,
    path: String,
    revision: String,
    executor: &BackgroundExecutor,
) -> Result<(), Content> {
    let ask = || {
        engine.read_workspace_file_range(
            session.clone(),
            path.clone(),
            0,
            0,
            Some(revision.clone()),
        )
    };
    let mut answer = ask().await;
    if answer.as_ref().is_err_and(inconclusive) {
        executor.timer(RETRY_AFTER).await;
        answer = ask().await;
    }
    answer.map(|_| ())
}

/// A slow or failing disk, and a checkout claimed by a branch switch or a
/// removal, refuse reads of an unchanged file too.
pub(crate) fn inconclusive(answer: &Content) -> bool {
    matches!(
        answer,
        Content::TimedOut | Content::IoError | Content::WorkspaceUnavailable
    )
}
