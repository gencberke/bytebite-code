//! Active relatives come from the current snapshot. An absent child may
//! have been archived or deleted, so resolve it only on an explicit click.
use super::*;
use bytebite_code_contracts::{ArchivedSession, ForkMarker};

/// The faint line that names a fork in the Session it came from.
fn fork_line(text: impl Into<SharedString>, p: Palette) -> Div {
    let text = div().truncate().child(text.into());
    notices::plain(Some(mark("branch-alt", 16., p.muted)), text, p)
}

fn local(row: &SessionSummary) -> bool {
    !row.id.trim().is_empty()
        && !row.provider_instance.trim().is_empty()
        && !row.provider.trim().is_empty()
        && row.remote_fork.is_none()
        && row.side_chat_parent_id.is_none()
        && row.side_chat_expires_at_ms.is_none()
}

pub(super) fn child_of(source: &SessionSummary, child: &SessionSummary) -> bool {
    local(source)
        && local(child)
        && source.id != child.id
        && source.provider_instance == child.provider_instance
        && source.provider == child.provider
        && child.fork.as_ref().is_some_and(|fork| {
            fork.source_id == source.id
                && !fork.turn_id.trim().is_empty()
                && !fork.source_reference.trim().is_empty()
                && fork.boundary.as_ref().is_none_or(|b| !b.is_empty())
                && source.provider_conversation_reference.as_ref() == Some(&fork.source_reference)
        })
}

fn linked(source: &SessionSummary, marker: &ForkMarker, child: &SessionSummary) -> bool {
    child.id == marker.fork_id
        && child_of(source, child)
        // The marker follows the latest turn at creation, even for a fork
        // anchored to an earlier completed response.
        && child.fork.as_ref().is_some_and(|f| f.position <= marker.after_position)
}

fn archive_entry(row: &SessionSummary, project_name: Option<String>) -> Option<ArchivedSession> {
    let archive = row.archive.filter(|a| a.archived_at_ms.is_finite())?;
    local(row).then(|| ArchivedSession {
        session_id: row.id.clone(),
        provider_conversation_reference: row.provider_conversation_reference.clone(),
        title: row.title.clone(),
        project_id: row.project_id.clone(),
        project_name,
        workspace: row.workspace.clone(),
        archived_at_ms: archive.archived_at_ms,
        reason: archive.reason,
    })
}

impl Desktop {
    pub(super) fn open_archived_relative(
        &mut self,
        control: &bytebite_code_contracts::SessionControl,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let row = &control.summary;
        let project_name = self
            .model
            .read(cx)
            .snapshot
            .projects
            .iter()
            .find(|p| Some(&p.id) == row.project_id.as_ref())
            .map(|p| p.name.clone());
        let Some(entry) = archive_entry(row, project_name) else {
            self.notices
                .show("Could not verify this archived session.".into(), cx);
            return;
        };
        self.open_archived(
            bytebite_code_native_client::workspace_access::LocalArchiveEntry {
                details: entry,
                epoch: control.epoch.clone(),
                observed: control.sequence,
            },
            w,
            cx,
        );
    }
}
impl Conversation {
    pub(super) fn fork_marker(
        &self,

        source: &SessionSummary,
        marker: &ForkMarker,
        p: Palette,
        cx: &ViewCx,
    ) -> Div {
        let key = self.key;
        let child = self.services.model.read(cx).session(&marker.fork_id);
        if marker.fork_id.trim().is_empty()
            || marker.fork_id == source.id
            || !local(source)
            || source
                .provider_conversation_reference
                .as_ref()
                .is_none_or(|r| r.trim().is_empty())
            || child.is_some_and(|c| c.archive.is_some() || !linked(source, marker, c))
        {
            return caption("Could not verify this fork.", p);
        }
        let epoch = self.services.model.read(cx).snapshot.epoch.clone();
        if child.is_none() && self.controls.deleted_forks.contains(&marker.fork_id) {
            return fork_line("Forked to a deleted session", p);
        }
        let source_id = source.id.clone();
        let marker = marker.clone();
        let title = child.map(|c| c.title.clone());
        let lead = match &title {
            Some(title) => format!("Forked to {title}"),
            None => "Forked to another session".to_owned(),
        };

        let dest = marker.fork_id.clone();
        let open = notices::sized(
            button(
                format!("visit-fork-{key}-{dest}"),
                "Open",
                p,
                cx,
                move |_, _, cx| {
                    cx.emit(conversation::Event::VisitFork(
                        epoch.clone(),
                        source_id.clone(),
                        marker.clone(),
                    ))
                },
            ),
            20.,
            p,
        );
        fork_line(lead, p).child(open)
    }
}

