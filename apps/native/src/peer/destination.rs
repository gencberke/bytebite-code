//! A hidden tab remembers its destination, never a stream or a history page.
//! Reopening must pass the same grant and store checks as a fresh visit.
use super::*;

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Destination {
    pub epoch: Option<String>,
    pub session: Option<String>,
    pub archived: bool,
    pub starting: bool,
    pub project: Option<ProjectStart>,
}

impl PeerView {
    pub fn destination(&self) -> Destination {
        Destination {
            epoch: self
                .snapshot
                .as_ref()
                .map(|s| &s.epoch)
                .or(self.reconnect_epoch.as_ref())
                .cloned(),
            session: self.selected.clone(),
            archived: self.archived,
            starting: self.starting,
            project: self.project_start.clone(),
        }
    }

    pub fn resume(&mut self, target: Destination) {
        if let Some(project) = target.project {
            self.open_project(project);
        } else if let (Some(epoch), Some(session)) = (target.epoch, target.session) {
            self.open_listed(epoch, session, target.archived);
            self.starting =
                target.starting && self.peer.permits(Scope::Operate) && self.selected.is_some();
        }
    }

    pub fn showing(&self, peer: &Peer, epoch: &str, session: &str) -> bool {
        &self.peer == peer
            && self.selected.as_deref() == Some(session)
            && self.snapshot.as_ref().is_some_and(|s| s.epoch == epoch)
            && !self.starting
            && !self.archived
    }

    /// A seeded route alone does not establish a visit. Wait for the host
    /// to confirm a live Session from the same overview and store.
    pub fn confirmed_destination(&self) -> bool {
        !self.disconnected
            && !self.archived
            && self.session.as_ref().is_some_and(|view| {
                let control = &view.control;
                self.selected.as_ref() == Some(&control.session_id)
                    && control.summary.archive.is_none()
                    && self
                        .snapshot
                        .as_ref()
                        .is_some_and(|s| s.epoch == control.epoch)
                    && self
                        .project_start
                        .as_ref()
                        .is_none_or(|start| start.accepts(view))
            })
    }

    /// Selects the first Session of an overview that no host sent, and never
    /// dials the host.
    #[cfg(feature = "driver")]
    pub fn driver_overview(&mut self, overview: bytebite_code_contracts::Snapshot) {
        self.selected = overview.sessions.first().map(|row| row.id.clone());
        self.snapshot = Some(overview);
        self.lease = None;
    }

    pub fn can_start_here(&self) -> bool {
        self.confirmed_destination() && self.session.as_ref().is_some_and(|s| s.template.is_some())
    }

    pub fn offline_for_tab(&self) -> bool {
        self.disconnected
    }

    pub fn tab_title(&self) -> Option<&str> {
        if self.starting {
            return Some("New session");
        }
        let id = self.selected.as_ref()?;
        let summary = self
            .session
            .as_ref()
            .map(|s| &s.control.summary)
            .or_else(|| {
                self.snapshot
                    .as_ref()?
                    .sessions
                    .iter()
                    .find(|row| &row.id == id)
            })?;
        (&summary.id == id && !summary.title.is_empty()).then_some(&summary.title)
    }

    pub fn focus_composer(&self, window: &mut Window, cx: &mut App) -> bool {
        let Some(input) = self.composer.as_ref().filter(|_| self.composer_ready()) else {
            return false;
        };
        input
            .input
            .update(cx, |editor, cx| editor.focus(window, cx));
        true
    }
}
