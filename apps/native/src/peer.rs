//! A separate remote workspace. Only the palette and the account transport
//! cross the desktop boundary. No LocalWorkspace, local tabs or file handlers here.
mod actions;
mod activity;
pub use activity::{
    ActivityComputer, ActivityInventory, ActivityLease, ActivitySource, ArchiveComputer,
    ArchiveUpdate, ProjectStart, ProjectStarts, ReadTransfer,
};
mod attachments;
pub use attachments::WindowBudget;
mod delivery;
mod destination;
mod details;
pub use destination::Destination;
mod files;
mod forks;
mod history;
mod import;
mod launch;
mod lifecycle;
mod local_work;
mod locate;
mod models;
use models::NextSelection;
mod queue;
mod read_receipt;
mod render;
mod requests;
mod retention;
mod search;
mod siblings;
mod stream;

use crate::{
    remote::{DraftKey, Peer, Remote, SessionView},
    theme::Palette,
};
use bytebite_code_contracts::{
    HistoryItem, HistoryItemCollection, HistoryPage, HistoryTextChunk, HistoryTextValue,
    HistoryTextWindow, HistoryWindow, RemoteAgentCall as Call, RemoteAgentReply as Reply,
    RemoteScope as Scope, Snapshot, TurnOverview, TurnStatus,
};
use gpui::{prelude::*, *};
use gpui_component::{
    Disableable, Selectable, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
};
pub use retention::{Parked, Retained, Switch};
use std::time::Duration;
use uuid::Uuid;

use crate::remote::owned_read;

// Emitted once per click, never stored.
#[allow(clippy::large_enum_variant)]
pub enum PeerEvent {
    Edited,
    Archived(crate::remote::archive::ArchiveCandidate),
    Close,
    Settings,
}

#[cfg(feature = "driver")]
pub struct ArchiveProbe(pub fn(&str, &App) -> Option<gpui::AnyElement>);
#[cfg(feature = "driver")]
impl gpui::Global for ArchiveProbe {}

#[cfg(feature = "driver")]
pub struct DriverComposer<'a> {
    pub focus: FocusHandle,
    pub session: &'a str,
    pub source_unread: bool,
    pub project_template: Option<String>,
    pub text: &'a str,
    pub files: &'a [crate::remote::attachments::Attachment],
}

pub struct PeerView {
    remote: Remote,
    files: Option<Entity<files::Files>>,
    paused_files: Option<files::Paused>,
    upload_unconfirmed: bool,
    terminal: Option<Entity<crate::terminal::Terminal>>,
    peer: Peer,
    label: String,
    palette: Palette,
    // Namespace markdown caches, input and scroll state separately per visit.
    visit: String,
    snapshot: Option<Snapshot>,
    reads: crate::activity::state::ReadTimes,
    incoming_reads: Option<ReadTransfer>,
    selected: Option<String>,
    reconnect_epoch: Option<String>,
    retry_count: usize,
    archived: bool,
    session: Option<SessionView>,
    receipt: read_receipt::Receipt,
    page: Option<HistoryPage<TurnOverview>>,
    items: Option<history::Activity>,
    timeline_scroll: Option<ScrollHandle>,
    text_return: Option<ScrollHandle>,
    search: Option<search::Search>,
    details: bool,
    jump: Option<crate::remote::SearchHit>,
    chunk: Option<HistoryTextChunk>,
    highlight: Option<std::ops::Range<usize>>,
    locating: bool,
    composer: Option<actions::Composer>,
    import: Option<import::Import>,
    upload: Option<attachments::Upload>,
    retained: retention::Retained,
    sibling: Option<siblings::Sibling>,
    attachment_budget: WindowBudget,
    deliveries: Option<delivery::Deliveries>,
    local_work: local_work::Review,
    management: Option<lifecycle::Menu>,
    fork_recovery: Option<forks::Recovery>,
    uncertain_change: Option<lifecycle::Request>,
    stopping: Option<Task<()>>,
    stop_notice: Option<&'static str>,
    edit: Option<queue::Edit>,
    request_id: Option<String>,
    questions: std::collections::HashMap<String, requests::Form>,
    starting: bool,
    project_start: Option<ProjectStart>,
    notice: Option<String>,
    disconnected: bool,
    sending: bool,
    scroll: ScrollHandle,
    window_visible: bool,
    reader_paused: bool,
    lease: Option<Task<()>>,
    watch: Option<Task<()>>,
    loading: Option<Task<()>>,
    reading: Option<Task<()>>,
    /// Changes that arrived while a read or an action held the reader.
    due: Option<stream::Change>,
}

impl EventEmitter<PeerEvent> for PeerView {}

