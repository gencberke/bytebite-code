//! File links stay attached to their originating session. Only an explicit
//! click in a local pane may invoke the editor selected in Settings.
use super::*;
use crate::links::FileReference;
use bytebite_code_contracts::EditorOpenRequest;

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
            self.inspector
                .update(cx, |panel, cx| panel.open_file_at(reference, window, cx));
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
        let task = tokio::spawn(self.host.open_editor(request));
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
