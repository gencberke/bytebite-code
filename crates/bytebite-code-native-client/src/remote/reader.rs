//! The remote overview has the same rows as the local sidebar. It does not
//! expose local Settings, installed providers, drafts or a writable workspace.
use super::{Peer, Remote, archive::ArchivePage};
use bytebite_code_contracts::{
    HistoryItem, HistoryItemCollection, HistoryPage, HistoryTextChunk, HistoryTextRef,
    HistoryTextWindow, HistoryWindow, Project, ProviderUpdates, RemoteAgentCall as Call,
    RemoteAgentReply as Reply, RemoteClientAction, RemoteClientResult, RemoteOperation,
    RemoteResponse, RemoteTemplate, SessionControl, SessionSummary, Snapshot, TurnOverview,
};
use std::collections::HashSet;

pub(super) const OVERVIEW_WIDTH: u32 = 32;
pub(super) const CHANGED: &str = "The remote session list changed. Refresh this computer.";
pub(super) const INVALID: &str = "The remote computer returned an unexpected response.";

pub struct SessionView {
    pub control: Box<SessionControl>,
    pub activity: String,
    pub revision: String,
    pub template: Option<Box<RemoteTemplate>>,
    pub editable: Option<Vec<String>>,
    pub catalogs: super::launch::Catalogs,
}

fn belongs_to_session(turn: &TurnOverview, session: &str) -> bool {
    turn.session_id == session
        && [
            &turn.user_message,
            &turn.opening_notice,
            &turn.final_assistant_message,
        ]
        .into_iter()
        .flatten()
        .all(|item| item.session_id == session && item.turn_id == turn.id)
}

// A missing route may reconnect. A connected route which failed exact Peer
// equality (including negotiated features) must be selected again instead.
fn retry_allowed(client: &bytebite_code_contracts::RemoteClientStatus, peer: &Peer) -> bool {
    use bytebite_code_contracts::RemoteScope::*;
    if client.client_id.as_ref() != Some(&peer.client_id) || client.origin != peer.origin {
        return false;
    }
    if client
        .connections
        .iter()
        .any(|c| c.host_id == peer.host_id && (c.grant_id != peer.grant_id || c.ended))
    {
        return false;
    }
    let Some(directory) = &client.snapshot else {
        // This Peer was selected from a connected route. Temporary
        // connectivity loss retains that row, even when its lease expires.
        return !client.available
            && client
                .connections
                .iter()
                .any(|c| c.host_id == peer.host_id && c.grant_id == peer.grant_id && !c.ended);
    };
    // A socket and an active binding can outlive device presence. Treat an
    // explicitly offline host as unavailable only for the original grant.
    let host_offline = directory.devices.iter().any(|d| {
        d.role == bytebite_code_contracts::RemoteRole::Host
            && d.endpoint_id == peer.host_id
            && (!d.online || d.suspended)
    });
    directory.account_id == peer.account_id
        && directory.bindings.iter().any(|binding| {
            // Lease expiry changes presence, not ownership. The reader stays
            // offline until Status::cursor verifies the active binding and
            // negotiated features again. An active, mismatched route is final.
            (!binding.active
                || host_offline
                || !client.available
                || !client
                    .connections
                    .iter()
                    .any(|c| c.host_id == peer.host_id && c.connected))
                && binding.client_id == peer.client_id
                && binding.host_id == peer.host_id
                && binding.request_id == peer.grant_id
                && [
                    Read, Operate, Respond, FileRead, FileWrite, Terminal, Import,
                ]
                .into_iter()
                .all(|scope| peer.permits(scope) == binding.scopes.contains(&scope))
        })
}

#[derive(Debug, PartialEq, Eq)]
pub enum AccessChange {
    Features,
    Grant,
}

impl super::Status {
    pub(super) fn reader_route(&self, peer: &Peer) -> Result<Option<String>, AccessChange> {
        if let Some(cursor) = self.cursor(peer) {
            return Ok(Some(cursor));
        }
        if retry_allowed(&self.client, peer) {
            return Ok(None);
        }
        let ended = self
            .client
            .connections
            .iter()
            .any(|c| c.host_id == peer.host_id && (c.ended || c.grant_id != peer.grant_id));
        if !ended
            && self
                .devices()
                .iter()
                .filter_map(|device| device.peer.as_ref())
                .any(|current| peer.same_grant(current))
        {
            return Err(AccessChange::Features);
        }
        Err(AccessChange::Grant)
    }
}

impl Remote {
    /// Status owns dialing. No Connect action here: an explicit refusal must
    /// not be retried by the background reader.
    pub async fn reader_cursor(&self, peer: &Peer) -> Result<Option<String>, AccessChange> {
        let Ok(status) = self.reader_status().await else {
            return Ok(None);
        };
        status.reader_route(peer)
    }

    /// Validate a switch that could discard local work, even when the user
    /// chose a computer without a Session. Fetch one page, never subscribe.
    pub async fn visit_epoch(&self, peer: &Peer, label: &str) -> Result<String, String> {
        if !self
            .reader_status()
            .await?
            .devices()
            .iter()
            .any(|device| device.peer.as_ref() == Some(peer) && device.label == label)
            || !self.readable(peer)
        {
            return Err(CHANGED.into());
        }
        let Reply::Overview { epoch, .. } = self
            .agent(
                peer,
                Call::Overview {
                    archived: false,
                    offset: 0,
                },
            )
            .await?
        else {
            return Err(INVALID.into());
        };
        if epoch.is_empty() {
            return Err(INVALID.into());
        }
        Ok(epoch)
    }

