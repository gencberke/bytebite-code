//! Local account and consent controls. A remote computer only supplies the
//! restricted history projection, never a local command or a provider path.
pub mod archive;
pub mod attachments;
pub mod branch;
pub mod delivery;
mod devices;
mod drafts;
mod forks;
mod grants;
pub mod queue;
pub use grants::{Directory, ReadGrant};
mod launch;
pub mod lifecycle;
mod reader;
mod search;
pub use drafts::{Draft, DraftKey};
pub use launch::{Catalogs, Choice};
pub use reader::{AccessChange, SessionView};
pub use search::SearchHit;

use crate::host::Host;
use bytebite_code_contracts::{
    RemoteClientAction as ClientAction, RemoteClientResult as ClientResult, RemoteClientStatus,
    RemoteHostAction as HostAction, RemoteHostResult as HostResult, RemoteHostStatus,
    RemotePairRequest,
};
use bytebite_code_remote::{RemoteClient, RemoteHost};
pub use devices::{Device, Peer};

// Dropping a Tokio JoinHandle detaches its job. Keep remote read chains
// owned by their GPUI task, including while changing computers or cancelling.
pub async fn owned_read<T: Send + 'static>(
    read: impl Future<Output = T> + Send + 'static,
) -> Result<T, tokio::task::JoinError> {
    struct AbortRead(tokio::task::AbortHandle);
    impl Drop for AbortRead {
        fn drop(&mut self) {
            self.0.abort();
        }
    }
    let job = tokio::spawn(read);
    let _abort = AbortRead(job.abort_handle());
    job.await
}

const UNAVAILABLE: &str = "Local data is unavailable. Reopen ByteBite Code to reconnect.";

/// Status readers share a queue. Revocation bypasses that queue and
/// invalidates even a completed reply that has not yet been published.
#[derive(Default)]
struct StatusOrder {
    requests: tokio::sync::Mutex<()>,
    sign_outs: tokio::sync::watch::Sender<usize>,
}

struct ClientRead {
    status: RemoteClientStatus,
    ticket: tokio::sync::watch::Receiver<usize>,
}

const CHANGED: &str = "The account on this computer changed. Refresh to reconnect.";

fn client_failed(message: String) -> Result<RemoteClientStatus, String> {
    Ok(RemoteClientStatus {
        message: Some(message),
        ..Default::default()
    })
}

struct SigningOut<'a>(&'a StatusOrder);

impl StatusOrder {
    fn signing_out(&self) -> SigningOut<'_> {
        self.sign_outs.send_modify(|n| *n += 1);
        SigningOut(self)
    }
}

impl Drop for SigningOut<'_> {
    fn drop(&mut self) {
        self.0.sign_outs.send_modify(|n| *n -= 1);
    }
}

#[derive(Clone)]
pub struct Remote {
    host: RemoteHost,
    status_order: std::sync::Arc<StatusOrder>,
    client: Option<RemoteClient>,
    drafts: drafts::Drafts,
    #[cfg(feature = "test-support")]
    fixture: bool,
}

#[derive(Clone)]
pub struct Status {
    pub host: RemoteHostStatus,
    pub client: RemoteClientStatus,
}

impl Status {
    pub fn signed_in(&self) -> bool {
        self.host.host_id.is_some() || self.client.client_id.is_some()
    }

    /// Whether both say the same, apart from the times that every directory
    /// read renews and nothing shows.
    pub fn same_reading(&self, other: &Self) -> bool {
        let read = |status: &Self| {
            let Self {
                mut host,
                mut client,
            } = status.clone();
            let mut devices: Vec<_> = host.devices.iter_mut().collect();
            if let Some(snapshot) = &mut client.snapshot {
                snapshot.lease_until_ms = 0;
                devices.extend(&mut snapshot.devices);
            }
            for device in devices {
                device.last_seen_ms = 0;
            }
            serde_json::to_vec(&(host, client)).ok()
        };
        read(self).is_some_and(|reading| Some(reading) == read(other))
    }

    pub fn access(&self, enable: bool) -> HostAction {
        if !enable {
            HostAction::Disable
        } else if self.host.host_id.is_some() {
            HostAction::Resume
        } else {
            HostAction::Allow
        }
    }
}

impl Remote {
    /// Create once on the startup worker. Clones share one set of routes,
    /// credentials, and in-progress enrollment with the Settings view.
    pub fn new(host: &Host) -> Self {
        Self {
            host: host.remote.clone(),
            #[cfg(feature = "test-support")]
            fixture: false,
            status_order: Default::default(),
            drafts: drafts::Drafts::open(&host.directory),
            client: host
                .engine
                .read_settings()
                .is_ok()
                .then(|| RemoteClient::new(&host.directory)),
        }
    }

