//! Local consent and membership are independent. Cutting local access never
//! waits for the directory, relay, credential service or another network call.
use super::{
    access::{now_ms, verified_pairing},
    directory::{Companion, DENIED, Directory, Membership, OFFLINE, label_of, sync_snapshot},
    local_relay,
    peer::{self, Hub},
    profile::{self, Profile, Store},
};
use bytebite_code_contracts::{
    RemoteDirectoryCall as Call, RemoteDirectoryReply as Reply,
    RemoteDirectorySnapshot as Snapshot, RemoteGrant, RemoteHostAction as Action,
    RemoteHostMode as Mode, RemoteHostResult as Outcome, RemoteHostStatus as Status,
    RemotePairRequest, RemoteScope,
};
use bytebite_code_engine::Engine;
use iroh::SecretKey;
use std::{
    path::Path,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::sync::{Mutex as AsyncMutex, Notify, watch};
use zeroize::Zeroizing;

const CHANGED: &str = "Remote access changed. Check the current settings.";
const EXPIRED: &str = "That request expired or changed. Connect again from the other device.";
const ALREADY_APPROVED: &str =
    "This request was already approved. Use Stop access in Your devices to disconnect it.";
const UNAVAILABLE: &str = "Remote access cannot start without a private data directory.";
const INTERVAL: Duration = Duration::from_secs(4);
/// The longest time between two upkeep passes under a lease. Longer than the
/// interval of the directory reads, which already wake the pass while the
/// lease is healthy.
const UPKEEP: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub struct RemoteHost(Arc<Owner>);

struct Owner {
    store: Option<Store>,
    engine: Engine,
    state: Mutex<State>,
    requests: watch::Receiver<Vec<RemotePairRequest>>,
    // A shared counter lets the UI capture the current generation without
    // contending with a status read or an in-progress profile write.
    generation: Arc<AtomicU64>,
    enrollment: AsyncMutex<()>,
}

#[derive(Default)]
struct State {
    profile: Option<Profile>,
    pending_access_write: bool,
    requests: watch::Sender<Vec<RemotePairRequest>>,
    live: Option<Arc<Live>>,
    message: Option<String>,
    generation: Arc<AtomicU64>,
    closed: bool,
}

pub(super) struct Live {
    pub hub: Arc<Hub>,
    pub directory: Directory,
    pub account: String,
    pub host_id: String,
    pub key: SecretKey,
    label: String,
    membership: Mutex<Option<Membership>>,
    sync: AsyncMutex<()>,
    lease: watch::Sender<u64>,
    bound: AtomicBool,
    fresh: AtomicBool,
    wake: Notify,
    revocations: Notify,
    stop: watch::Sender<bool>,
}

impl Live {
    fn new(
        engine: Engine,
        p: &Profile,
        key: SecretKey,
        member: Option<Membership>,
    ) -> Result<Arc<Self>, String> {
        Ok(Arc::new(Self {
            hub: Hub::new(engine, p),
            directory: Directory::new(&p.origin)?,
            account: p.account_id.clone(),
            host_id: p.host_id.clone(),
            key,
            label: p.label.clone(),
            membership: Mutex::new(member),
            sync: AsyncMutex::new(()),
            lease: watch::channel(0u64).0,
            bound: AtomicBool::new(false),
            fresh: AtomicBool::new(false),
            wake: Notify::new(),
            revocations: Notify::new(),
            stop: watch::channel(false).0,
        }))
    }
    fn end(&self) {
        self.stop.send_replace(true);
        self.hub.shutdown();
    }
    pub fn token(&self) -> Result<Zeroizing<String>, String> {
        self.membership
            .lock()
            .map_err(|_| CHANGED)?
            .as_ref()
            .map(|m| m.token.clone())
            .ok_or_else(|| OFFLINE.into())
    }
    fn snapshot(&self) -> Option<Snapshot> {
        self.membership
            .lock()
            .ok()?
            .as_ref()
            .map(|m| m.snapshot.clone())
    }
    fn online(&self) -> bool {
        self.bound.load(Ordering::Acquire) && self.fresh.load(Ordering::Acquire) && self.hub.valid()
    }
    pub async fn call(&self, call: Call) -> Result<Reply, String> {
        let token = self.token()?;
        self.directory.call(Some(&token), call).await
    }
    async fn update(&self, host: &RemoteHost) -> Result<Membership, String> {
        if let Some(snapshot) = self.snapshot()
            && snapshot.lease_until_ms > now_ms() + 25_000
            && let Ok(token) = self.token()
        {
            let result = self.directory.call(Some(&token), Call::Sync).await;
            if let Some(snapshot) = sync_snapshot(result, || {
                self.fresh.store(false, Ordering::Release);
                self.hub.disconnect();
                host.pairings_changed();
                Ok(())
            })? && snapshot.account_id == self.account
            {
                return Ok(Membership { token, snapshot });
            }
        }
        self.directory
            .prove(&self.key, &self.account, &self.label, None)
            .await
    }
}

enum Resume {
    Restore,
    Explicit,
    Guarded(u64),
}

impl State {
    fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    fn resume_profile(&self, request: Resume) -> Result<(Profile, u64), String> {
        if self.closed
            || self.live.is_some()
            || matches!(request, Resume::Guarded(g) if g != self.generation())
        {
            return Err(CHANGED.into());
        }
        let profile = self.profile.as_ref().ok_or(CHANGED)?;
        // Restore cannot opt back in. Snapshot consent and generation together.
        if matches!(request, Resume::Restore) && !profile.enabled {
            return Err(CHANGED.into());
        }
        Ok((profile.clone(), self.generation()))
    }

    fn disable(&mut self, store: Option<&Store>) -> Result<Option<Arc<Live>>, String> {
        self.generation.fetch_add(1, Ordering::Release);
        let live = self.live.take();
        if let Some(l) = &live {
            l.end();
        }
        self.publish_requests();
        self.message = None;
        if let Some(p) = self.profile.as_mut() {
            p.enabled = false;
            self.pending_access_write = true;
            self.save_pending_access(store)?;
        }
        Ok(live)
    }

    fn current(&self, live: &Arc<Live>) -> bool {
        !self.closed && self.live.as_ref().is_some_and(|l| Arc::ptr_eq(l, live))
    }
    fn online(&self) -> Result<Arc<Live>, String> {
        self.live
            .as_ref()
            .filter(|l| l.online())
            .cloned()
            .ok_or_else(|| OFFLINE.into())
    }

    // A lost reply can leave local consent waiting for a directory refresh.
    // Withdraw it under the same state lock as refresh, before checking the
    // lease or waiting for the network. Disable must save the withdrawal too.
    fn begin_decision(
        &mut self,
        store: Option<&Store>,
        client: &str,
        request: &str,
        approve: bool,
    ) -> Result<Arc<Live>, String> {
        if !approve {
            let profile = self.profile.as_mut().ok_or(CHANGED)?;
            // Keep local denial effective even on a disk error. A retry
            // must still flush the change after the receipt is gone.
            self.pending_access_write |= profile.withdraw_approval(client, request);
            self.save_pending_access(store)?;
            let profile = self.profile.as_ref().ok_or(CHANGED)?;
            if profile
                .grants
                .iter()
                .any(|grant| grant.client_id == client && grant.request_id == request)
            {
                return Err(ALREADY_APPROVED.into());
            }
        }
        self.online()
    }

    // Failed writes never restore access in memory. Keep a retry independent
    // of the original card, which disappears as soon as access is cut.
    fn save_pending_access(&mut self, store: Option<&Store>) -> Result<(), String> {
        if self.pending_access_write {
            let profile = self.profile.as_ref().ok_or(CHANGED)?;
            store
                .ok_or(UNAVAILABLE)?
                .save(profile)
                .map_err(|_| RemoteHost::UNSAVED_ACCESS)?;
            self.pending_access_write = false;
        }
        Ok(())
    }

    fn revoke(&mut self, client: &str, store: Option<&Store>) -> Result<(), String> {
        if let Some(live) = &self.live {
            live.hub.revoke(client);
            live.wake.notify_one();
        }
        let p = self.profile.as_mut().ok_or(CHANGED)?;
        if p.grants
            .iter()
            .chain(&p.approvals)
            .any(|g| g.client_id == client)
        {
            p.approvals.retain(|g| g.client_id != client);
            p.grants.retain(|g| g.client_id != client);
            if !p.revocations.iter().any(|v| v == client) {
                p.revocations.push(client.to_owned());
                // The next snapshot may fail to save. Let the live worker
                // use its current lease without waiting for that write.
                if let Some(live) = &self.live {
                    live.revocations.notify_one();
                }
            }
            self.pending_access_write = true;
        }
        self.save_pending_access(store)
    }

    /// A failed directory sync can follow a successful atomic replacement.
    /// Restore the last authorized profile, or keep it pending for Retry.
    fn save_increase(&mut self, store: &Store, next: &Profile) -> Result<(), String> {
        if let Err(error) = store.save(next) {
            self.pending_access_write = true;
            self.save_pending_access(Some(store))?;
            return Err(error);
        }
        self.pending_access_write = false;
        Ok(())
    }

    fn set_session_controls(
        &mut self,
        store: Option<&Store>,
        generation: u64,
        client: &str,
        request: &str,
        allow: bool,
    ) -> Result<(), String> {
        if self.closed || self.generation() != generation {
            return Err(CHANGED.into());
        }
        let mut next = self.profile.clone().ok_or(CHANGED)?;
        if !change_session_controls(&mut next, client, request, allow)? {
            return self.save_pending_access(store);
        }
        // Persist increases before publishing them. Withdrawals have to
        // reach an existing connection even if the disk is unavailable.
        if allow {
            self.save_increase(store.ok_or(UNAVAILABLE)?, &next)?;
        }
        if let Some(live) = self.live.as_ref()
            && let Some(snapshot) = live.snapshot()
        {
            // Only affected links renegotiate. Keep the grant and drafts.
            live.hub.update_grants(&next, &snapshot);
        }
        self.profile = Some(next);
        self.pending_access_write = !allow;
        self.save_pending_access(store)
    }

    fn reconcile_directory(
        &mut self,
        store: &Store,
        snapshot: &Snapshot,
        revoke: impl FnMut(&str),
    ) -> Result<(), String> {
        let profile = self.profile.as_mut().ok_or(CHANGED)?;
        // Reconciliation removes access in memory even if persistence fails.
        // A repeated snapshot will not report those removals a second time.
        self.pending_access_write |= profile.reconcile(snapshot, revoke);
        let old_label = label_of(snapshot, &profile.host_id)
            .filter(|label| *label != profile.label)
            .map(|label| std::mem::replace(&mut profile.label, label.to_owned()));
        if self.pending_access_write || old_label.is_some() {
            if let Err(error) = store.save(profile) {
                if let Some(label) = old_label {
                    profile.label = label;
                }
                return Err(error);
            }
            self.pending_access_write = false;
        }
        Ok(())
    }

    // Publish only the verified, actionable requests. The UI never needs to
    // refresh the client directory or keep a host status poll alive for this.
    fn publish_requests(&self) {
        let membership = self
            .live
            .as_ref()
            .filter(|live| live.online())
            .and_then(|live| live.membership.lock().ok());
        let pending = membership
            .as_deref()
            .and_then(Option::as_ref)
            .map_or(&[][..], |m| m.snapshot.pending.as_slice());
        self.update_requests(pending);
    }

    fn verified_requests(&self, pending: &[RemotePairRequest]) -> Vec<RemotePairRequest> {
        let Some(profile) = self.profile.as_ref().filter(|p| p.enabled) else {
            return Vec::new();
        };
        pending
            .iter()
            .filter(|r| verified_pairing(r, &profile.host_id))
            .cloned()
            .collect()
    }

    fn update_requests(&self, pending: &[RemotePairRequest]) {
        let next = self.verified_requests(pending);
        self.requests.send_if_modified(|current| {
            if *current == next {
                return false;
            }
            *current = next;
            true
        });
    }

    fn status(&self) -> Status {
        let profile = self.profile.as_ref();
        let live = self.live.as_ref();
        let snapshot = live.and_then(|l| l.snapshot());
        let mode = if !profile.is_some_and(|p| p.enabled) {
            Mode::Off
        } else if live.is_some_and(|v| v.online()) {
            Mode::Online
        } else if self.message.is_some() {
            Mode::Unavailable
        } else {
            Mode::Connecting
        };
        let pending = if matches!(mode, Mode::Online) {
            snapshot
                .as_ref()
                .map(|s| self.verified_requests(&s.pending))
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        Status {
            // Clients using only the host status also need the warning
            // after Disable, when no directory refresh will retry the save.
            message: if matches!(mode, Mode::Off) && self.pending_access_write {
                Some(RemoteHost::UNSAVED_ACCESS.into())
            } else {
                self.message.clone()
            },
            mode,
            origin: profile.map(|p| p.origin.clone()),
            label: profile.map(|p| p.label.clone()),
            username: profile.map(|p| p.username.clone()),
            host_id: profile.map(|p| p.host_id.clone()),
            grants: profile.map(|p| p.grants.clone()).unwrap_or_default(),
            connected: live.map(|l| l.hub.connected()).unwrap_or_default(),
            devices: snapshot.map(|s| s.devices).unwrap_or_default(),
            pending,
            activity: live.map(|l| l.hub.io.activity()).unwrap_or_default(),
            pending_revocations: profile.map_or(0, |p| p.revocations.len() as u32),
        }
    }
}

impl RemoteHost {
    pub const UNSAVED_ACCESS: &str =
        "Access changed only for this run. Retry saving before restarting.";

    pub fn new(engine: Engine, folder: Option<&Path>) -> Self {
        let store = folder.map(Store::new);
        let state = match store
            .as_ref()
            .ok_or_else(|| UNAVAILABLE.to_owned())
            .and_then(Store::load)
        {
            Ok(profile) => State {
                profile,
                ..Default::default()
            },
            Err(message) => State {
                message: Some(message),
                ..Default::default()
            },
        };
        Self(Arc::new(Owner {
            store,
            engine,
            generation: state.generation.clone(),
            requests: state.requests.subscribe(),
            state: Mutex::new(state),
            enrollment: AsyncMutex::new(()),
        }))
    }
    pub fn pairing_requests(&self) -> watch::Receiver<Vec<RemotePairRequest>> {
        self.0.requests.clone()
    }

    fn pairings_changed(&self) {
        if let Ok(state) = self.state() {
            state.publish_requests();
        }
    }

    fn state(&self) -> Result<MutexGuard<'_, State>, String> {
        self.0.state.lock().map_err(|_| CHANGED.into())
    }
    fn state_at(&self, expected: Option<u64>) -> Result<MutexGuard<'_, State>, String> {
        let state = self.state()?;
        if expected.is_some_and(|generation| generation != state.generation()) {
            return Err(CHANGED.into());
        }
        Ok(state)
    }
    fn store(&self) -> Result<&Store, String> {
        self.0.store.as_ref().ok_or_else(|| UNAVAILABLE.into())
    }

    pub async fn restore(&self) {
        if let Ok(state) = self.state()
            && !state.profile.as_ref().is_some_and(|p| p.enabled)
        {
            return;
        }
        if let Err(message) = self.resume(Resume::Restore).await
            && let Ok(mut state) = self.state()
            && state.profile.as_ref().is_some_and(|p| p.enabled)
            && state.live.is_none()
        {
            state.message = Some(message);
        }
    }
    pub fn has_live_work(&self) -> bool {
        self.state().map_or(true, |s| {
            s.live.as_ref().is_some_and(|l| l.hub.io.has_live_work())
        })
    }
    pub fn shutdown(&self) {
        if let Ok(mut state) = self.state() {
            state.closed = true;
            state.generation.fetch_add(1, Ordering::Release);
            if let Some(live) = state.live.take() {
                live.end();
            }
            state.publish_requests();
        }
    }
    /// Bind permission increases to the current host before dispatch to a
    /// worker. Disable may finish before the future is polled even once.
    /// The UI thread must never wait for profile I/O to take this snapshot.
    pub fn queued_action(
        &self,
        action: Action,
        client: Option<super::RemoteClient>,
    ) -> impl Future<Output = Result<Outcome, String>> + Send + 'static + use<> {
        let expected = match action {
            Action::Allow
            | Action::Resume
            | Action::SetSessionControls { allow: true, .. }
            | Action::Decide { approve: true, .. } => {
                Some(self.0.generation.load(Ordering::Acquire))
            }
            _ => None,
        };
        let host = self.clone();
        async move {
            match action {
                Action::Allow => {
                    host.allow_at(client.as_ref().ok_or(UNAVAILABLE)?, expected)
                        .await
                }
                action => host.action_at(action, expected, None).await,
            }
        }
    }

    pub async fn action(&self, action: Action) -> Result<Outcome, String> {
        self.action_at(action, None, None).await
    }

    /// Bind a desktop decision to the complete prompt shown to the owner.
    /// Check it again after taking the directory lock, before saving consent.
    pub fn queued_decision(
        &self,
        request: RemotePairRequest,
        action: Action,
    ) -> impl Future<Output = Result<Outcome, String>> + Send + 'static + use<> {
        let host = self.clone();
        // Disable invalidates permission increases. A denial still has to
        // withdraw the exact local receipt left by an earlier lost reply.
        let expected = matches!(action, Action::Decide { approve: true, .. })
            .then(|| self.0.generation.load(Ordering::Acquire));
        async move {
            if !matches!(&action, Action::Decide {request_id, client_id, digits, ..}
                if request_id == &request.request_id && client_id == &request.client_id && digits == &request.digits)
            {
                return Err(CHANGED.into());
            }
            host.action_at(action, expected, Some(request)).await
        }
    }

    async fn action_at(
        &self,
        action: Action,
        expected: Option<u64>,
        reviewed: Option<RemotePairRequest>,
    ) -> Result<Outcome, String> {
        match action {
            Action::Status => Ok(Outcome::Status {
                status: Box::new(self.state()?.status()),
            }),
            // Needs this computer's sign-in: see `allow`.
            Action::Allow => Err(CHANGED.into()),
            Action::Resume => {
                self.resume(expected.map_or(Resume::Explicit, Resume::Guarded))
                    .await
            }
            Action::Disable => {
                self.disable(false)?;
                Ok(Outcome::Ok)
            }
            Action::SignOut => self.sign_out().await,
            Action::Revoke { client_id } => {
                self.state()?.revoke(&client_id, self.0.store.as_ref())?;
                Ok(Outcome::Ok)
            }
            Action::StopActivity { id } => {
                let live = self.state()?.live.clone().ok_or(CHANGED)?;
                live.hub.io.stop(&id);
                Ok(Outcome::Ok)
            }
            Action::Decide {
                request_id,
                client_id,
                digits,
                approve,
                scopes,
                session_controls,
            } => {
                let live = self.state_at(expected)?.begin_decision(
                    self.0.store.as_ref(),
                    &client_id,
                    &request_id,
                    approve,
                )?;
                let _sync = live.sync.lock().await;
                let request = live
                    .snapshot()
                    .and_then(|s| {
                        s.pending.into_iter().find(|p| {
                            p.client_id == client_id
                                && p.request_id == request_id
                                && p.digits == digits
                                && reviewed.as_ref().is_none_or(|shown| p == shown)
                                && verified_pairing(p, &live.host_id)
                        })
                    })
                    .ok_or(EXPIRED)?;
                if approve
                    && (!RemoteScope::valid_set(&scopes)
                        || scopes.iter().any(|v| !request.scopes.contains(v)))
                {
                    return Err(EXPIRED.into());
                }
                let controls = if approve {
                    approved_session_controls(&scopes, session_controls)?
                } else {
                    None
                };
                {
                    let mut state = self.state()?;
                    if !state.current(&live) || (approve && !live.online()) {
                        return Err(CHANGED.into());
                    }
                    if approve {
                        let mut p = state.profile.clone().ok_or(CHANGED)?;
                        if p.revocations.contains(&client_id) {
                            return Err(CHANGED.into());
                        }
                        p.stage(RemoteGrant {
                            client_id,
                            request_id: request_id.clone(),
                            label: request.label,
                            scopes: scopes.clone(),
                            session_controls: controls,
                        });
                        state.save_increase(self.store()?, &p)?;
                        state.profile = Some(p);
                    }
                }
                let accepted = live
                    .call(Call::Decide {
                        request_id: request_id.clone(),
                        approve,
                        scopes,
                    })
                    .await;
                // Also reconcile when the directory acted but its response was lost.
                live.wake.notify_one();
                if approve && accepted.is_err() {
                    return Err("Could not confirm approval. Access may have changed. Check Your devices before trying again.".into());
                }
                if !matches!(accepted?, Reply::Ok) || !self.state()?.current(&live) {
                    return Err(CHANGED.into());
                }
                if let Ok(mut membership) = live.membership.lock()
                    && let Some(m) = membership.as_mut()
                {
                    m.snapshot.pending.retain(|v| v.request_id != request_id);
                }
                self.pairings_changed();
                live.wake.notify_one();
                Ok(Outcome::Ok)
            }
            Action::SetSessionControls {
                client_id,
                request_id,
                allow,
            } => {
                // A local withdrawal takes a single state lock, even when
                // Disable races it. Only an increase waits for a live lease.
                let live = if allow {
                    Some(self.state_at(expected)?.online()?)
                } else {
                    None
                };
                let _sync = if let Some(live) = &live {
                    Some(live.sync.lock().await)
                } else {
                    None
                };
                let mut state = self.state()?;
                if let Some(live) = &live
                    && (!state.current(live)
                        || !live.online()
                        || !live.snapshot().is_some_and(|snapshot| {
                            snapshot.devices.iter().any(|key| {
                                key.endpoint_id == client_id
                                    && key.role == bytebite_code_contracts::RemoteRole::Client
                                    && !key.suspended
                            })
                        }))
                {
                    return Err(CHANGED.into());
                }
                let generation = expected.unwrap_or_else(|| state.generation());
                state.set_session_controls(
                    self.0.store.as_ref(),
                    generation,
                    &client_id,
                    &request_id,
                    allow,
                )?;
                Ok(Outcome::Ok)
            }
        }
    }

    /// Accept connections under this computer's sign-in. A key that signed in
    /// separately before keeps its pairings and joins the same device.
    pub async fn allow(&self, client: &super::RemoteClient) -> Result<Outcome, String> {
        self.allow_at(client, None).await
    }

    async fn allow_at(
        &self,
        client: &super::RemoteClient,
        expected: Option<u64>,
    ) -> Result<Outcome, String> {
        let store = self.store()?;
        let lock = self.0.enrollment.try_lock().map_err(|_| CHANGED)?;
        let (existing, live, generation) = {
            let state = self.state_at(expected)?;
            if state.closed {
                return Err(CHANGED.into());
            }
            (
                state.profile.clone(),
                state.live.clone(),
                state.generation(),
            )
        };
        let sign_in = client.companion().await?;
        let directory = sign_in.directory;
        let account = sign_in.account_id;
        if let Some(profile) = existing {
            if profile.origin != directory.origin || profile.account_id != account {
                return Err("This computer accepts connections for another account. Sign out, then sign in again.".into());
            }
            let key = match &live {
                Some(live) => live.key.clone(),
                None => profile::read_key(profile.host_id.clone()).await?,
            };
            directory
                .prove(&key, &account, &sign_in.label, Some(&sign_in.token))
                .await?;
            if let Some(live) = live {
                live.wake.notify_one();
                return Ok(Outcome::Ok);
            }
            drop(lock);
            return self.resume(Resume::Guarded(generation)).await;
        }
        let key = profile::create_key().await?;
        let host_id = key.public().to_string();
        let mut acquired = None;
        let enabled = async {
            let member = directory
                .prove(&key, &account, &sign_in.label, Some(&sign_in.token))
                .await?;
            acquired = Some(member.token.clone());
            let profile = Profile {
                version: 1,
                origin: directory.origin.clone(),
                account_id: account,
                username: member.snapshot.username.clone(),
                label: sign_in.label,
                host_id: host_id.clone(),
                enabled: true,
                grants: Vec::new(),
                approvals: Vec::new(),
                revocations: Vec::new(),
            };
            let live = Live::new(self.0.engine.clone(), &profile, key, Some(member))?;
            let mut state = self.state()?;
            if generation != state.generation() || state.closed || state.profile.is_some() {
                return Err(CHANGED.to_owned());
            }
            store.save(&profile)?;
            self.start(&mut state, profile, live);
            Ok(Outcome::Ok)
        }
        .await;
        if enabled.is_err() {
            if let Some(token) = acquired {
                let _ = tokio::time::timeout(
                    Duration::from_secs(3),
                    directory.call(
                        Some(&token),
                        Call::Forget {
                            endpoint_id: host_id.clone(),
                        },
                    ),
                )
                .await;
            }
            let _ = profile::erase_key(host_id).await;
        }
        enabled
    }

    /// Works while access is off too: proving the saved key accepts nobody.
    pub(super) async fn companion(&self) -> Result<Companion, String> {
        let (profile, live) = {
            let state = self.state()?;
            (state.profile.clone().ok_or(CHANGED)?, state.online().ok())
        };
        if let Some(live) = live {
            return live
                .directory
                .companion(&live.token()?, &profile.label)
                .await;
        }
        let directory = Directory::new(&profile.origin)?;
        let key = profile::read_key(profile.host_id.clone()).await?;
        let member = directory
            .prove(&key, &profile.account_id, &profile.label, None)
            .await?;
        directory.companion(&member.token, &profile.label).await
    }

    async fn resume(&self, request: Resume) -> Result<Outcome, String> {
        let _lock = self.0.enrollment.try_lock().map_err(|_| CHANGED)?;
        let (mut profile, generation) = self.state()?.resume_profile(request)?;
        let key = profile::read_key(profile.host_id.clone()).await?;
        profile.enabled = true;
        let live = Live::new(self.0.engine.clone(), &profile, key, None)?;
        let mut state = self.state()?;
        if state.closed || state.generation() != generation {
            return Err(CHANGED.into());
        }
        // Reconcile local removals made while the keyring was locked.
        let mut latest = state.profile.clone().ok_or(CHANGED)?;
        latest.enabled = true;
        state.save_increase(self.store()?, &latest)?;
        self.start(&mut state, latest, live);
        Ok(Outcome::Ok)
    }
    fn start(&self, state: &mut State, profile: Profile, live: Arc<Live>) {
        state.message = None;
        state.pending_access_write = false;
        state.live = Some(live.clone());
        state.profile = Some(profile);
        let host = self.clone();
        tokio::spawn(async move {
            host.run(live).await;
        });
    }

    fn disable(&self, forget: bool) -> Result<(Option<Profile>, Option<Arc<Live>>), String> {
        let mut state = self.state()?;
        let live = state.disable(self.0.store.as_ref())?;
        if forget {
            self.store()?.forget()?;
            Ok((state.profile.take(), live))
        } else {
            Ok((None, live))
        }
    }
    async fn sign_out(&self) -> Result<Outcome, String> {
        let (profile, live) = self.disable(true)?;
        if let Some(p) = profile {
            let forget = async {
                let directory = Directory::new(&p.origin)?;
                let call = Call::Forget {
                    endpoint_id: p.host_id.clone(),
                };
                if let Some(live) = &live
                    && matches!(live.call(call.clone()).await, Ok(Reply::Ok))
                {
                    return Ok::<(), String>(());
                }
                // Remote may have been switched off before signing out.
                let key = if let Some(live) = &live {
                    live.key.clone()
                } else {
                    profile::read_key(p.host_id.clone()).await?
                };
                let member = directory.prove(&key, &p.account_id, &p.label, None).await?;
                match directory.call(Some(&member.token), call).await? {
                    Reply::Ok => Ok(()),
                    _ => Err(CHANGED.into()),
                }
            };
            let confirmed = matches!(
                tokio::time::timeout(Duration::from_secs(8), forget).await,
                Ok(Ok(()))
            );
            profile::erase_key(p.host_id).await?;
            if !confirmed {
                return Err("Signed out locally. The server could not confirm removal. Check Account and devices on another device.".into());
            }
        }
        Ok(Outcome::Ok)
    }

    pub fn has_unsaved_access(&self) -> Result<bool, String> {
        Ok(self.state()?.pending_access_write)
    }

    /// Retry only the current profile. A stale UI action cannot replay an old grant.
    pub fn retry_access_save(&self) -> Result<(), String> {
        self.state()?.save_pending_access(self.0.store.as_ref())
    }
}

