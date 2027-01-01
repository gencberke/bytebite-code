use super::*;
use bytebite_code_contracts::{SessionDeletionPreview, WorktreeDeletionPreview};

pub(super) struct Deletion {
    pub(super) path: Option<String>,
    request: Option<String>,
    preview: Option<WorktreeDeletionPreview>,
    error: Option<String>,
    remove: bool,
}

impl Deletion {
    fn new(path: Option<String>) -> Self {
        Self {
            request: path.as_ref().map(|_| id()),
            path,
            preview: None,
            error: None,
            remove: false,
        }
    }

    fn receive(
        &mut self,
        request: &str,
        session: &str,
        result: Result<SessionDeletionPreview, String>,
    ) {
        if self.request.as_deref() != Some(request) {
            return;
        }
        self.request = None;
        match result {
            Ok(preview)
                if preview.session_id == session
                    && preview
                        .worktree
                        .as_ref()
                        .is_none_or(|w| Some(&w.path) == self.path.as_ref()) =>
            {
                self.preview = preview.worktree
            }
            Ok(_) => {
                self.error = Some("The worktree changed. Reopen the menu to review it.".into())
            }
            Err(message) => self.error = Some(message),
        }
    }

    pub(super) fn removing(&self) -> bool {
        self.remove
            && self
                .preview
                .as_ref()
                .is_some_and(|w| w.shared_with.is_empty())
    }

    pub(super) fn view(&self, p: Palette, cx: &Cx) -> Div {
        let mut content=column().gap_2().child("This session, its subagent sessions and their history will be permanently deleted from ByteBite Code. The provider conversation will remain.");
        if self.request.is_some() {
            return content.child(caption("Reading the worktree…", p));
        }
        if let Some(message) = &self.error {
            return content.child(
                caption(
                    format!("Could not verify the worktree. Its files will stay. {message}"),
                    p,
                )
                .text_color(p.warning),
            );
        }
        let Some(w) = &self.preview else {
            return content.child(caption("Workspace files will remain.", p));
        };
        content = content.child(caption(w.path.clone(), p));
        if !w.shared_with.is_empty() {
            return content.child(caption(
                format!(
                    "This worktree stays because it is shared with {}.",
                    w.shared_with.join(", ")
                ),
                p,
            ));
        }
        let removing = self.removing();
        content = content.child(
            action(
                "remove-worktree",
                if removing {
                    "Keep the worktree"
                } else {
                    "Also remove the worktree"
                },
                p,
                cx,
                |this, _, cx| {
                    if let Some(Edit {
                        action: SessionAction::Delete(d),
                        ..
                    }) = &mut this.sidebar_state.session_edit
                    {
                        d.remove = !d.remove;
                        cx.notify();
                    }
                },
            )
            .child(
                row()
                    .size(px(16.))
                    .flex_none()
                    .justify_center()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(if removing { p.accent } else { p.border })
                    .when(removing, |tick| {
                        tick.bg(p.accent).child(mark("check", 14., p.accent_text))
                    }),
            )
            .child("Also remove the worktree"),
        );
        if w.locked {
            content = content.child(caption(
                "Git has locked this worktree. Removal may be refused.",
                p,
            ));
        }
        if w.missing {
            content = content.child(caption(
                "The folder is gone. Removal clears Git’s record.",
                p,
            ));
        }
        if removing {
            content = content.child(caption(
                w.branch.as_ref().map_or_else(
                    || "Its branch stays.".into(),
                    |b| format!("The branch {b} stays."),
                ),
                p,
            ));
            if let Some(reason) = &w.unreadable {
                content = content.child(
                    caption(
                        format!("Could not count changes. Local files may be lost. {reason}"),
                        p,
                    )
                    .text_color(p.warning),
                );
            } else if w.changed > 0 || w.untracked > 0 {
                content = content.child(
                    caption(
                        format!(
                            "Removing the worktree will discard {} changed and {} untracked files.",
                            w.changed, w.untracked
                        ),
                        p,
                    )
                    .text_color(p.warning),
                );
            }
        }
        content
    }
}

impl Sidebar {
    pub(super) fn begin_deletion(&mut self, session: &str, window: &mut Window, cx: &mut Cx) {
        let Some(s) = self.services.model.read(cx).session(session) else {
            return;
        };
        let deletion = Deletion::new(s.worktree.as_ref().map(|w| w.path.clone()));
        let request = deletion.request.clone();
        self.focus.focus(window, cx);
        self.begin_session_action(session, SessionAction::Delete(deletion), cx);
        let Some(request) = request else {
            return;
        };
        let engine = self.host.workspace.clone();
        let session = session.to_owned();
        let job = tokio::task::spawn_blocking(move || engine.preview_session_deletion(session));
        cx.spawn_in(window, async move |this, cx| {
            let result = job
                .await
                .unwrap_or_else(|_| Err("Could not read the worktree.".into()));
            let _ = this.update_in(cx, |this, _, cx| {
                if let Some(Edit {
                    session,
                    action: SessionAction::Delete(d),
                    ..
                }) = &mut this.sidebar_state.session_edit
                {
                    d.receive(&request, session, result);
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{Deletion, SessionDeletionPreview, WorktreeDeletionPreview};
    #[test]
    fn removal_requires_a_matching_unshared_preview_and_explicit_opt_in() {
        let preview = |shared_with| {
            Ok(SessionDeletionPreview {
                session_id: "s".into(),
                worktree: Some(WorktreeDeletionPreview {
                    path: "/tree".into(),
                    name: "tree".into(),
                    branch: None,
                    shared_with,
                    changed: 1,
                    untracked: 2,
                    locked: false,
                    missing: false,
                    unreadable: None,
                }),
            })
        };
        let mut deletion = Deletion::new(Some("/tree".into()));
        let token = deletion.request.clone().unwrap();
        deletion.receive("previous", "s", preview(vec![]));
        assert!(deletion.preview.is_none());
        deletion.receive(&token, "s", preview(vec![]));
        assert!(!deletion.removing());
        deletion.remove = true;
        assert!(deletion.removing());
        for (session, shared) in [("other", vec![]), ("s", vec!["Other session".into()])] {
            let mut deletion = Deletion::new(Some("/tree".into()));
            let token = deletion.request.clone().unwrap();
            deletion.receive(&token, session, preview(shared));
            deletion.remove = true;
            assert!(!deletion.removing());
        }
    }
}