    /// A list omission may just be paging. Before releasing a parked edit,
    /// check the exact registered host and store, then request only its row.
    /// Absence from active Sessions includes archives and never proves deletion.
    pub async fn inactive_session(&self, key: &super::DraftKey, label: &str) -> Option<u32> {
        if !key.peer.manage() || self.visit_epoch(&key.peer, label).await.ok()? != key.epoch {
            return None;
        }
        let Reply::SessionRows {
            epoch,
            sequence,
            sessions,
        } = self
            .agent(
                &key.peer,
                Call::SessionRows {
                    session_ids: vec![key.session.clone()],
                },
            )
            .await
            .ok()?
        else {
            return None;
        };
        if epoch != key.epoch || !sessions.is_empty() {
            return None;
        }
        self.cursor(&key.peer).await.ok()?;
        Some(sequence)
    }

    pub async fn cursor(&self, peer: &Peer) -> Result<String, String> {
        self.reader_status()
            .await?
            .cursor(peer)
            .ok_or_else(|| "This computer is offline or access has ended.".into())
    }

    async fn exchange(
        &self,
        peer: &Peer,
        operation: RemoteOperation,
    ) -> Result<RemoteResponse, String> {
        if !peer.permits(operation.scope()) {
            return Err("This connection does not have permission for this action.".into());
        }
        let action = RemoteClientAction::Exchange {
            host_id: peer.host_id.clone(),
            grant_id: peer.grant_id.clone(),
            operation,
        };
        let RemoteClientResult::Response { response } = self.client_owner()?.action(action).await?
        else {
            return Err(INVALID.into());
        };
        match response {
            RemoteResponse::Denied => Err("Access to this computer has ended.".into()),
            RemoteResponse::Incompatible => {
                Err("Update ByteBite Code on the other computer.".into())
            }
            RemoteResponse::Error { message } => Err(message),
            other => Ok(other),
        }
    }

    pub async fn file(
        &self,
        peer: &Peer,
        session: &str,
        call: bytebite_code_contracts::RemoteIoCall,
    ) -> Result<bytebite_code_contracts::RemoteIoReply, String> {
        use bytebite_code_contracts::RemoteScope;
        if session.is_empty()
            || call.session_id() != session
            || !peer.permits(RemoteScope::Read)
            || !matches!(call.scope(), RemoteScope::FileRead | RemoteScope::FileWrite)
        {
            return Err("Remote files are unavailable for this session.".into());
        }
        match self.exchange(peer, RemoteOperation::Io { call }).await? {
            RemoteResponse::Io { reply } => Ok(reply),
            _ => Err(INVALID.into()),
        }
    }

    pub async fn terminal(
        &self,
        peer: &Peer,
        call: bytebite_code_contracts::RemoteIoCall,
    ) -> Result<bytebite_code_contracts::RemoteIoReply, String> {
        if call.scope() != bytebite_code_contracts::RemoteScope::Terminal {
            return Err("Expected a terminal operation.".into());
        }
        match self.exchange(peer, RemoteOperation::Io { call }).await? {
            RemoteResponse::Io { reply } => Ok(reply),
            _ => Err(INVALID.into()),
        }
    }

    pub async fn wait(
        &self,
        peer: &Peer,
        cursor: String,
    ) -> Result<(String, Option<Vec<String>>), String> {
        match self
            .exchange(peer, RemoteOperation::Wait { cursor })
            .await?
        {
            RemoteResponse::Changed {
                cursor,
                session_ids,
            } => Ok((cursor, session_ids)),
            _ => Err(INVALID.into()),
        }
    }

    /// Peer navigation and read markers only. Calls that create work,
    /// change a session or manipulate a receipt take their own reviewed path.
    pub async fn peer_request(&self, peer: &Peer, call: Call) -> Result<Reply, String> {
        match call {
            Call::SessionRows { .. }
            | Call::Browse { .. }
            | Call::Search { .. }
            | Call::Find { .. }
            | Call::Children { .. }
            | Call::ChildActivity { .. }
            | Call::MarkRead { .. } => self.agent(peer, call).await,
            _ => Err(INVALID.into()),
        }
    }

    pub async fn import_request(&self, key: &super::DraftKey, call: Call) -> Result<Reply, String> {
        use bytebite_code_contracts::RemoteScope::{Import, Operate, Read};
        if !key.starting
            || ![Read, Operate, Import]
                .into_iter()
                .all(|scope| key.peer.permits(scope))
            || call.session_id() != Some(key.session.as_str())
            || !matches!(
                call,
                Call::ImportPreview { .. } | Call::ImportSession { .. }
            )
        {
            return Err(INVALID.into());
        }
        self.agent(&key.peer, call).await
    }

    pub(super) async fn agent(&self, peer: &Peer, call: Call) -> Result<Reply, String> {
        if call.requires_session_controls() && !peer.manage() {
            return Err("Session management is not allowed for this device.".into());
        }
        match self.exchange(peer, RemoteOperation::Agent { call }).await? {
            RemoteResponse::Agent { reply } => Ok(reply),
            _ => Err(INVALID.into()),
        }
    }