impl RemoteHost {
    async fn run(self, live: Arc<Live>) {
        let mut stop = live.stop.subscribe();
        if *stop.borrow() {
            return;
        }
        tokio::select! {
            _=stop.changed()=>{},
            _=self.synchronize(&live)=>{},
            _=self.retry_revocations(&live)=>{},
            _=self.transport(&live)=>{},
            _=self.maintenance(&live)=>{},
            _=self.events(&live)=>{},
        }
        live.end();
        self.set_bound(&live, false);
    }

    fn set_bound(&self, live: &Live, online: bool) {
        if live.bound.swap(online, Ordering::AcqRel) != online {
            self.pairings_changed();
        }
    }

    async fn maintenance(&self, live: &Arc<Live>) {
        let mut lease = live.lease.subscribe();
        loop {
            let leased = live.hub.leased();
            if leased.is_none() {
                live.hub.disconnect();
                if !self.0.requests.borrow().is_empty() {
                    self.pairings_changed();
                }
            }
            live.hub.io.expire();
            // Wait for the exact end of the lease, or for its renewal. The cap
            // also bounds a suspended or changed clock and idle terminals.
            // Without a lease nobody is connected: only a renewal, or the end
            // of something left open, needs another pass. Windows terminals
            // are also asked there whether their shell exited; a file left
            // open has nothing to ask.
            let wait = match leased {
                Some(left) => Some(left.min(UPKEEP)),
                None => live.hub.io.next_expiry().map(|left| {
                    let open = || live.hub.io.activity();
                    if cfg!(windows) && open().iter().any(|item| item.kind == "terminal") {
                        left.min(UPKEEP)
                    } else {
                        left
                    }
                }),
            };
            tokio::select! {
                _=async {
                    match wait {
                        Some(wait) => tokio::time::sleep(wait).await,
                        None => std::future::pending().await,
                    }
                }=>{},
                _=lease.changed()=>{}
            }
        }
    }
    async fn transport(&self, live: &Arc<Live>) {
        let origin = &live.directory.origin;
        let Ok(public) = peer::relay(origin, &live.account) else {
            self.problem(live, "Invalid gateway address.".into());
            return;
        };
        let mut failed = None;
        let mut lease = live.lease.subscribe();
        loop {
            if !await_leased(|| live.hub.valid(), &mut lease).await {
                return;
            }
            let observed = local_relay::discover(origin, &live.account).await;
            if observed != failed {
                failed = None;
            }
            let local = observed.is_some() && failed.is_none();
            let relay = observed
                .clone()
                .filter(|_| local)
                .unwrap_or_else(|| public.clone());
            match peer::bind(live.key.clone(), relay).await {
                Ok(ep) => {
                    let accept = live.hub.clone().accept(ep.socket.clone());
                    let monitor = async {
                        let mut monitor = local_relay::Monitor::default();
                        loop {
                            let online =
                                tokio::time::timeout(Duration::from_secs(2), ep.socket.online())
                                    .await
                                    .is_ok();
                            self.set_bound(live, online);
                            if !online {
                                self.problem(live, "Cannot reach the encrypted relay.".into());
                            } else if local_relay::supported(origin) {
                                let wait = monitor.wait(!live.hub.connected().is_empty());
                                tokio::select! {
                                    _=tokio::time::sleep(wait)=>{},
                                    _=peer::relay_lost(&ep.socket)=>{}
                                }
                            } else {
                                peer::relay_lost(&ep.socket).await;
                            }
                            let latest = local_relay::discover(origin, &live.account).await;
                            if monitor.rebind(&observed, &latest, local, online) {
                                break;
                            }
                        }
                    };
                    let rotate = tokio::select! {_=accept=>false,_=monitor=>true};
                    self.set_bound(live, false);
                    live.hub.rebind();
                    ep.socket.close().await;
                    if rotate {
                        if local {
                            failed = observed;
                        }
                        continue;
                    }
                }
                Err(_) if local => {
                    failed = observed;
                    continue;
                }
                Err(message) => self.problem(live, message),
            }
            self.set_bound(live, false);
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    }
    fn problem(&self, live: &Arc<Live>, message: String) {
        if let Ok(mut state) = self.state()
            && state.current(live)
        {
            state.message = Some(message);
        }
    }

    async fn synchronize(&self, live: &Arc<Live>) {
        let mut delay = INTERVAL;
        loop {
            let result = {
                let _guard = live.sync.lock().await;
                self.refresh(live).await
            };
            match result {
                Ok(()) => delay = INTERVAL,
                Err(message) => {
                    live.fresh.store(false, Ordering::Release);
                    self.pairings_changed();
                    // Definitive denials cut off the channel even during a
                    // valid lease. A temporary partition cannot extend it.
                    if message == DENIED {
                        live.hub.pause();
                    }
                    self.problem(live, message);
                    delay = (delay * 2).min(Duration::from_secs(30));
                }
            }
            tokio::select! {_=tokio::time::sleep(delay)=>{},_=live.wake.notified()=>{}}
        }
    }

    async fn refresh(&self, live: &Arc<Live>) -> Result<(), String> {
        let member = live.update(self).await?;
        let mut state = self.state()?;
        if !state.current(live) {
            return Err(CHANGED.into());
        }
        state.reconcile_directory(self.store()?, &member.snapshot, |client| {
            live.hub.revoke(client)
        })?;
        let profile = state.profile.as_ref().ok_or(CHANGED)?;
        live.hub.sync(profile, &member.snapshot);
        *live.membership.lock().map_err(|_| CHANGED)? = Some(member);
        live.fresh.store(true, Ordering::Release);
        state.publish_requests();
        live.lease
            .send_modify(|value| *value = value.wrapping_add(1));
        if !profile.revocations.is_empty() {
            live.revocations.notify_one();
        }
        if live.bound.load(Ordering::Acquire) {
            state.message = None;
        }
        Ok(())
    }

    // A slow revoke must never delay the next lease check. Serialize retries
    // independently, using the latest token and retaining unacknowledged IDs.
    async fn retry_revocations(&self, live: &Arc<Live>) {
        loop {
            live.revocations.notified().await;
            let pending = {
                let Ok(state) = self.state() else { continue };
                if !state.current(live) {
                    continue;
                }
                let Some(profile) = &state.profile else {
                    continue;
                };
                profile.revocations.clone()
            };
            for client_id in pending {
                if !live.fresh.load(Ordering::Acquire) {
                    break;
                }
                let call = Call::Revoke {
                    client_id: client_id.clone(),
                };
                if matches!(live.call(call).await, Ok(Reply::Ok))
                    && let Err(message) = self.acknowledge(live, &client_id)
                {
                    self.problem(live, message);
                }
            }
        }
    }

    fn acknowledge(&self, live: &Arc<Live>, client_id: &str) -> Result<(), String> {
        let mut state = self.state()?;
        if !state.current(live) {
            return Err(CHANGED.into());
        }
        let profile = state.profile.as_mut().ok_or(CHANGED)?;
        acknowledge_revocation(self.store()?, profile, client_id)?;
        state.pending_access_write = false;
        Ok(())
    }

    fn can_notify(&self, live: &Arc<Live>, grant: &RemoteGrant) -> bool {
        if !live.hub.valid() {
            return false;
        }
        let Ok(state) = self.state() else {
            return false;
        };
        state.current(live)
            && state
                .profile
                .as_ref()
                .is_some_and(|profile| grant_notifiable(profile, grant))
    }

    async fn events(&self, live: &Arc<Live>) {
        use tokio::sync::broadcast::error::RecvError;
        let subscribe = || {
            let sub = self.0.engine.subscribe();
            live.hub.resync(&sub.snapshot.provider_updates);
            (
                sub.events,
                super::changes::LocalChats::from_sessions(sub.snapshot.sessions),
            )
        };
        let (mut events, mut local_chats) = subscribe();
        let mut counters = super::usage::Counters::enabled(&live.host_id);
        let (reports, latest) = watch::channel(None);
        let publisher = super::usage::publish(live, latest);
        tokio::pin!(publisher);
        let mut deliveries = tokio::task::JoinSet::new();
        loop {
            tokio::select! {
                _=&mut publisher=>break,
                Some(_)=deliveries.join_next()=>{},
                event=events.recv()=>match event{
                    Ok(event)=>{
                        if local_chats.observe(&event.update) {continue;}
                        live.hub.notify(&event.update);
                        if let Some(report) = counters.as_mut().and_then(|c| c.observe(&event.update)) {
                            reports.send_replace(Some(report));
                        }
                        if let Some(notice)=super::notices::identify(&event.update)
                            && let Ok(state)=self.state() && state.current(live)
                            && let Some(profile)=&state.profile {
                            for grant in &profile.grants{
                                if deliveries.len()>=48 {break}
                                let Some(call)=live.hub.notification(&notice,grant)else{continue};
                                let host=self.clone();
                                let sender=live.clone();
                                let grant=grant.clone();
                                deliveries.spawn(async move{
                                    let allowed=||host.can_notify(&sender,&grant);
                                    let call_sender=sender.clone();
                                    let _=super::notices::deliver(call, allowed, move |call| {
                                        let sender=call_sender.clone();
                                        async move { sender.call(call).await.map(|_| ()) }
                                    }).await;
                                });
                            }
                        }
                    }
                    Err(RecvError::Lagged(_))=>{(events, local_chats) = subscribe();}
                    Err(RecvError::Closed)=>break,
                }
            }
        }
    }
}

async fn await_leased(valid: impl Fn() -> bool, lease: &mut watch::Receiver<u64>) -> bool {
    while !valid() {
        if lease.changed().await.is_err() {
            return false;
        }
    }
    true
}

fn grant_notifiable(profile: &Profile, grant: &RemoteGrant) -> bool {
    profile.enabled
        && !profile.revocations.contains(&grant.client_id)
        && profile.grants.iter().any(|current| {
            current.client_id == grant.client_id && current.request_id == grant.request_id
        })
}

fn approved_session_controls(
    scopes: &[RemoteScope],
    requested: Option<bool>,
) -> Result<Option<bool>, String> {
    match requested {
        Some(true) if !scopes.contains(&RemoteScope::Operate) => Err(EXPIRED.into()),
        Some(true) => Ok(Some(true)),
        _ => Ok(None),
    }
}

fn change_session_controls(
    profile: &mut Profile,
    client_id: &str,
    request_id: &str,
    allow: bool,
) -> Result<bool, String> {
    let grant = profile
        .grants
        .iter_mut()
        .find(|grant| grant.client_id == client_id && grant.request_id == request_id)
        .ok_or_else(|| EXPIRED.to_owned())?;
    if allow && !grant.scopes.contains(&RemoteScope::Operate) {
        return Err("Operate access is required to manage sessions on this computer.".into());
    }
    let next = allow.then_some(true);
    let mut changed = grant.session_controls != next;
    grant.session_controls = next;
    if !allow {
        // The directory might already have accepted this device's replacement
        // pairing. A lost reply must not undo a more recent withdrawal.
        for staged in &mut profile.approvals {
            if staged.client_id == client_id {
                changed |= staged.session_controls.take().is_some();
            }
        }
    }
    Ok(changed)
}

// Keep the approval guard in effect if committing the acknowledgement fails.
fn acknowledge_revocation(
    store: &Store,
    profile: &mut Profile,
    client_id: &str,
) -> Result<(), String> {
    let mut next = profile.clone();
    next.revocations.retain(|id| id != client_id);
    store.save(&next)?;
    *profile = next;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::RemoteDirectoryBinding;

    #[test]
    fn delayed_revocation_ack_preserves_newer_restrictions_and_survives_a_failed_save() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path());
        let phone = RemoteGrant {
            client_id: "phone".into(),
            request_id: "old".into(),
            label: "Phone".into(),
            scopes: vec![RemoteScope::Read],
            session_controls: None,
        };
        let mut profile = Profile {
            version: 1,
            origin: "https://remote.example".into(),
            username: "user".into(),
            account_id: "account".into(),
            label: "Host".into(),
            host_id: SecretKey::generate().public().to_string(),
            enabled: true,
            grants: vec![RemoteGrant {
                client_id: "removed".into(),
                ..phone.clone()
            }],
            approvals: vec![phone.clone()],
            revocations: vec![phone.client_id.clone()],
        };
        let snapshot = Snapshot {
            account_id: profile.account_id.clone(),
            username: profile.username.clone(),
            version: 1,
            theme: "system".into(),
            language: "en".into(),
            devices: vec![],
            pending: vec![],
            bindings: vec![RemoteDirectoryBinding {
                client_id: phone.client_id,
                host_id: profile.host_id.clone(),
                request_id: phone.request_id,
                scopes: phone.scopes,
                active: true,
            }],
            lease_until_ms: now_ms() + 45_000,
        };
        // While the phone's revoke is in flight the directory removes another
        // grant, and the user revokes a third device.
        let mut removed = vec![];
        profile.reconcile(&snapshot, |id| removed.push(id.to_owned()));
        assert_eq!(removed, ["removed"]);
        profile.revocations.push("tablet".into());
        store.save(&profile).unwrap();
        let unavailable = Store::new(&temp.path().join("missing"));
        assert!(acknowledge_revocation(&unavailable, &mut profile, "phone").is_err());
        assert_eq!(profile.revocations, ["phone", "tablet"]);
        let mut restored = store.load().unwrap().unwrap();
        assert_eq!(restored.revocations, profile.revocations);
        acknowledge_revocation(&store, &mut restored, "phone").unwrap();
        let remaining = store.load().unwrap().unwrap();
        assert_eq!(remaining.revocations, ["tablet"]);
        assert!(remaining.grants.is_empty());
        assert!(remaining.approvals.is_empty());
    }

    fn grant() -> RemoteGrant {
        RemoteGrant {
            client_id: "phone".into(),
            request_id: "pairing".into(),
            label: "Phone".into(),
            scopes: vec![RemoteScope::Read],
            session_controls: None,
        }
    }

    #[test]
    fn approval_requires_explicit_consent_with_operate_and_old_grants_stay_without_it() {
        assert_eq!(
            approved_session_controls(&[RemoteScope::Read], Some(true)),
            Err(EXPIRED.to_owned())
        );
        assert_eq!(
            approved_session_controls(&[RemoteScope::Read, RemoteScope::Operate], Some(true)),
            Ok(Some(true))
        );
        assert_eq!(
            approved_session_controls(&[RemoteScope::Read, RemoteScope::Operate], None),
            Ok(None)
        );
        assert_eq!(
            approved_session_controls(&[RemoteScope::Read, RemoteScope::Operate], Some(false)),
            Ok(None)
        );
    }

    #[test]
    fn session_controls_consent_is_tied_to_the_exact_grant_and_needs_operate() {
        let mut profile = profile_with(RemoteGrant {
            scopes: vec![RemoteScope::Read, RemoteScope::Operate],
            ..grant()
        });
        assert!(change_session_controls(&mut profile, "phone", "pairing", true).unwrap());
        assert_eq!(profile.grants[0].session_controls, Some(true));
        assert!(!change_session_controls(&mut profile, "phone", "pairing", true).unwrap());
        // A replacement grant has another request ID and never inherits consent.
        assert!(change_session_controls(&mut profile, "phone", "replacement", false).is_err());
        assert_eq!(profile.grants[0].session_controls, Some(true));
        assert!(change_session_controls(&mut profile, "phone", "pairing", false).unwrap());
        assert_eq!(profile.grants[0].session_controls, None);

        let mut read_only = profile_with(grant());
        assert!(change_session_controls(&mut read_only, "phone", "pairing", true).is_err());
        assert_eq!(read_only.grants[0].session_controls, None);
    }

    fn profile_with(grant: RemoteGrant) -> Profile {
        Profile {
            version: 1,
            origin: "https://remote.example".into(),
            username: "user".into(),
            account_id: "account".into(),
            label: "Host".into(),
            host_id: SecretKey::generate().public().to_string(),
            enabled: true,
            grants: vec![grant],
            approvals: vec![],
            revocations: vec![],
        }
    }

    #[test]
    fn a_lost_pairing_reply_cannot_restore_withdrawn_session_controls() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path());
        let current = RemoteGrant {
            scopes: vec![RemoteScope::Read, RemoteScope::Operate],
            session_controls: Some(true),
            ..grant()
        };
        let mut profile = profile_with(current.clone());
        profile.stage(RemoteGrant {
            request_id: "replacement".into(),
            ..current.clone()
        });
        let snapshot = Snapshot {
            account_id: profile.account_id.clone(),
            username: profile.username.clone(),
            version: 1,
            theme: "system".into(),
            language: "en".into(),
            devices: vec![],
            pending: vec![],
            bindings: vec![RemoteDirectoryBinding {
                client_id: current.client_id,
                request_id: "replacement".into(),
                host_id: profile.host_id.clone(),
                active: true,
                scopes: current.scopes,
            }],
            lease_until_ms: now_ms() + 45_000,
        };
        let mut state = State {
            profile: Some(profile),
            ..Default::default()
        };
        state
            .set_session_controls(Some(&store), state.generation(), "phone", "pairing", false)
            .unwrap();
        let mut restarted = store.load().unwrap().unwrap();
        restarted.reconcile(&snapshot, |_| {});
        let [grant] = restarted.grants.as_slice() else {
            panic!("replacement was lost")
        };
        assert_eq!(grant.request_id, "replacement");
        assert_eq!(grant.session_controls, None);
    }

    #[test]
    fn an_unchanged_directory_retries_a_failed_removal_on_disk() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path());
        let blocked = Store::new(&temp.path().join("missing"));
        let mut profile = profile_with(grant());
        profile.stage(RemoteGrant {
            request_id: "later".into(),
            ..grant()
        });
        let snapshot = Snapshot {
            account_id: profile.account_id.clone(),
            username: profile.username.clone(),
            version: 1,
            theme: "system".into(),
            language: "en".into(),
            devices: vec![],
            pending: vec![],
            bindings: vec![],
            lease_until_ms: now_ms() + 45_000,
        };
        store.save(&profile).unwrap();
        let mut state = State {
            profile: Some(profile),
            ..Default::default()
        };
        let mut revoked = Vec::new();
        assert!(
            state
                .reconcile_directory(&blocked, &snapshot, |id| revoked.push(id.to_owned()))
                .is_err()
        );
        assert_eq!(revoked, ["phone"]);
        assert!(state.status().grants.is_empty());
        assert_eq!(store.load().unwrap().unwrap().grants.len(), 1);
        state
            .reconcile_directory(&store, &snapshot, |id| revoked.push(id.to_owned()))
            .unwrap();
        let saved = store.load().unwrap().unwrap();
        assert!(saved.grants.is_empty() && saved.approvals.is_empty());
        assert_eq!(revoked, ["phone"]);
        assert!(!state.pending_access_write);
    }

    #[test]
    fn pairing_watch_only_wakes_for_verified_changes_and_clears_before_saving_disable() {
        let temp = tempfile::tempdir().unwrap();
        let mut profile = profile_with(grant());
        profile.host_id = "a07aa6c96a47f783f74b06eafad1d5ae4add0aa17350d6bd1698c893007cb05e".into();
        let request = RemotePairRequest {
            request_id: "new-request".into(),
            host_id: profile.host_id.clone(),
            client_id: "5d1de04e04dea863de5d48a8ee51cffe9385db721a1cb2970fe817290168332a".into(),
            label: "Phone".into(),
            digits: "85597790".into(),
            expires_at_ms: now_ms() + 60_000,
            scopes: vec![RemoteScope::Read],
        };
        let mut state = State {
            profile: Some(profile),
            ..Default::default()
        };
        let mut changes = state.requests.subscribe();
        let expired = RemotePairRequest {
            expires_at_ms: 0,
            ..request.clone()
        };
        let invalid = RemotePairRequest {
            digits: "12345678".into(),
            ..request.clone()
        };
        state.update_requests(&[invalid, expired]);
        assert!(!changes.has_changed().unwrap());
        state.update_requests(std::slice::from_ref(&request));
        assert_eq!(
            &*changes.borrow_and_update(),
            std::slice::from_ref(&request)
        );
        state.update_requests(&[request]);
        assert!(!changes.has_changed().unwrap());
        let unavailable = Store::new(&temp.path().join("missing"));
        assert!(state.disable(Some(&unavailable)).is_err());
        assert!(changes.has_changed().unwrap());
        assert!(changes.borrow().is_empty());
    }

    #[test]
    fn retrying_a_failed_disable_prevents_automatic_restore_after_restart() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path());
        let unavailable = Store::new(&temp.path().join("missing"));
        let profile = profile_with(grant());
        store.save(&profile).unwrap();
        let mut state = State {
            profile: Some(profile),
            ..Default::default()
        };
        assert!(state.disable(Some(&unavailable)).is_err());
        assert!(state.status().message.is_some());
        assert!(state.resume_profile(Resume::Restore).is_err());
        assert!(store.load().unwrap().unwrap().enabled);
        state.save_pending_access(Some(&store)).unwrap();
        let restarted = State {
            profile: store.load().unwrap(),
            ..Default::default()
        };
        assert!(restarted.resume_profile(Resume::Restore).is_err());
        assert_eq!(restarted.status().grants.len(), 1);
        assert!(state.status().message.is_none());
    }

    #[test]
    fn failed_offline_revocation_can_be_saved_after_the_device_card_disappears() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path());
        let unavailable = Store::new(&temp.path().join("missing"));
        let mut profile = profile_with(grant());
        profile.enabled = false;
        profile.grants.push(RemoteGrant {
            client_id: "other".into(),
            ..grant()
        });
        store.save(&profile).unwrap();
        let mut state = State {
            profile: Some(profile),
            ..Default::default()
        };
        assert!(state.revoke("phone", Some(&unavailable)).is_err());
        assert!(state.pending_access_write);
        assert_eq!(state.status().grants.len(), 1);
        assert_eq!(store.load().unwrap().unwrap().grants.len(), 2);
        state.save_pending_access(Some(&store)).unwrap();
        assert!(!state.pending_access_write);
        let saved = store.load().unwrap().unwrap();
        assert_eq!(saved.revocations, ["phone"]);
        assert_eq!(saved.grants.len(), 1);
        assert_eq!(saved.grants[0].client_id, "other");
    }

    #[test]
    fn retrying_a_failed_denial_persists_it_without_reenabling_the_receipt() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path());
        let unavailable = Store::new(&temp.path().join("missing"));
        let mut profile = profile_with(grant());
        profile.stage(RemoteGrant {
            request_id: "new".into(),
            ..grant()
        });
        store.save(&profile).unwrap();
        let mut state = State {
            profile: Some(profile),
            ..Default::default()
        };
        assert!(
            state
                .begin_decision(Some(&unavailable), "phone", "new", false)
                .is_err()
        );
        assert!(state.profile.as_ref().unwrap().approvals.is_empty());
        assert_eq!(store.load().unwrap().unwrap().approvals.len(), 1);
        let retry = state.begin_decision(Some(&store), "phone", "new", false);
        assert_eq!(retry.err().as_deref(), Some(OFFLINE));
        assert!(store.load().unwrap().unwrap().approvals.is_empty());
    }

    #[test]
    fn disabling_connections_still_allows_withdrawal_but_blocks_late_expansion() {
        let profile = profile_with(RemoteGrant {
            scopes: vec![RemoteScope::Read, RemoteScope::Operate],
            session_controls: Some(true),
            ..grant()
        });
        let mut state = State {
            profile: Some(profile),
            ..Default::default()
        };
        let temp = tempfile::tempdir().unwrap();
        let before = state.generation();
        let store = Store::new(temp.path());
        state.disable(Some(&store)).unwrap();
        state
            .set_session_controls(Some(&store), state.generation(), "phone", "pairing", false)
            .unwrap();
        assert_eq!(
            store.load().unwrap().unwrap().grants[0].session_controls,
            None
        );
        assert!(
            state
                .set_session_controls(Some(&store), before, "phone", "pairing", true)
                .is_err()
        );
        assert_eq!(state.profile.unwrap().grants[0].session_controls, None);
    }

    #[test]
    fn failed_writes_cut_management_but_never_grant_it_on_retry() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path());
        let blocked = Some(Store::new(&temp.path().join("missing")));
        let profile = profile_with(RemoteGrant {
            scopes: vec![RemoteScope::Read, RemoteScope::Operate],
            session_controls: Some(true),
            ..grant()
        });
        store.save(&profile).unwrap();
        let mut state = State {
            profile: Some(profile),
            ..Default::default()
        };
        for allow in [false, true] {
            assert!(
                state
                    .set_session_controls(
                        blocked.as_ref(),
                        state.generation(),
                        "phone",
                        "pairing",
                        allow
                    )
                    .is_err()
            );
            assert_eq!(state.status().grants[0].session_controls, None);
            assert_eq!(
                store.load().unwrap().unwrap().grants[0].session_controls,
                Some(true)
            );
        }
        state.save_pending_access(Some(&store)).unwrap();
        let saved = store.load().unwrap().unwrap();
        assert_eq!(saved.grants[0].session_controls, None);
        assert_eq!(
            saved.grants[0].scopes,
            [RemoteScope::Read, RemoteScope::Operate]
        );
    }

    #[test]
    fn denial_retires_local_consent_before_waiting_for_a_live_directory() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path());
        let mut profile = profile_with(grant());
        profile.stage(RemoteGrant {
            request_id: "new".into(),
            ..grant()
        });
        store.save(&profile).unwrap();
        let mut state = State {
            profile: Some(profile),
            ..Default::default()
        };
        // A lost lease prevents sending the reply. The local half must
        // already be durable even when Disable is the very next action.
        let deny = state.begin_decision(Some(&store), "phone", "new", false);
        assert_eq!(deny.err().as_deref(), Some(OFFLINE));
        assert!(store.load().unwrap().unwrap().approvals.is_empty());
        state.disable(Some(&store)).unwrap();
        let saved = store.load().unwrap().unwrap();
        assert!(!saved.enabled);
        assert!(saved.approvals.is_empty());
        assert_eq!(saved.grants[0].request_id, "pairing");
        let stale = state.begin_decision(Some(&store), "phone", "pairing", false);
        assert_eq!(stale.err().as_deref(), Some(ALREADY_APPROVED));
    }

    #[test]
    fn disable_before_restore_takes_its_snapshot_wins() {
        let mut state = State {
            profile: Some(profile_with(grant())),
            ..Default::default()
        };
        let (_, generation) = state.resume_profile(Resume::Restore).unwrap();
        // Disable lands after startup saw enabled, before resume reads the profile.
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path());
        state.disable(Some(&store)).unwrap();
        assert!(!store.load().unwrap().unwrap().enabled);
        assert!(state.resume_profile(Resume::Restore).is_err());
        assert!(state.resume_profile(Resume::Guarded(generation)).is_err());
        assert!(state.resume_profile(Resume::Explicit).is_ok());
    }

    #[test]
    fn notification_retry_stops_when_its_grant_is_no_longer_current() {
        let current = grant();
        let profile = profile_with(current.clone());
        assert!(grant_notifiable(&profile, &current));

        let mut disabled = profile.clone();
        disabled.enabled = false;
        assert!(!grant_notifiable(&disabled, &current));

        let mut revoked = profile.clone();
        revoked.revocations.push("phone".into());
        assert!(!grant_notifiable(&revoked, &current));

        let replacement = RemoteGrant {
            request_id: "replacement".into(),
            ..current.clone()
        };
        assert!(!grant_notifiable(&profile, &replacement));
    }

    #[tokio::test(start_paused = true)]
    async fn an_invalid_lease_waits_for_renewal_without_polling() {
        let (changes, mut lease) = watch::channel(0u64);
        let valid = Arc::new(AtomicBool::new(false));
        let polls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let observed = valid.clone();
        let count = polls.clone();
        let mut wait = tokio::spawn(async move {
            await_leased(
                || {
                    count.fetch_add(1, Ordering::Acquire);
                    observed.load(Ordering::Acquire)
                },
                &mut lease,
            )
            .await
        });
        tokio::task::yield_now().await;
        tokio::time::advance(Duration::from_secs(60)).await;
        tokio::task::yield_now().await;
        assert!(!wait.is_finished());
        assert_eq!(
            polls.load(Ordering::Acquire),
            1,
            "invalid lease must wait for renewal, not poll"
        );
        valid.store(true, Ordering::Release);
        changes.send_modify(|value| *value = value.wrapping_add(1));
        assert!(
            tokio::time::timeout(Duration::from_secs(1), &mut wait)
                .await
                .unwrap()
                .unwrap()
        );
    }
}
