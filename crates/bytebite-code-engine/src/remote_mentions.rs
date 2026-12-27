//! Remote workspace mentions. The client supplies only a Session ID; the
//! host resolves the active Session's own workspace and reads it through the
//! canonical confined mentions reader.
use super::*;
use bytebite_code_contracts::WorkspaceMentionIndex;
use std::time::Duration;

const CANCELLATION_POLL: Duration = Duration::from_millis(50);

impl Engine {
    /// `session_id` is the only caller input. No directory, path or workspace
    /// spelling comes from the wire.
    pub(super) fn remote_mentions(
        &self,
        session_id: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Reply, String> {
        if session_id.is_empty() || session_id.len() > 256 {
            return Err(MISSING.into());
        }
        if cancelled() {
            return Err(STALE.into());
        }
        // remote_operation runs on the engine blocking pool. Reuse its
        // runtime and the ordinary workspace reader, including its deadline.
        let (path, _reservation) = self.reserve_remote_workspace(session_id)?;
        let workspace = path.to_str().ok_or(MISSING)?.to_owned();
        let index = tokio::runtime::Handle::current().block_on(async {
            tokio::select! {
                biased;
                _ = cancelled_wait(cancelled) => None,
                index = self.read_workspace_mentions(
                    Some(session_id.to_owned()),
                    workspace,
                ) => index,
            }
        });
        if cancelled() || self.remote_workspace(session_id)? != path {
            return Err(STALE.into());
        }
        let index = index.and_then(relative_index).ok_or(STALE)?;
        Ok(Reply::Mentions {
            index: Box::new(index),
        })
    }
}

async fn cancelled_wait(cancelled: &dyn Fn() -> bool) {
    loop {
        if cancelled() {
            return;
        }
        tokio::time::sleep(CANCELLATION_POLL).await;
    }
}

/// A final remote boundary check. The canonical walk already emits literal
/// relative names; reject anything that could name outside the workspace.
fn relative_index(index: WorkspaceMentionIndex) -> Option<WorkspaceMentionIndex> {
    let relative = |path: &str| {
        !path.is_empty()
            && !path.starts_with('/')
            && !path.contains(['\\', ':', '\0'])
            && !path.split('/').any(|part| {
                part.is_empty() || part == "." || part == ".." || part.eq_ignore_ascii_case(".git")
            })
    };
    (index.files.iter().all(|path| relative(path))
        && index.folders.iter().all(|path| relative(path)))
    .then_some(index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_mentions_reject_absolute_and_escaping_paths() {
        let valid = WorkspaceMentionIndex {
            files: vec!["src/lib.rs".into(), "README.md".into()],
            folders: vec!["src".into()],
            partial: false,
        };
        assert!(relative_index(valid.clone()).is_some());
        for path in [
            "/etc/passwd",
            "\\Windows\\win.ini",
            "C:\\Windows\\win.ini",
            "C:/Windows/win.ini",
            "../outside",
            "src/../../outside",
            "src//file",
            ".git/config",
            "src/\0file",
        ] {
            let mut index = valid.clone();
            index.files.push(path.into());
            assert!(relative_index(index).is_none(), "{path}");
        }
    }
}