    /// Read exactly one page on the selected route. No dial, retry, or active
    /// snapshot read is needed to open the archive from Projects.
    pub async fn archived_page(&self, peer: &Peer, offset: u32) -> Result<ArchivePage, String> {
        if !offset.is_multiple_of(OVERVIEW_WIDTH) || !self.readable(peer) {
            return Err(CHANGED.into());
        }
        let reply = self
            .agent(
                peer,
                Call::Overview {
                    archived: true,
                    offset,
                },
            )
            .await?;
        ArchivePage::decode(peer, offset, reply)
    }

    pub const ACTIVITY_LIMIT: usize = 16 * OVERVIEW_WIDTH as usize;

    /// A combined list reads a bounded overview per computer. Never publish
    /// partial or moving pages under a single sidebar revision.
    pub async fn activity_snapshot(&self, peer: &Peer) -> Result<Snapshot, String> {
        activity_overview(|offset| {
            self.agent(
                peer,
                Call::Overview {
                    offset,
                    archived: false,
                },
            )
        })
        .await
    }

    pub async fn snapshot(&self, peer: &Peer) -> Result<Snapshot, String> {
        self.reader_snapshot(peer, None)
            .await
            .map(|(snapshot, _)| snapshot)
    }

    pub async fn reader_snapshot(
        &self,
        peer: &Peer,
        protected: Option<(String, Vec<String>)>,
    ) -> Result<(Snapshot, Option<Vec<String>>), String> {
        checked_overview(protected, |call| self.agent(peer, call)).await
    }

    pub async fn control(
        &self,
        peer: &Peer,
        session: &str,
        epoch: &str,
    ) -> Result<SessionView, String> {
        let session_id = session.to_owned();
        let call = if peer.history_updates {
            Call::SessionChanges {
                session_id,
                epoch: epoch.to_owned(),
                after: None,
            }
        } else {
            Call::SessionView { session_id }
        };
        match self.agent(peer, call).await? {
            Reply::SessionView {
                control,
                activity,
                revision,
                template,
                editable_queue_ids,
                ..
            } if control.session_id == session
                && control.summary.id == session
                && control.epoch == epoch
                && control
                    .latest_turn
                    .as_ref()
                    .is_none_or(|turn| belongs_to_session(turn, session)) =>
            {
                Ok(SessionView {
                    control,
                    activity,
                    revision,
                    template,
                    editable: editable_queue_ids,
                    catalogs: Default::default(),
                })
            }
            _ => Err(INVALID.into()),
        }
    }

    pub async fn history(
        &self,
        peer: &Peer,
        session: &str,
        window: HistoryWindow,
    ) -> Result<HistoryPage<TurnOverview>, String> {
        let call = Call::Timeline {
            session_id: session.to_owned(),
            window,
        };
        match self.agent(peer, call).await? {
            Reply::Timeline { page }
                if page.session_id == session
                    && page.parent_id.is_none()
                    && page
                        .entries
                        .iter()
                        .all(|turn| belongs_to_session(turn, session)) =>
            {
                Ok(page)
            }
            _ => Err(INVALID.into()),
        }
    }

    pub async fn items(
        &self,
        peer: &Peer,
        session: &str,
        turn: &str,
        collection: HistoryItemCollection,
        window: HistoryWindow,
    ) -> Result<HistoryPage<HistoryItem>, String> {
        let call = Call::Activity {
            session_id: session.to_owned(),
            turn_id: turn.to_owned(),
            collection,
            window,
        };
        match self.agent(peer, call).await? {
            Reply::Activity { page }
                if page.session_id == session
                    && page.parent_id.as_deref() == Some(turn)
                    && page
                        .entries
                        .iter()
                        .all(|item| item.session_id == session && item.turn_id == turn) =>
            {
                Ok(page)
            }
            _ => Err(INVALID.into()),
        }
    }

    pub async fn text(
        &self,
        peer: &Peer,
        session: &str,
        reference: HistoryTextRef,
        window: HistoryTextWindow,
    ) -> Result<HistoryTextChunk, String> {
        let call = Call::Text {
            session_id: session.to_owned(),
            text_ref: reference.clone(),
            window,
        };
        match self.agent(peer, call).await? {
            Reply::Text { chunk } if chunk.session_id == session && chunk.text_ref == reference => {
                Ok(chunk)
            }
            _ => Err(INVALID.into()),
        }
    }
}

