//! File links stay attached to their originating session. Only an explicit
//! click in a local pane may invoke the editor selected in Settings.
use super::conversation::ViewCx;
use super::*;
use crate::links::FileReference;
use bytebite_code_contracts::EditorOpenRequest;
use std::rc::Rc;

impl Conversation {
    pub(super) fn message_files(
        &self,
        session: &str,
        workspace: &str,
        cx: &ViewCx,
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
                    this.file_link(&session, reference, window, cx)
                });
            }),
        })
    }
}
impl Desktop {
    pub(super) fn file_link(
        &mut self,
        key: TabId,
        session: &str,
        reference: FileReference,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if self.state(cx).covered()
            || !self
                .state(cx)
                .visible_tabs(&self.tabs)
                .any(|tab| tab == key)
            || self.tab(key, cx).and_then(|tab| tab.session.as_deref()) != Some(session)
        {
            return;
        }
        self.activate(key, window, cx);
        if self
            .model
            .read(cx)
            .setting("general.fileLinkTarget")
            .and_then(|v| v.as_str())
            == Some("editor")
        {
            self.open_editor(
                session,
                reference.path,
                reference.line,
                reference.column,
                EditorOrigin::Conversation,
                cx,
            );
        } else {
            self.show_inspector = true;
            self.sync_surface(window, cx);
            self.inspector
                .update(cx, |panel, cx| panel.open_file_at(reference, window, cx));
        }
    }

    fn editor_task(
        &mut self,
        request: EditorOpenRequest,
    ) -> tokio::task::JoinHandle<Result<bytebite_code_contracts::EditorOpenResult, String>> {
        #[cfg(feature = "driver")]
        if let Some(probe) = &mut self.editor_probe {
            return tokio::spawn(probe.launch(&request));
        }
        tokio::spawn(self.host.open_editor(request))
    }

    pub(super) fn open_editor(
        &mut self,
        session: &str,
        path: String,
        line: Option<u32>,
        column: Option<u32>,
        origin: EditorOrigin,
        cx: &mut Cx,
    ) {
        let target = Rc::new(EditorOpenRequest {
            session_id: session.to_owned(),
            path,
            line,
            column,
        });
        self.launch_editor(self.state(cx).active, target, origin, cx);
    }

    pub(super) fn conversation_editor_notice(&self, key: TabId, cx: &Cx) -> Option<AnyElement> {
        let tab = self.tab(key, cx)?;
        let attempt = tab.editor_attempt.as_ref()?;
        if attempt.origin != EditorOrigin::Conversation
            || tab.session.as_ref() != Some(&attempt.target.session_id)
        {
            return None;
        }
        let desktop = cx.weak_entity();
        let retry = attempt.clone();
        Some(attempt.view(Palette::current(cx), move |window, cx| {
            let _ = desktop.update(cx, |this, cx| {
                if !this.state(cx).covered()
                    && this
                        .state(cx)
                        .visible_tabs(&this.tabs)
                        .any(|tab| tab == key)
                {
                    this.activate(key, window, cx);
                    this.retry_editor(key, &retry, cx);
                }
            });
        }))
    }

    pub(super) fn retry_editor(&mut self, key: TabId, attempt: &Rc<EditorAttempt>, cx: &mut Cx) {
        if matches!(attempt.status, EditorStatus::Failed(_)) && self.owns_attempt(key, attempt, cx)
        {
            self.launch_editor(key, attempt.target.clone(), attempt.origin, cx);
        }
    }

    fn owns_attempt(&self, key: TabId, attempt: &Rc<EditorAttempt>, cx: &App) -> bool {
        self.tab(key, cx).is_some_and(|tab| {
            tab.session.as_ref() == Some(&attempt.target.session_id)
                && tab
                    .editor_attempt
                    .as_ref()
                    .is_some_and(|current| Rc::ptr_eq(current, attempt))
        })
    }

    fn publish_attempt(&mut self, key: TabId, attempt: Rc<EditorAttempt>, cx: &mut Cx) {
        if let Some(view) = self.tabs.get(&key) {
            view.as_mut(cx).editor_attempt = Some(attempt.clone());
            if let Some(panel) = self.panel_for(key, cx) {
                panel.update(cx, |panel, cx| panel.set_editor_attempt(Some(&attempt), cx));
            }
            cx.notify();
        }
    }

    fn launch_editor(
        &mut self,
        key: TabId,
        target: Rc<EditorOpenRequest>,
        origin: EditorOrigin,
        cx: &mut Cx,
    ) {
        let Some(tab) = self.tab(key, cx) else {
            return;
        };
        if self.state(cx).covered()
            || self.state(cx).active != key
            || tab.session.as_ref() != Some(&target.session_id)
            || tab
                .editor_attempt
                .as_ref()
                .is_some_and(|a| a.target == target && matches!(a.status, EditorStatus::Opening))
        {
            return;
        }

        let pending = Rc::new(EditorAttempt {
            target: target.clone(),
            origin,
            status: EditorStatus::Opening,
        });
        self.publish_attempt(key, pending.clone(), cx);
        let request = EditorOpenRequest {
            session_id: target.session_id.clone(),
            path: target.path.clone(),
            line: target.line,
            column: target.column,
        };
        let task = self.editor_task(request);
        cx.spawn(async move |this, cx| {
            let result = task
                .await
                .map_err(|error| error.to_string())
                .and_then(|out| out);
            let _ = this.update(cx, |this, cx| {
                #[cfg(feature = "driver")]
                if let Some(probe) = &mut this.editor_probe {
                    probe.pending = false;
                }
                if !this.owns_attempt(key, &pending, cx) {
                    return;
                }
                let status = match result {
                    Ok(out) => EditorStatus::Opened(out.notice),
                    Err(error) => EditorStatus::Failed(error),
                };
                this.publish_attempt(
                    key,
                    Rc::new(EditorAttempt {
                        target,
                        origin,
                        status,
                    }),
                    cx,
                );
            });
        })
        .detach();
    }
}
