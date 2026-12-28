//! File links stay attached to their originating session. Only an explicit
//! click in a local pane may invoke the editor selected in Settings.
use super::*;
use crate::links::FileReference;
use bytebite_code_contracts::{EditorOpenRequest, path_spelling};
use std::path::{Component, Path};

impl Desktop {
    pub(super) fn message_files(
        &self,
        key: TabId,
        session: &str,
        workspace: &str,
        cx: &Cx,
    ) -> Option<message::FileLinks> {
        if workspace.is_empty() {
            return None;
        }
        let weak = cx.weak_entity();
        let session = session.to_owned();
        Some(message::FileLinks {
            workspace: workspace.to_owned(),
            open: Box::new(move |reference, window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.file_link(key, &session, reference, window, cx)
                });
            }),
        })
    }

    pub(super) fn file_link(
        &mut self,
        key: TabId,
        session: &str,
        reference: FileReference,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if self.covered()
            || !self.visible_tabs().any(|tab| tab == key)
            || self.tabs.get(&key).and_then(|tab| tab.session.as_deref()) != Some(session)
        {
            return;
        }
        self.activate(key, window, cx);
        if self
            .model
            .setting("general.fileLinkTarget")
            .and_then(|v| v.as_str())
            == Some("editor")
        {
            self.open_editor(
                session,
                reference.path,
                reference.line,
                reference.column,
                cx,
            );
        } else {
            self.show_inspector = true;
            self.sync_surface(window, cx);
            self.inspector.update(cx, |panel, cx| {
                panel.open_file_at(reference.path, reference.line, reference.column, window, cx)
            });
        }
    }

    pub(super) fn open_editor(
        &mut self,
        session: &str,
        path: String,
        line: Option<u32>,
        column: Option<u32>,
        cx: &mut Cx,
    ) {
        if self.covered()
            || self
                .tabs
                .get(&self.active)
                .and_then(|tab| tab.session.as_deref())
                != Some(session)
        {
            return;
        }
        let request = EditorOpenRequest {
            session_id: session.to_owned(),
            path,
            line,
            column,
        };
        let engine = self.host.engine.clone();
        let task = tokio::spawn(async move {
            let search_path = bytebite_code_runtime::provider_path().await;
            let launch = tokio::task::spawn_blocking(move || {
                let (root, _) = engine.editor_context(&request.session_id)?;
                let path = editor_file(&root, &request.path)?;
                crate::editor::prepare(&engine, &EditorOpenRequest { path, ..request }, search_path)
            })
            .await
            .map_err(|e| e.to_string())??;
            launch.run().await
        });
        cx.spawn(async move |this, cx| {
            let result = task.await.map_err(|e| e.to_string()).and_then(|out| out);
            let message = match result {
                Ok(out) => out.notice,
                Err(error) => Some(error),
            };
            if let Some(message) = message {
                let _ = this.update(cx, |this, cx| {
                    this.notice = Some(message);
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

fn editor_file(root: &Path, relative: &str) -> Result<String, String> {
    let path = Path::new(relative);
    let unavailable = || "Choose an existing file inside this session’s workspace.".to_string();
    if !root.is_absolute()
        || path
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
        || path.iter().any(|p| p.eq_ignore_ascii_case(".git"))
        || (cfg!(windows) && relative.contains(':'))
    {
        return Err(unavailable());
    }
    let file = path_spelling::canonical(root.join(path)).map_err(|_| unavailable())?;
    if !file.is_file() || !file.starts_with(root) || file != root.join(path) {
        return Err(unavailable());
    }
    file.into_os_string()
        .into_string()
        .map_err(|_| unavailable())
}

#[cfg(test)]
mod tests {
    use super::{Path, editor_file, path_spelling};
    #[test]
    fn editor_launch_keeps_requests_inside_the_session() {
        let tmp = tempfile::tempdir().unwrap();
        let root = path_spelling::canonical(tmp.path()).unwrap();
        let path = root.join("a b.rs");
        std::fs::write(&path, b"").unwrap();
        assert_eq!(Path::new(&editor_file(&root, "a b.rs").unwrap()), path);
        assert!(editor_file(&root, path.to_str().unwrap()).is_err());
        for raw in ["../x", "a/../a b.rs", ".git/config", "missing.rs", ""] {
            assert!(editor_file(&root, raw).is_err());
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&path, root.join("link")).unwrap();
            assert!(editor_file(&root, "link").is_err());
        }
    }
}