/// Offset pagination can skip a session if a preceding row moves between
/// pages. Recheck at most one batch of missing local work. On a mixed scan,
/// only the returned or explicitly checked IDs can establish absence.
async fn checked_overview<F: Future<Output = Result<Reply, String>>>(
    protected: Option<(String, Vec<String>)>,
    mut call: impl FnMut(Call) -> F,
) -> Result<(Snapshot, Option<Vec<String>>), String> {
    let (mut snapshot, last) = overview(|offset| {
        call(Call::Overview {
            offset,
            archived: false,
        })
    })
    .await?;
    if last == snapshot.sequence {
        return Ok((snapshot, None));
    }
    let mut verified: HashSet<_> = snapshot.sessions.iter().map(|row| row.id.clone()).collect();
    if let Some((epoch, ids)) = protected.filter(|(epoch, _)| epoch == &snapshot.epoch) {
        let room = (256usize * 32)
            .saturating_sub(snapshot.sessions.len())
            .min(32);
        let missing: Vec<_> = ids
            .into_iter()
            .filter(|id| verified.insert(id.clone()))
            .take(room)
            .collect();
        if !missing.is_empty() {
            let Reply::SessionRows {
                epoch: current,
                sequence,
                sessions,
            } = call(Call::SessionRows {
                session_ids: missing.clone(),
            })
            .await?
            else {
                return Err(INVALID.into());
            };
            let mut seen = HashSet::new();
            if current != epoch
                || sequence < last
                || sessions.iter().any(|row| {
                    !missing.contains(&row.id)
                        || row.archive.is_some()
                        || !seen.insert(row.id.as_str())
                })
            {
                return Err(CHANGED.into());
            }
            snapshot.sessions.extend(sessions);
            snapshot.sessions.sort_by(|a, b| {
                b.last_activity_at_ms
                    .total_cmp(&a.last_activity_at_ms)
                    .then(a.id.cmp(&b.id))
            });
        }
    }
    Ok((snapshot, Some(verified.into_iter().collect())))
}

/// The route cursor belongs to the connection, not to the engine store.
/// Check the epoch at publication without sending any IDs from the old store.
async fn activity_overview<F: Future<Output = Result<Reply, String>>>(
    mut page: impl FnMut(u32) -> F,
) -> Result<Snapshot, String> {
    const WIDTH: usize = OVERVIEW_WIDTH as usize;
    let mut first = None;
    let mut tail = None;
    let mut projects = Vec::new();
    let mut sessions = Vec::new();
    for offset in (0..Remote::ACTIVITY_LIMIT).step_by(WIDTH) {
        let Reply::Overview {
            epoch,
            sequence,
            next_offset,
            projects: folders,
            sessions: rows,
        } = page(offset as u32).await?
        else {
            return Err(INVALID.into());
        };
        if epoch.is_empty()
            || folders.len() > WIDTH
            || rows.len() > WIDTH
            || next_offset.is_some_and(|next| {
                next as usize != offset + WIDTH || folders.len().max(rows.len()) != WIDTH
            })
        {
            return Err(CHANGED.into());
        }
        if offset == 0 {
            first = Some((epoch.clone(), sequence, folders, rows));
        } else {
            // The final check can replace only page zero. Every later page
            // must already describe exactly the same revision of one store.
            if first
                .as_ref()
                .is_none_or(|(id, start, ..)| *id != epoch || *start > sequence)
                || *tail.get_or_insert(sequence) != sequence
                || (folders.is_empty() && rows.is_empty())
                || (!folders.is_empty() && projects.len() != offset - WIDTH)
                || (!rows.is_empty() && sessions.len() != offset - WIDTH)
            {
                return Err(CHANGED.into());
            }
            projects.extend(folders);
            sessions.extend(rows);
        }
        if next_offset.is_some() {
            continue;
        }

        let Reply::Overview {
            epoch: now,
            sequence: revision,
            next_offset: next,
            projects: newer_projects,
            sessions: newer_rows,
        } = page(0).await?
        else {
            return Err(INVALID.into());
        };
        if epoch != now
            || revision < sequence
            || newer_projects.len() > WIDTH
            || newer_rows.len() > WIDTH
        {
            return Err(CHANGED.into());
        }
        let (_, baseline, mut head_projects, mut head_rows) = first.ok_or(CHANGED)?;
        if baseline != sequence {
            // Recover a moving first page only when it links to the verified
            // tail at exactly that revision. Never deduplicate a paging hole.
            if revision != sequence
                || next != Some(WIDTH as u32)
                || newer_projects.len().max(newer_rows.len()) != WIDTH
            {
                return Err(CHANGED.into());
            }
            head_projects = newer_projects;
            head_rows = newer_rows;
        }
        if (!projects.is_empty() && head_projects.len() != WIDTH)
            || (!sessions.is_empty() && head_rows.len() != WIDTH)
        {
            return Err(CHANGED.into());
        }
        head_projects.extend(projects);
        head_rows.extend(sessions);
        let mut project_ids = HashSet::new();
        let mut session_ids = HashSet::new();
        if head_projects.iter().any(|p| !project_ids.insert(&p.id))
            || head_rows.iter().any(|s| {
                s.archive.is_some() || s.side_chat_parent_id.is_some() || !session_ids.insert(&s.id)
            })
        {
            return Err(CHANGED.into());
        }
        return Ok(overview_snapshot(epoch, sequence, head_projects, head_rows));
    }
    Err("This computer has too many sessions to load in one view.".into())
}