    fn client_owner(&self) -> Result<&RemoteClient, String> {
        self.client.as_ref().ok_or_else(|| UNAVAILABLE.to_owned())
    }

    /// A client status read renews leases and starts due dials. Read the
    /// local host last so a slow refresh cannot hide an intervening Disable.
    pub async fn status(&self) -> Result<Status, String> {
        // Settings must still expose local revocation when the client fails.
        self.status_with_client(self.client_status().await, client_failed)
            .await
    }

    async fn reader_status(&self) -> Result<Status, String> {
        self.status_with_client(Ok(self.client_status().await?), Err)
            .await
    }

    pub async fn settings_status(&self) -> Result<(Status, bool), String> {
        Ok((self.status().await?, self.host.has_unsaved_access()?))
    }

    /// The same for this computer alone, next to the last account reading. It
    /// asks nothing of the network.
    pub async fn settings_host_status(
        &self,
        client: RemoteClientStatus,
    ) -> Result<(Status, bool), String> {
        let ticket = self.status_order.sign_outs.subscribe();
        let read = if *ticket.borrow() == 0 {
            Ok(ClientRead {
                status: client,
                ticket,
            })
        } else {
            Err(CHANGED.into())
        };
        let status = self.status_with_client(read, client_failed).await?;
        Ok((status, self.host.has_unsaved_access()?))
    }

    pub(crate) fn retry_access_save(&self) -> Result<(), String> {
        self.host.retry_access_save()
    }

    pub fn pairing_requests(&self) -> tokio::sync::watch::Receiver<Vec<RemotePairRequest>> {
        self.host.pairing_requests()
    }

    pub(crate) fn decide(
        &self,
        request: RemotePairRequest,
        action: HostAction,
    ) -> impl Future<Output = Result<(), String>> + Send + 'static + use<> {
        let task = self.host.queued_decision(request, action);
        async move { task.await.map(|_| ()) }
    }

    pub fn grant_changes(&self) -> tokio::sync::watch::Receiver<Option<Directory>> {
        self.drafts.directory.subscribe()
    }

    /// Always cut incoming access locally before waiting for the directory.
    /// A failed save must leave the device discoverable for a safe retry.
    pub(crate) fn forget_device(
        &self,
        endpoint_id: String,
        client_ids: Vec<String>,
    ) -> impl Future<Output = Result<ClientResult, String>> + Send + 'static + use<> {
        let remote = self.clone();
        let mut account = self.status_order.sign_outs.subscribe();
        let signing_out = *account.borrow() != 0;
        async move {
            if signing_out || account.has_changed().unwrap_or(true) {
                return Err(CHANGED.into());
            }
            // A failed save still cuts the key in memory. Cut the others
            // too, but leave the directory row available for a retry.
            let mut cuts = Ok(());
            for client_id in client_ids {
                if account.has_changed().unwrap_or(true) {
                    return Err(CHANGED.into());
                }
                cuts = cuts.and(remote.host(HostAction::Revoke { client_id }).await);
            }
            cuts?;
            tokio::select! {
                biased;
                _ = account.changed() => Err(CHANGED.into()),
                reply = remote.client(ClientAction::Forget { endpoint_id }) => reply,
            }
        }
    }

    /// A row or receipt needs only the current grant, not a subscription
    /// for every visibility check during layout.
    pub fn readable(&self, peer: &Peer) -> bool {
        self.drafts
            .directory
            .borrow()
            .as_ref()
            .is_some_and(|d| d.lists(peer))
    }

    async fn client_status(&self) -> Result<ClientRead, String> {
        self.read_client_status(self.client(ClientAction::Status))
            .await
    }

    async fn read_client_status(
        &self,
        request: impl Future<Output = Result<ClientResult, String>>,
    ) -> Result<ClientRead, String> {
        let mut ticket = self.status_order.sign_outs.subscribe();
        if *ticket.borrow() != 0 {
            return Err(CHANGED.into());
        }
        let _order = self.status_order.requests.lock().await;
        let response = tokio::select! {
            biased;
            _ = ticket.changed() => return Err(CHANGED.into()),
            response = request => response,
        };
        // Also cover a sign-out racing the final poll of the request. Keep
        // the version stable through synchronous publication, never over I/O
        // on the network or across an await.
        let current = ticket.borrow();
        if current.has_changed() || *current != 0 {
            return Err(CHANGED.into());
        }
        match response {
            Ok(ClientResult::Status { status }) => {
                self.drafts.reconcile(&status);
                drop(current);
                Ok(ClientRead { status, ticket })
            }
            result => {
                self.drafts.suspend_lists();
                Err(result
                    .err()
                    .unwrap_or_else(|| "Could not read the account on this computer.".into()))
            }
        }
    }

    async fn status_with_client(
        &self,
        read: Result<ClientRead, String>,
        on_error: impl FnOnce(String) -> Result<RemoteClientStatus, String>,
    ) -> Result<Status, String> {
        let HostResult::Status { status } = self.host.action(HostAction::Status).await? else {
            return Err("Could not read remote access on this computer.".into());
        };
        // The host read can yield after a successful directory refresh.
        // Never return the old identity or cursor across a sign-out.
        let client = read
            .and_then(|read| {
                if read.ticket.has_changed().unwrap_or(true) {
                    Err(CHANGED.into())
                } else {
                    Ok(read.status)
                }
            })
            .or_else(on_error)?;
        Ok(Status {
            host: *status,
            client,
        })
    }

    /// Never serialize local revocation behind enrollment or a directory call.
    pub(crate) fn host(
        &self,
        action: HostAction,
    ) -> impl Future<Output = Result<(), String>> + Send + 'static + use<> {
        let action = self.host.queued_action(action, self.client.clone());
        async move { action.await.map(|_| ()) }
    }

    /// Passwords, sign-in codes and recovery codes travel only with the
    /// initiating request and reply. They never belong in a status snapshot.
    pub(crate) async fn client(&self, action: ClientAction) -> Result<ClientResult, String> {
        let client = self.client_owner()?;
        match action {
            ClientAction::Join => client.join(&self.host).await,
            ClientAction::Exchange { .. } => {
                Err("Open a connected computer to read its sessions.".into())
            }
            action => client.action(action).await,
        }
    }

    pub async fn sign_out(&self) -> Result<(), String> {
        let _revocation = self.status_order.signing_out();
        let clear = self.drafts.clear();
        // Either local key must be retired even if the other cannot be removed.
        let (incoming, outgoing) = tokio::join!(
            self.host(HostAction::SignOut),
            self.client(ClientAction::SignOut)
        );
        incoming.and(outgoing.map(|_| ())).and(clear)
    }
}