impl Desktop {
    pub(in crate::desktop) fn visit_fork(
        &mut self,
        key: TabId,
        epoch: String,
        source_id: String,
        marker: ForkMarker,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let expected = marker.clone();
        let current = move |s: &Desktop, cx: &App| {
            s.model.read(cx).snapshot.epoch == epoch
                && s.visible_conversation(key, cx)
                && s.fork_source(key, cx).is_some_and(|row| {
                    row.id == source_id
                        && row
                            .fork_markers
                            .as_ref()
                            .is_some_and(|markers| markers.contains(&expected))
                })
        };
        let dest = marker.fork_id.clone();
        if !current(self, cx) || self.state(cx).covered() || !self.submissions.read(cx).online {
            return;
        }
        if let Some(child) = self.model.read(cx).session(&dest) {
            if child.archive.is_none()
                && self
                    .fork_source(key, cx)
                    .is_some_and(|row| linked(row, &marker, child))
            {
                self.open(Some(dest.clone()), true, w, cx);
            }
            return;
        }
        let current = current.clone();
        let marker = marker.clone();
        self.read_branch(dest.clone(), w, cx, move |s, control, w, cx| {
            if !current(s, cx) {
                return;
            }
            if s.fork_source(key, cx)
                .is_some_and(|row| linked(row, &marker, &control.summary))
            {
                s.open_archived_relative(&control, w, cx);
            } else {
                s.notices.show("Could not verify this fork.".into(), cx);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{ForkMarker, SessionSummary, archive_entry, linked};
    use bytebite_code_contracts::{ArchiveReason, SessionArchive, SessionFork};
    use serde_json::json;

    #[test]
    fn archived_fork_requires_the_original_source_and_matching_marker() {
        let source: SessionSummary = serde_json::from_value(json!({
            "id":"source","title":"Original","workspace":"/test","provider":"test","providerInstance":"instance",
            "providerConversationReference":"native",
            "createdAtMs":0,"lastActivityAtMs":0,"latestTurnStatus":"completed",
            "latestModelSelection":{"provider":"test","model":"test"},"pendingRequests":0
        })).unwrap();
        let marker = ForkMarker {
            fork_id: "child".into(),
            after_position: 5,
        };
        let mut child = source.clone();
        child.id = marker.fork_id.clone();
        child.provider_conversation_reference = None;
        child.fork = Some(Box::new(SessionFork {
            source_id: source.id.clone(),
            source_reference: "native".into(),
            turn_id: "reply".into(),
            position: 2,
            boundary: Some("boundary".into()),
        }));
        assert!(linked(&source, &marker, &child));
        assert!(archive_entry(&child, None).is_none());
        child.archive = Some(SessionArchive {
            archived_at_ms: 17.,
            reason: ArchiveReason::Manual,
        });
        let entry = archive_entry(&child, None).unwrap();
        assert_eq!(entry.session_id, marker.fork_id);
        assert_eq!(entry.archived_at_ms, 17.);
        assert!(linked(&source, &marker, &child));
        child.fork.as_mut().unwrap().source_reference.clear();
        assert!(!linked(&source, &marker, &child));
        child.fork.as_mut().unwrap().source_reference = "native".into();
        child.provider_instance = "other".into();
        assert!(!linked(&source, &marker, &child));
    }
}