/// One foreground read has a finite page budget. Never publish a truncated
/// list or combine two different stores if a host restarts mid-read.
async fn overview<F: Future<Output = Result<Reply, String>>>(
    mut page: impl FnMut(u32) -> F,
) -> Result<(Snapshot, u32), String> {
    let mut offset = 0;
    let mut epoch = None;
    // Earlier pages can predate a change on a streaming session. Do not
    // advance the whole view's watermark past those rows.
    let mut sequence = None;
    let mut previous = 0;
    let mut projects = Vec::new();
    let mut sessions = Vec::new();
    let mut project_ids = HashSet::new();
    let mut session_ids = HashSet::new();
    // The engine pages 32 projects and 32 sessions at a time.
    for _ in 0..256 {
        let Reply::Overview {
            epoch: current,
            sequence: revision,
            next_offset,
            projects: folders,
            sessions: rows,
        } = page(offset).await?
        else {
            return Err(INVALID.into());
        };
        if rows.len() > 32
            || folders.len() > 32
            || epoch.as_ref().is_some_and(|first| *first != current)
            || revision < previous
            || next_offset.is_some_and(|next| next <= offset)
        {
            return Err(CHANGED.into());
        }
        previous = revision;
        let baseline = *sequence.get_or_insert(revision);
        projects.extend(
            folders
                .into_iter()
                .filter(|p| project_ids.insert(p.id.clone())),
        );
        sessions.extend(
            rows.into_iter()
                .filter(|s| session_ids.insert(s.id.clone())),
        );
        if let Some(next) = next_offset {
            epoch = Some(current);
            offset = next;
            continue;
        }
        return Ok((
            overview_snapshot(current, baseline, projects, sessions),
            revision,
        ));
    }
    Err("This computer has too many sessions to load in one view.".into())
}