#[cfg(any(test, feature = "test-support"))]
mod fixtures {
    use super::*;
    use bytebite_code_codex::CodexProvider;
    use bytebite_code_engine::Engine;
    use std::{fs, sync::Arc};

    pub(super) fn local_account() -> (Remote, Engine, std::path::PathBuf) {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&root).unwrap();
        let engine = Engine::new(
            root.clone(),
            Arc::new(CodexProvider::new(root.join("unused"))),
        );
        let remote = Remote {
            host: RemoteHost::new(engine.clone(), Some(&root)),
            #[cfg(feature = "test-support")]
            fixture: true,
            status_order: Default::default(),
            drafts: drafts::Drafts::open(&root),
            client: Some(RemoteClient::new(&root)),
        };
        (remote, engine, root)
    }

    #[cfg(feature = "test-support")]
    impl Remote {
        pub fn test_reader_directory(&self, status: &RemoteClientStatus) {
            assert!(self.fixture);
            self.drafts.reconcile(status);
        }

        pub fn with_local_account(run: impl FnOnce(Remote)) {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async {
                    let (remote, engine, root) = local_account();
                    run(remote.clone());
                    remote.host.shutdown();
                    drop(remote);
                    engine.shutdown().await;
                    // Windows may still hold a file of the store.
                    let _ = fs::remove_dir_all(root);
                });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{fixtures::local_account, *};
    use std::fs;

    #[test]
    fn a_repeated_reading_ignores_only_what_every_directory_read_renews() {
        let device = |label: &str, seen: u64| {
            serde_json::json!({"endpointId":"phone","role":"client","label":label,
                "online":true,"suspended":false,"lastSeenMs":seen})
        };
        let status = |label: &str, seen: u64, offset: u64| Status {
            host: serde_json::from_value(serde_json::json!({
                "mode":"online","grants":[],"connected":["phone"],"devices":[device(label, seen)],
                "pending":[],"pendingRevocations":0,"activity":[{"device":"phone",
                    "sessionId":"s","id":"t","label":"file","kind":"upload","attached":true,
                    "offset":offset,"size":100}]
            }))
            .unwrap(),
            client: serde_json::from_value(serde_json::json!({
                "available":true,"connections":[],"snapshot":{
                    "accountId":"account","username":"user","language":"en","theme":"system",
                    "version":1,"leaseUntilMs":seen,"pending":[],"bindings":[],
                    "devices":[device(label, seen)]
                }
            }))
            .unwrap(),
        };
        let shown = status("Phone", 1, 10);
        assert!(shown.same_reading(&status("Phone", 2, 10)));
        assert!(!shown.same_reading(&status("Tablet", 2, 10)));
        assert!(
            !shown.same_reading(&status("Phone", 2, 11)),
            "a transfer advances"
        );
    }

    #[tokio::test]
    async fn a_late_status_cannot_restore_access_after_sign_out() {
        let (remote, engine, root) = local_account();
        let account = || ClientResult::Status {
            status: RemoteClientStatus {
                client_id: Some("old-client".into()),
                ..Default::default()
            },
        };
        // Sign out and finish a directory response in the same poll. A
        // cancellation notification alone is too late at this boundary.
        let late = remote
            .read_client_status(async {
                let _sign_out = remote.status_order.signing_out();
                remote.drafts.suspend_lists();
                Ok(account())
            })
            .await;
        let (started, ready) = tokio::sync::oneshot::channel();
        let (waiting, ()) = tokio::time::timeout(std::time::Duration::from_secs(5), async {
            tokio::join!(
                remote.read_client_status(async {
                    started.send(()).unwrap();
                    std::future::pending().await
                }),
                async {
                    ready.await.unwrap();
                    remote.sign_out().await.unwrap();
                }
            )
        })
        .await
        .expect("sign-out must interrupt a stalled reader");
        assert!(waiting.is_err());
        let completed = remote.read_client_status(async { Ok(account()) }).await;
        assert!(completed.is_ok());
        remote.sign_out().await.unwrap();
        assert!(remote.status_with_client(completed, Err).await.is_err());
        let after = remote.reader_status().await.unwrap().client;
        remote.host.shutdown();
        drop(remote);
        engine.shutdown().await;
        fs::remove_dir_all(root).unwrap();
        assert!(late.is_err(), "the reader received the previous account");
        assert!(after.client_id.is_none());
    }

    #[tokio::test]
    async fn queued_denial_still_withdraws_a_lost_approval_after_disable() {
        let (mut remote, engine, root) = local_account();
        let path = root.join("remote-host.json");
        let mut profile: serde_json::Value =
            serde_json::from_str(include_str!("host/disabled-host.json")).unwrap();
        profile["enabled"] = true.into();
        profile["approvals"] = profile["grants"].take();
        profile["grants"] = serde_json::json!([]);
        fs::write(&path, profile.to_string()).unwrap();
        remote.host = RemoteHost::new(engine.clone(), Some(&root));
        let request = RemotePairRequest {
            request_id: "saved-request".into(),
            host_id: profile["hostId"].as_str().unwrap().into(),
            client_id: profile["approvals"][0]["clientId"].as_str().unwrap().into(),
            label: "Travel phone".into(),
            scopes: vec![bytebite_code_contracts::RemoteScope::Read],
            digits: "12345678".into(),
            expires_at_ms: u64::MAX,
        };
        let denial = HostAction::Decide {
            request_id: request.request_id.clone(),
            client_id: request.client_id.clone(),
            digits: request.digits.clone(),
            approve: false,
            scopes: vec![],
            session_controls: None,
        };
        let delayed = remote.decide(request, denial);
        remote.host(HostAction::Disable).await.unwrap();
        assert!(delayed.await.is_err(), "the directory is offline");
        let after: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        remote.host.shutdown();
        drop(remote);
        engine.shutdown().await;
        fs::remove_dir_all(root).unwrap();
        assert_eq!(after["approvals"], serde_json::json!([]));
        assert_eq!(after["enabled"], false);
    }

    #[tokio::test]
    async fn forgetting_a_device_cuts_local_access_even_when_the_directory_is_unavailable() {
        for fail_save in [false, true] {
            let (mut remote, engine, root) = local_account();
            let path = root.join("remote-host.json");
            let mut profile: serde_json::Value =
                serde_json::from_str(include_str!("host/disabled-host.json")).unwrap();
            let mut staged = profile["grants"][0].clone();
            staged["clientId"] = "unconfirmed-client".into();
            staged["requestId"] = "lost-reply".into();
            profile["approvals"] = serde_json::json!([staged]);
            fs::write(&path, profile.to_string()).unwrap();
            remote.host = RemoteHost::new(engine.clone(), Some(&root));
            let saved = remote.status().await.unwrap().host;
            assert_eq!(saved.grants.len(), 1);
            let client = saved.grants[0].client_id.clone();
            let clients = vec!["unconfirmed-client".to_owned(), client.clone()];
            let forget = || remote.forget_device(client.clone(), clients.clone());
            let stale = forget();
            drop(remote.status_order.signing_out());
            assert!(matches!(stale.await, Err(error) if error == CHANGED));
            assert_eq!(remote.status().await.unwrap().host.pending_revocations, 0);

            // A blocked first save must not leave the second key connected.
            if fail_save {
                fs::remove_file(&path).unwrap();
                fs::create_dir(&path).unwrap();
            }
            // No outgoing account or network. A late acknowledgement must
            // have no staged approval left to promote after restart.
            assert!(forget().await.is_err());
            let (after, dirty) = remote.settings_status().await.unwrap();
            assert_eq!(dirty, fail_save);
            if fail_save {
                fs::remove_dir(&path).unwrap();
                remote.retry_access_save().unwrap();
            }
            let disk: serde_json::Value =
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            remote.host.shutdown();
            drop(remote);
            engine.shutdown().await;
            fs::remove_dir_all(root).unwrap();
            assert!(after.host.grants.is_empty());
            assert_eq!(after.host.pending_revocations, 2);
            assert_eq!(disk["grants"], serde_json::json!([]));
            assert_eq!(disk["approvals"], serde_json::json!([]));
            assert_eq!(disk["revocations"], serde_json::json!(clients));
        }
    }

    #[tokio::test]
    async fn disable_beats_a_permission_increase_queued_before_its_first_poll() {
        let (mut remote, engine, root) = local_account();
        let mut profile: serde_json::Value =
            serde_json::from_str(include_str!("host/disabled-host.json")).unwrap();
        let grant = &mut profile["grants"][0];
        grant.as_object_mut().unwrap().remove("sessionControls");
        let change = HostAction::SetSessionControls {
            client_id: grant["clientId"].as_str().unwrap().to_owned(),
            request_id: grant["requestId"].as_str().unwrap().to_owned(),
            allow: true,
        };
        profile["enabled"] = true.into();
        fs::write(root.join("remote-host.json"), profile.to_string()).unwrap();
        // Open only the saved host state. Never start the network or keyring.
        remote.host = RemoteHost::new(engine.clone(), Some(&root));
        let delayed = remote.host(change.clone());
        remote.host(HostAction::Disable).await.unwrap();
        let outcome = delayed.await;
        // A new attempt must also fail while this host is off, for a
        // different reason than the invalidated, pre-Disable request.
        let offline = remote.host(change).await;
        let saved = serde_json::from_slice::<serde_json::Value>(
            &fs::read(root.join("remote-host.json")).unwrap(),
        )
        .unwrap();
        remote.host.shutdown();
        drop(remote);
        engine.shutdown().await;
        fs::remove_dir_all(root).unwrap();
        assert!(outcome.is_err());
        assert!(offline.is_err());
        assert_ne!(outcome, offline);
        assert_eq!(saved["enabled"], false);
        assert!(saved["grants"][0]["sessionControls"].is_null());
    }

    #[tokio::test]
    async fn no_account_means_no_implicit_access_or_unvalidated_gateway() {
        let (remote, engine, root) = local_account();
        let peer = devices::test_peer();
        let mut unavailable = remote.clone();
        unavailable.client = None;
        // A failed read blocks access without masquerading as a signed-out
        // client. A successfully read empty account really does end access.
        assert_eq!(unavailable.reader_cursor(&peer).await, Ok(None));
        assert!(unavailable.cursor(&peer).await.is_err());
        assert!(unavailable.status().await.is_ok());
        drop(unavailable);
        assert_eq!(remote.reader_cursor(&peer).await, Err(AccessChange::Grant));
        assert!(remote.host(HostAction::Allow).await.is_err());
        assert!(remote.client(ClientAction::Join).await.is_err());
        let result = remote
            .client(ClientAction::Enable {
                origin: "invalid address".into(),
                label: "Desktop".into(),
                username: "test".into(),
                password: "private test value".into(),
                register: false,
            })
            .await;
        assert!(matches!(result, Err(message) if !message.contains("private test value")));
        assert!(!root.join("remote-host.json").exists());
        assert!(!root.join("remote-client.json").exists());
        remote.host(HostAction::Disable).await.unwrap();
        remote.sign_out().await.unwrap();
        remote.host.shutdown();
        drop(remote);
        engine.shutdown().await;
        fs::remove_dir_all(root).unwrap();
    }
}