impl PeerView {
    pub fn new(
        remote: Remote,
        peer: Peer,
        label: String,
        p: Palette,
        retained: Retained,
        attachment_budget: WindowBudget,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self {
            files: None,
            paused_files: None,
            upload_unconfirmed: false,
            terminal: None,
            remote,
            peer,
            label,
            palette: p,
            visit: Uuid::new_v4().to_string(),
            snapshot: None,
            reads: Default::default(),
            incoming_reads: None,
            selected: None,
            reconnect_epoch: retained.key().map(|k| k.epoch.clone()),
            retry_count: 0,
            archived: false,
            session: None,
            receipt: Default::default(),
            page: None,
            items: None,
            timeline_scroll: None,
            text_return: None,
            search: None,
            details: false,
            jump: None,
            chunk: None,
            highlight: None,
            locating: false,
            composer: None,
            import: None,
            upload: None,
            retained,
            sibling: None,
            attachment_budget,
            deliveries: None,
            local_work: Default::default(),
            management: None,
            fork_recovery: None,
            uncertain_change: None,
            stopping: None,
            stop_notice: None,
            edit: None,
            request_id: None,
            questions: Default::default(),
            starting: false,
            project_start: None,
            notice: None,
            disconnected: false,
            sending: false,
            scroll: ScrollHandle::new(),
            window_visible: true,
            reader_paused: false,
            lease: None,
            watch: None,
            loading: None,
            reading: None,
            due: None,
        };
        view.connect(cx);
        view
    }

    fn close_terminal(&mut self, cx: &mut Context<Self>) {
        if let Some(view) = self.terminal.take() {
            view.update(cx, |v, cx| v.hide(cx));
            cx.notify();
        }
    }

    pub fn upload_at_risk(&self, cx: &App) -> bool {
        self.upload_unconfirmed || self.upload_in_progress(cx)
    }