fn overview_snapshot(
    epoch: String,
    sequence: u32,
    projects: Vec<Project>,
    sessions: Vec<SessionSummary>,
) -> Snapshot {
    Snapshot {
        epoch,
        sequence,
        projects,
        sessions,
        background_task_sessions: None,
        background_agent_sessions: None,
        provider_updates: ProviderUpdates {
            checks_enabled: false,
            check_state: None,
            entries: vec![],
            manual_commands: vec![],
        },
        provider_profiles: vec![],
        removed_providers: vec![],
        restart_continuations: vec![],
        provider_checks: vec![],
        usage_limits: vec![],
        command_catalogs: vec![],
        runtime_recovery_error: None,
        runtime_cleaning: false,
        storage: None,
        draft: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::ready;

    fn projects(epoch: &str, offset: u32, next_offset: Option<u32>) -> Reply {
        Reply::Overview {
            epoch: epoch.into(),
            sequence: 10 + offset,
            projects: vec![Project {
                id: offset.to_string(),
                name: "Folder".into(),
                root: "Folder".into(),
                pinned: false,
                position: offset,
            }],
            sessions: vec![],
            next_offset,
        }
    }

    #[tokio::test]
    async fn activity_rejects_a_restart_after_the_final_page() {
        let mut epochs = ["old", "new"].into_iter();
        let result =
            activity_overview(|offset| ready(Ok(projects(epochs.next().unwrap(), offset, None))))
                .await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn activity_repairs_only_a_complete_same_revision_first_page() {
        for (change, accept) in [
            ("stable tail", true),
            ("moving", false),
            ("duplicate", false),
            ("gap", false),
        ] {
            let mut offsets = vec![];
            let result = activity_overview(|offset| {
                offsets.push(offset);
                let final_read = offsets.len() == 3;
                let start = if offset != 0 {
                    32
                } else if final_read && change != "duplicate" {
                    0
                } else {
                    1
                };
                let end = if offset != 0 { 33 } else { start + 32 };
                ready(Ok(Reply::Overview {
                    epoch: "same".into(),
                    sequence: if offsets.len() == 1 {
                        10
                    } else if final_read && change == "moving" {
                        12
                    } else {
                        11
                    },
                    next_offset: (offset == 0).then_some(if final_read && change == "gap" {
                        64
                    } else {
                        32
                    }),
                    projects: vec![],
                    sessions: (start..end).map(|i| row(i.to_string())).collect(),
                }))
            })
            .await;
            assert_eq!(offsets, [0, 32, 0]);
            assert_eq!(result.is_ok(), accept, "{change}");
            if let Ok(snapshot) = result {
                assert_eq!(snapshot.sequence, 11);
                assert_eq!(snapshot.sessions.len(), 33);
                assert_eq!(snapshot.sessions[0].id, "0");
                assert_eq!(snapshot.sessions[32].id, "32");
            }
        }
    }

    #[tokio::test]
    async fn activity_page_budget_rejects_a_partial_list() {
        let mut calls = 0;
        let result = activity_overview(|offset| {
            calls += 1;
            ready(Ok(Reply::Overview {
                epoch: "same".into(),
                sequence: 10,
                next_offset: Some(offset + 32),
                projects: vec![],
                sessions: (offset..offset + 32).map(|i| row(i.to_string())).collect(),
            }))
        })
        .await;
        assert_eq!(calls, 16);
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn pages_the_host_without_inheriting_a_local_draft_or_provider_capabilities() {
        let (snapshot, _) =
            overview(|offset| ready(Ok(projects("same", offset, (offset == 0).then_some(32)))))
                .await
                .unwrap();
        assert_eq!(snapshot.sequence, 10);
        assert_eq!(snapshot.projects.len(), 2);
        assert_eq!(snapshot.projects[1].id, "32");
        assert!(snapshot.draft.is_none());
        assert!(snapshot.provider_checks.is_empty());
        assert!(!snapshot.provider_updates.checks_enabled);
    }

    fn row(id: String) -> SessionSummary {
        serde_json::from_value::<bytebite_code_contracts::SessionSummary>(serde_json::json!({
            "id":id, "title":"Current", "workspace":"test","provider":"test","providerInstance":"test",
            "createdAtMs":0,"lastActivityAtMs":0,"latestTurnStatus":"working",
            "latestModelSelection":{"provider":"test","model":"test"},"pendingRequests":1
        })).unwrap()
    }

    fn archived(offset: u32, end: u32, sequence: u32, next_offset: Option<u32>) -> Reply {
        use bytebite_code_contracts::{ArchiveReason, SessionArchive};

        Reply::Overview {
            epoch: "host".into(),
            sequence,
            projects: vec![],
            sessions: (offset..end)
                .map(|i| {
                    let mut session = row(i.to_string());
                    session.archive = Some(SessionArchive {
                        archived_at_ms: i as f64,
                        reason: ArchiveReason::Manual,
                    });
                    session
                })
                .collect(),
            next_offset,
        }
    }

    #[test]
    fn archive_retries_only_the_failed_page_and_refresh_replaces_the_prefix() {
        use crate::remote::archive::{Archive, ArchivePage};

        let peer = crate::remote::devices::test_peer();
        let page = |offset, reply| ArchivePage::decode(&peer, offset, reply);
        let mut archive = Archive::default();
        assert!(!archive.loading());
        assert_eq!(archive.refresh(), 0);
        archive.finish(&peer, None, page(0, archived(0, 32, 10, Some(32))));
        assert_eq!(archive.more(), Some(32));
        assert_eq!(archive.more(), None);
        // An unrelated active row must not repeatedly cancel a slow tail read.
        assert!(!archive.needs_refresh(11, Some(&["active".into()])));
        archive.finish(&peer, Some("host"), Err("offline".into()));
        assert!(archive.error().is_some());
        assert_eq!(archive.rows().len(), 32);
        assert_eq!(archive.more(), None);
        assert_eq!(archive.retry(), Some(32));
        archive.finish(&peer, None, page(32, archived(32, 33, 10, None)));
        assert_eq!(archive.rows()[0].session_id, "0");
        assert_eq!(archive.rows()[32].session_id, "32");
        // Streaming elsewhere needs no new page. Restoring a page-two
        // member or losing the delta does, unless the page already covers it.
        assert!(!archive.needs_refresh(11, Some(&["active".into()])));
        assert!(archive.needs_refresh(11, Some(&["32".into()])));
        assert!(archive.needs_refresh(11, None));
        assert!(!archive.needs_refresh(10, None));
        assert!(!archive.has_more());
        let click = super::super::archive::Archived::new(&peer, "host", &archive.rows()[0]);
        let tail = super::super::archive::Archived::new(&peer, "host", &archive.rows()[32]);
        archive.refresh();
        assert!(!archive.actionable());
        archive.finish(&peer, None, Err("lost".into()));
        assert!(!archive.actionable());
        assert_eq!(archive.retry(), Some(0));
        archive.finish(&peer, None, page(0, archived(0, 32, 10, Some(32))));
        assert!(archive.actionable());
        assert!(!archive.supersedes(&tail, 10));
        archive.refresh();
        assert_eq!(archive.rows().len(), 32);
        assert!(archive.find(&click).is_some());
        // Same Session, same title and the same archived bit. A second
        // archive occurrence must invalidate the old menu and Restore.
        let mut latest = archived(0, 1, 11, None);
        if let Reply::Overview { sessions, .. } = &mut latest {
            sessions[0].archive.as_mut().unwrap().archived_at_ms = 10.;
        }
        archive.finish(&peer, None, page(0, latest));
        assert_eq!(archive.rows().len(), 1);
        assert_eq!(archive.sequence(), Some(11));
        assert!(archive.find(&click).is_none());
        assert!(archive.supersedes(&click, 10));
        assert!(archive.supersedes(&tail, 10));
        assert!(!archive.supersedes(&click, 12));
    }

    #[test]
    fn archive_cursor_can_resume_cancelled_more_but_not_a_cancelled_refresh() {
        use crate::remote::archive::{Archive, ArchivePage};

        let peer = crate::remote::devices::test_peer();
        let mut archive = Archive::default();
        archive.refresh();
        let page = ArchivePage::decode(&peer, 0, archived(0, 32, 10, Some(32)));
        assert!(!archive.finish(&peer, None, page));
        assert_eq!(archive.more(), Some(32));
        assert!(archive.cancel());
        assert!(archive.changed(11, None));
        archive.refresh();
        assert!(!archive.cancel());
        assert_eq!(archive.rows().len(), 32);
    }

    #[test]
    fn archive_keeps_reading_through_activity_and_checks_newly_loaded_rows() {
        use crate::remote::archive::{Archive, ArchivePage};

        let peer = crate::remote::devices::test_peer();
        let page = |offset, reply| ArchivePage::decode(&peer, offset, reply);
        let mut archive = Archive::default();
        archive.refresh();
        for sequence in 11..15 {
            assert!(!archive.changed(sequence, Some(vec!["elsewhere".into()])));
        }
        assert!(!archive.finish(&peer, None, page(0, archived(0, 32, 10, Some(32)))));
        assert_eq!(archive.more(), Some(32));
        // Row 32 was restored after the host captured the outstanding tail.
        assert!(!archive.changed(15, Some(vec!["32".into()])));
        assert!(archive.finish(&peer, None, page(32, archived(32, 33, 10, None))));
        archive.refresh();
        assert!(!archive.changed(16, None));
        assert!(!archive.finish(&peer, None, page(0, archived(0, 32, 16, None))));
        assert_eq!(archive.rows().len(), 32);
        assert_eq!(archive.sequence(), Some(16));
    }

    #[test]
    fn archive_gap_during_failed_tail_keeps_rows_but_retries_from_zero() {
        use crate::remote::archive::{Archive, ArchivePage};

        let peer = crate::remote::devices::test_peer();
        let mut archive = Archive::default();
        archive.refresh();
        let page = ArchivePage::decode(&peer, 0, archived(0, 32, 10, Some(32)));
        archive.finish(&peer, None, page);
        assert_eq!(archive.more(), Some(32));
        assert!(!archive.gap());
        assert!(!archive.finish(&peer, None, Err("offline".into())));
        assert_eq!(archive.rows().len(), 32);
        assert!(archive.error().is_some());
        assert_eq!(archive.retry(), Some(0));
    }

    #[test]
    fn archive_rejects_moving_or_duplicate_tails_and_forgets_an_old_epoch() {
        use crate::remote::archive::{Archive, ArchivePage};

        let peer = crate::remote::devices::test_peer();
        let page = |offset, reply| ArchivePage::decode(&peer, offset, reply);
        assert!(page(0, archived(0, 32, 10, Some(33))).is_err());
        assert!(page(0, archived(0, 31, 10, Some(32))).is_err());
        let mut archive = Archive::default();
        for tail in [archived(32, 33, 11, None), archived(31, 33, 10, None)] {
            archive.refresh();
            archive.finish(&peer, None, page(0, archived(0, 32, 10, Some(32))));
            assert_eq!(archive.more(), Some(32));
            archive.finish(&peer, None, page(32, tail));
            assert_eq!(archive.rows().len(), 32);
            assert_eq!(archive.sequence(), Some(10));
            assert_eq!(archive.retry(), Some(0));
        }
        archive.finish(
            &peer,
            Some("replacement"),
            page(0, archived(0, 1, 10, None)),
        );
        assert!(!archive.ready());
        assert!(archive.rows().is_empty());
        assert_eq!(archive.retry(), Some(0));
        archive.cancel();
        archive.finish(&peer, None, page(0, archived(0, 1, 10, None)));
        assert!(!archive.ready());
    }

    #[test]
    fn archive_projects_can_outlast_sessions_and_supply_a_missing_name() {
        use crate::remote::archive::{Archive, ArchivePage};

        let peer = crate::remote::devices::test_peer();
        let mut first = archived(0, 1, 42, Some(32));
        let Reply::Overview {
            projects: folders,
            sessions,
            ..
        } = &mut first
        else {
            unreachable!()
        };
        sessions[0].project_id = Some("32".into());
        folders.extend((0..32).map(|i| Project {
            id: i.to_string(),
            name: "Earlier".into(),
            root: "Folder".into(),
            pinned: false,
            position: i,
        }));
        let mut archive = Archive::default();
        archive.refresh();
        archive.finish(&peer, None, ArchivePage::decode(&peer, 0, first));
        assert_eq!(archive.more(), Some(32));
        let tail = projects("host", 32, None);
        archive.finish(&peer, None, ArchivePage::decode(&peer, 32, tail));
        assert_eq!(archive.rows().len(), 1);
        assert_eq!(archive.rows()[0].project_name.as_deref(), Some("Folder"));
        assert!(!archive.has_more());
    }

    #[tokio::test]
    async fn moving_offset_rechecks_skipped_work_once_without_advancing_the_watermark() {
        let mut rows = (0..33).map(|i| row(i.to_string())).collect::<Vec<_>>();
        let mut calls = 0;
        let protected = Some((
            "host".into(),
            vec!["0".into(), "32".into(), "32".into(), "gone".into()],
        ));
        let (snapshot, verified) = checked_overview(protected, |call| {
            calls += 1;
            ready(Ok(match call {
                Call::Overview {
                    offset: 0,
                    archived: false,
                } => {
                    let sessions = rows[..32].to_vec();
                    rows.remove(0); // Another client archived a row before the second page.
                    Reply::Overview {
                        epoch: "host".into(),
                        sequence: 10,
                        projects: vec![],
                        sessions,
                        next_offset: Some(32),
                    }
                }
                Call::Overview {
                    offset: 32,
                    archived: false,
                } => Reply::Overview {
                    epoch: "host".into(),
                    sequence: 11,
                    projects: vec![],
                    sessions: rows[32..].to_vec(),
                    next_offset: None,
                },
                Call::SessionRows { session_ids } => {
                    assert_eq!(session_ids, ["32", "gone"]);
                    Reply::SessionRows {
                        epoch: "host".into(),
                        sequence: 11,
                        sessions: vec![rows[31].clone()],
                    }
                }
                _ => panic!("Unexpected overview request"),
            }))
        })
        .await
        .unwrap();
        assert_eq!(calls, 3);
        assert_eq!(snapshot.sequence, 10);
        assert!(
            snapshot
                .sessions
                .iter()
                .any(|row| row.id == "32" && row.pending_requests == 1)
        );
        let verified = verified.unwrap();
        assert!(verified.iter().any(|id| id == "gone"));
        assert!(!verified.iter().any(|id| id == "unverified"));
    }

    #[tokio::test]
    async fn a_new_epoch_never_receives_session_ids_from_parked_work() {
        let (_, verified) =
            checked_overview(Some(("old".into(), vec!["private".into()])), |call| {
                let Call::Overview { offset, .. } = call else {
                    panic!("Old session leaked into a new epoch")
                };
                ready(Ok(projects("new", offset, (offset == 0).then_some(32))))
            })
            .await
            .unwrap();
        assert!(verified.unwrap().is_empty());
    }

    #[tokio::test]
    async fn refuses_mixed_stores_and_a_stalled_cursor_instead_of_publishing_partial_rows() {
        let restarted = overview(|offset| {
            ready(Ok(if offset == 0 {
                projects("before", 0, Some(32))
            } else {
                projects("after", 32, None)
            }))
        })
        .await;
        assert!(restarted.is_err());
        assert!(
            overview(|offset| ready(Ok(projects("same", offset, Some(offset)))))
                .await
                .is_err()
        );
    }

    fn bound_client(peer: &Peer) -> bytebite_code_contracts::RemoteClientStatus {
        use bytebite_code_contracts::{
            RemoteClientConnection, RemoteClientStatus, RemoteDirectoryBinding,
            RemoteDirectorySnapshot, RemoteScope,
        };
        RemoteClientStatus {
            available: true,
            client_id: Some(peer.client_id.clone()),
            connections: vec![RemoteClientConnection {
                host_id: peer.host_id.clone(),
                grant_id: peer.grant_id.clone(),
                connected: false,
                ended: false,
                message: None,
                cursor: String::new(),
                features: None,
            }],
            snapshot: Some(RemoteDirectorySnapshot {
                account_id: peer.account_id.clone(),
                username: String::new(),
                devices: vec![],
                pending: vec![],
                bindings: vec![RemoteDirectoryBinding {
                    host_id: peer.host_id.clone(),
                    client_id: peer.client_id.clone(),
                    request_id: peer.grant_id.clone(),
                    active: true,
                    scopes: vec![RemoteScope::Read, RemoteScope::Operate],
                }],
                version: 1,
                language: String::new(),
                theme: String::new(),
                lease_until_ms: 0,
            }),
            ..Default::default()
        }
    }

    #[test]
    fn a_stale_connected_socket_does_not_revoke_an_offline_hosts_parked_drafts() {
        use bytebite_code_contracts::{
            RemoteClientStatus, RemoteDirectoryDevice, RemoteRole, RemoteScope,
        };
        let peer = crate::remote::devices::test_peer();
        let mut client = bound_client(&peer);
        client.connections[0].connected = true;
        client.connections[0].cursor = "active".into();
        client
            .snapshot
            .as_mut()
            .unwrap()
            .devices
            .push(RemoteDirectoryDevice {
                endpoint_id: peer.host_id.clone(),
                device_id: None,
                role: RemoteRole::Host,
                label: "Remote".into(),
                kind: None,
                suspended: false,
                online: false,
                last_seen_ms: 0,
            });
        let route = |client: &RemoteClientStatus| {
            super::super::Status {
                client: client.clone(),
                host: serde_json::from_value(serde_json::json!({
                    "mode":"off","grants":[],"connected":[],"devices":[],"pending":[],
                    "activity":[],"pendingRevocations":0
                }))
                .unwrap(),
            }
            .reader_route(&peer)
        };
        assert_eq!(route(&client), Ok(None));
        client.snapshot.as_mut().unwrap().devices[0].online = true;
        assert_eq!(route(&client), Ok(Some("active".into())));
        client.snapshot.as_mut().unwrap().devices[0].suspended = true;
        assert_eq!(route(&client), Ok(None));
        client.snapshot.as_mut().unwrap().bindings[0].scopes.pop();
        assert_eq!(route(&client), Err(AccessChange::Grant));
        client.snapshot.as_mut().unwrap().bindings[0]
            .scopes
            .push(RemoteScope::Operate);
        client.connections[0].ended = true;
        assert_eq!(route(&client), Err(AccessChange::Grant));
    }

    #[test]
    fn a_disconnected_reader_never_retries_a_refusal_or_a_changed_grant() {
        use bytebite_code_contracts::RemoteScope;
        let peer = crate::remote::devices::test_peer();
        let mut client = bound_client(&peer);
        assert!(retry_allowed(&client, &peer));
        client.snapshot.as_mut().unwrap().bindings[0].active = false;
        assert!(retry_allowed(&client, &peer));
        // A stale socket can outlive the lease. It is not permission to
        // read, but it must not destroy local work either.
        client.connections[0].connected = true;
        assert!(retry_allowed(&client, &peer));
        client.snapshot.as_mut().unwrap().bindings[0].active = true;
        assert!(!retry_allowed(&client, &peer));
        client.connections[0].connected = false;
        let snapshot = client.snapshot.take();
        client.available = false;
        assert!(retry_allowed(&client, &peer));
        let route = client.connections.pop().unwrap();
        assert!(!retry_allowed(&client, &peer));
        client.connections.push(route);
        client.available = true;
        client.snapshot = snapshot;
        client.connections[0].ended = true;
        assert!(!retry_allowed(&client, &peer));
        client.connections[0].ended = false;
        client.snapshot.as_mut().unwrap().bindings[0].scopes.pop();
        assert!(!retry_allowed(&client, &peer));
        client.snapshot.as_mut().unwrap().bindings[0]
            .scopes
            .push(RemoteScope::Operate);
        client.snapshot.as_mut().unwrap().bindings[0]
            .request_id
            .push('2');
        assert!(!retry_allowed(&client, &peer));
    }
}
