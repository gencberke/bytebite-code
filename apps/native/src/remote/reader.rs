//! The remote overview has the same rows as the local sidebar. It does not
//! expose local Settings, installed providers, drafts or a writable workspace.
use super::{Peer, Remote};
use bytebite_code_contracts::{
    HistoryItem, HistoryItemCollection, HistoryPage, HistoryTextChunk, HistoryTextRef,
    HistoryTextWindow, HistoryWindow, ProviderUpdates, RemoteAgentCall as Call,
    RemoteAgentReply as Reply, RemoteClientAction, RemoteClientResult, RemoteOperation,
    RemoteResponse, RemoteTemplate, SessionControl, Snapshot, TurnOverview,
};
use std::collections::HashSet;

const CHANGED: &str = "The remote session list changed. Refresh this computer.";
const INVALID: &str = "The remote computer returned an unexpected response.";

pub(crate) struct SessionView {
    pub control: Box<SessionControl>,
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
    directory.account_id == peer.account_id
        && directory.bindings.iter().any(|binding| {
            // Lease expiry changes presence, not ownership. The reader stays
            // offline until Status::cursor verifies the active binding and
            // negotiated features again. An active, mismatched route is final.
            (!binding.active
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
pub(crate) enum AccessChange {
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
    pub(crate) async fn reader_cursor(&self, peer: &Peer) -> Result<Option<String>, AccessChange> {
        let Ok(client) = self.client_status().await else {
            return Ok(None);
        };
        let Ok(status) = self.status_with_client(client).await else {
            return Ok(None);
        };
        status.reader_route(peer)
    }

    pub(crate) async fn cursor(&self, peer: &Peer) -> Result<String, String> {
        self.status_with_client(self.client_status().await?)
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

    pub(crate) async fn file(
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

    pub(crate) async fn terminal(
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

    pub(crate) async fn wait(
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

    pub(crate) async fn agent(&self, peer: &Peer, call: Call) -> Result<Reply, String> {
        if call.requires_session_controls() && !peer.manage() {
            return Err("Session management is not allowed for this device.".into());
        }
        match self.exchange(peer, RemoteOperation::Agent { call }).await? {
            RemoteResponse::Agent { reply } => Ok(reply),
            _ => Err(INVALID.into()),
        }
    }

    pub async fn snapshot(&self, peer: &Peer) -> Result<Snapshot, String> {
        self.reader_snapshot(peer, None)
            .await
            .map(|(snapshot, _)| snapshot)
    }

    pub(crate) async fn reader_snapshot(
        &self,
        peer: &Peer,
        protected: Option<(String, Vec<String>)>,
    ) -> Result<(Snapshot, Option<Vec<String>>), String> {
        checked_overview(protected, |call| self.agent(peer, call)).await
    }

    pub(crate) async fn control(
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
        if epoch.as_ref().is_some_and(|first| *first != current)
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
            Snapshot {
                epoch: current,
                sequence: baseline,
                projects,
                sessions,
                background_task_sessions: None,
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
                storage: None,
                draft: None,
            },
            revision,
        ));
    }
    Err("This computer has too many sessions to load in one view.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::Project;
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

    #[tokio::test]
    async fn moving_offset_rechecks_skipped_work_once_without_advancing_the_watermark() {
        let row = |id: String| {
            serde_json::from_value::<bytebite_code_contracts::SessionSummary>(serde_json::json!({
            "id":id, "title":"Current", "workspace":"test","provider":"test","providerInstance":"test",
            "createdAtMs":0,"lastActivityAtMs":0,"latestTurnStatus":"working",
            "latestModelSelection":{"provider":"test","model":"test"},"pendingRequests":1
        })).unwrap()
        };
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

    #[test]
    fn a_disconnected_reader_never_retries_a_refusal_or_a_changed_grant() {
        use bytebite_code_contracts::{
            RemoteClientConnection, RemoteClientStatus, RemoteDirectoryBinding,
            RemoteDirectorySnapshot, RemoteScope,
        };
        let peer = crate::remote::devices::test_peer();
        let mut client = RemoteClientStatus {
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
        };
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