    #[cfg(feature = "driver")]
    pub fn driver_composer(&self, cx: &App) -> Option<DriverComposer<'_>> {
        let c = self.composer.as_ref()?;
        let view = self.session.as_ref()?;
        let project_template = if self.starting {
            let start = self.project_start.as_ref()?;
            if !start.accepts(view)
                || !start.listed(self.snapshot.as_ref()?)
                || c.loading_profiles.is_some()
                || (!c.draft.text.is_empty()
                    && c.draft.template_revision.as_ref() != Some(&view.revision))
            {
                return None;
            }
            use sha2::{Digest, Sha256};
            let template = serde_json::json!([
                start.epoch,
                start.project,
                view.revision,
                view.template.as_deref()?
            ]);
            Some(format!(
                "{:x}",
                Sha256::digest(template.to_string().as_bytes())
            ))
        } else {
            None
        };
        (self.can_act()
            && self.peer.manage()
            && self.draft_key().as_ref() == Some(&c.key)
            && c.picking.is_none()
            && c.unsaved.is_none()
            && c.draft.pending.is_none()
            && c.input.read(cx).value().as_ref() == c.draft.text.as_str())
        .then(|| DriverComposer {
            focus: c.input.focus_handle(cx),
            session: &c.key.session,
            source_unread: view.control.summary.unread,
            project_template,
            text: &c.draft.text,
            files: &c.attachments,
        })
    }

    #[cfg(feature = "driver")]
    pub fn driver_search_hit(&self) -> Option<(&str, &str)> {
        let view = &self.session.as_ref()?.control;
        let chunk = self.chunk.as_ref()?;
        let matched = chunk.text.get(self.highlight.clone()?)?;
        (!matched.is_empty()
            && !self.archived
            && !self.disconnected
            && self.remote.readable(&self.peer)
            && view.summary.archive.is_none()
            && self.selected.as_ref() == Some(&view.session_id)
            && chunk.session_id == view.session_id
            && chunk.epoch == view.epoch)
            .then_some((&view.session_id, matched))
    }

    #[cfg(feature = "driver")]
    pub fn driver_archived_page(&self) -> Option<(&str, usize)> {
        let view = &self.session.as_ref()?.control;
        let page = self.page.as_ref()?;
        (self.archived
            && view.summary.archive.is_some()
            && !self.disconnected
            && self.selected.as_ref() == Some(&page.session_id)
            && view.session_id == page.session_id
            && view.epoch == page.epoch)
            .then_some((&page.session_id, page.entries.len()))
    }

    pub fn can_close(&self, cx: &App) -> bool {
        self.can_hide()
            && !self.upload_in_progress(cx)
            && self.composer.as_ref().is_none_or(|c| c.picking.is_none())
    }

    pub fn can_hide(&self) -> bool {
        !self.sending && self.stopping.is_none() && !self.import_busy()
    }

    fn toggle_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.project_start.is_some() {
            return;
        }
        if self.terminal.is_some() {
            self.close_terminal(cx);
            return;
        }
        if self.upload_in_progress(cx) {
            return;
        }
        self.close_files(cx);
        let Some(session) = self.session.as_ref().map(|s| &s.control.session_id) else {
            return;
        };
        if self.disconnected
            || self.archived
            || self.selected.as_ref() != Some(session)
            || !self.peer.permits(Scope::Terminal)
        {
            return;
        }
        let terminal = cx.new(|cx| {
            crate::terminal::Terminal::new(
                self.remote.clone(),
                self.peer.clone(),
                self.label.clone(),
                self.palette,
                cx,
            )
        });
        cx.subscribe(
            &terminal,
            |this, _, _: &crate::terminal::TerminalEvent, cx| this.close_terminal(cx),
        )
        .detach();
        terminal.update(cx, |view, cx| {
            view.sync(Some(session), true, self.palette, window, cx)
        });
        self.terminal = Some(terminal);
        cx.notify();
    }

    fn clear_reader(&mut self, cx: &mut Context<Self>) {
        if self.import_busy() {
            self.sending = false;
        }
        self.import = None;
        self.close_terminal(cx);
        self.close_files(cx);
        self.reading = None;
        self.park_edit(cx);
        self.park_questions(cx);
        self.receipt = Default::default();
        self.session = None;
        self.page = None;
        self.scroll = ScrollHandle::new();
        self.items = None;
        self.timeline_scroll = None;
        self.text_return = None;
        self.jump = None;
        self.chunk = None;
        self.highlight = None;
        self.locating = false;
        if let Some(upload) = self.upload.take() {
            upload.cancel();
        }
        self.park_composer();
        // Stop owns its original target and may outlive a transient reader reset.
        self.deliveries = None;
        self.local_work.close();
        self.management = None;
        self.fork_recovery = None;
        self.edit = None;
        self.request_id = None;
        self.starting = false;
        self.project_start = None;
    }

    fn select(&mut self, id: String, cx: &mut Context<Self>) -> bool {
        if !self.can_close(cx) || self.disconnected {
            return false;
        }
        if !self.snapshot.as_ref().is_some_and(|s| {
            s.sessions
                .iter()
                .any(|row| row.id == id && row.archive.is_none())
        }) {
            return false;
        }
        if !self.claim_session(&id, cx) {
            return false;
        }
        let resume_start =
            self.starting && self.project_start.is_none() && self.selected.as_ref() == Some(&id);
        self.clear_reader(cx);
        self.notice = None;
        self.stop_notice = None;
        self.archived = false;
        self.starting = resume_start;
        self.selected = Some(id);
        self.reload(None, cx);
        true
    }

    /// Older pages and a newly arrived control can briefly describe
    /// different turns. Only the matching timeline exposes live controls.
    fn live_history(&self) -> bool {
        let (Some(view), Some(page)) = (&self.session, &self.page) else {
            return false;
        };
        let control = &view.control;
        !self.archived
            && self.chunk.is_none()
            && self.items.is_none()
            && !page.has_newer
            && page.session_id == control.session_id
            && page.epoch == control.epoch
            && page.entries.last().map(|turn| (&turn.id, turn.status))
                == control
                    .latest_turn
                    .as_ref()
                    .map(|turn| (&turn.id, turn.status))
    }

    // A Project draft reviews the host template, never the source conversation.
    // Only a mounted conversation needs its latest history page to agree.
    fn composer_ready(&self) -> bool {
        match &self.project_start {
            Some(start) => self.starting && self.session.as_ref().is_some_and(|s| start.accepts(s)),
            None => self.live_history(),
        }
    }

    fn can_act(&self) -> bool {
        self.loading.is_none() && self.can_submit()
    }

    /// Whether to accept an action that names the revision in view. The host
    /// checks that revision, so a background refresh does not have to block it.
    fn can_submit(&self) -> bool {
        self.can_hide()
            && !self.disconnected
            && self.composer_ready()
            && self.jump.is_none()
            && self.peer.permits(Scope::Read)
            && self.files.is_none()
            && self.terminal.is_none()
            && self.reading.is_none()
            && self.session.as_ref().is_some_and(|s| {
                !s.revision.is_empty()
                    && s.control.summary.archive.is_none()
                    && Some(&s.control.session_id) == self.selected.as_ref()
            })
    }
}

impl Drop for PeerView {
    fn drop(&mut self) {
        if let Some(upload) = self.upload.take() {
            upload.cancel();
        }
    }
}
