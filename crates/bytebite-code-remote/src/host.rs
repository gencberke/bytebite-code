//! Local consent and membership are independent. Cutting local access never
//! waits for the directory, relay, credential service or another network call.
use super::{
    access::{now_ms, verified_pairing},
    directory::{DENIED, Directory, Membership, OFFLINE, sync_snapshot},
    local_relay,
    peer::{self, Hub},
    profile::{self, Profile, Store},
};
use bytebite_code_contracts::{
    RemoteDirectoryCall as Call, RemoteDirectoryReply as Reply,
    RemoteDirectorySnapshot as Snapshot, RemoteGrant, RemoteHostAction as Action,
    RemoteHostMode as Mode, RemoteHostResult as Outcome, RemoteHostStatus as Status, RemoteScope,
};
use bytebite_code_engine::Engine;
use iroh::SecretKey;
use std::{
    path::Path,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::sync::{Mutex as AsyncMutex, Notify, watch};
use zeroize::Zeroizing;

const CHANGED: &str = "Remote access changed. Check the current settings.";
const EXPIRED: &str =
    "That request expired or changed. Create a new code and compare both screens.";
const UNAVAILABLE: &str = "Remote access cannot start without a private data directory.";
const INTERVAL: Duration = Duration::from_secs(4);

#[derive(Clone)]
pub struct RemoteHost(Arc<Owner>);

struct Owner {
    store: Option<Store>,
    engine: Engine,
    state: Mutex<State>,
    enrollment: AsyncMutex<()>,
}

#[derive(Default)]
struct State {
    profile: Option<Profile>,
    live: Option<Arc<Live>>,
    message: Option<String>,
    generation: u64,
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
    async fn update(&self) -> Result<Membership, String> {
        if let Some(snapshot) = self.snapshot()
            && snapshot.lease_until_ms > now_ms() + 25_000
            && let Ok(token) = self.token()
        {
            let result = self.directory.call(Some(&token), Call::Sync).await;
            if let Some(snapshot) = sync_snapshot(result, || {
                self.fresh.store(false, Ordering::Release);
                self.hub.disconnect();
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

impl State {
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
                .zip(profile)
                .map(|(s, p)| {
                    s.pending
                        .iter()
                        .filter(|r| verified_pairing(r, &p.host_id))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        Status {
            mode,
            message: self.message.clone(),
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
            state: Mutex::new(state),
            enrollment: AsyncMutex::new(()),
        }))
    }
    fn state(&self) -> Result<MutexGuard<'_, State>, String> {
        self.0.state.lock().map_err(|_| CHANGED.into())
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
        if let Err(message) = self.resume(false).await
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
            state.generation = state.generation.wrapping_add(1);
            if let Some(live) = state.live.take() {
                live.end();
            }
        }
    }
    pub async fn action(&self, action: Action) -> Result<Outcome, String> {
        match action {
            Action::Status => Ok(Outcome::Status {
                status: self.state()?.status(),
            }),
            Action::Enable {
                origin,
                label,
                username,
                password,
                register,
            } => {
                let call = if register {
                    Call::Register { username, password }
                } else {
                    Call::Login { username, password }
                };
                self.enable(origin, label, call).await
            }
            Action::GoogleStatus { origin } => {
                let directory = Directory::new(&origin)?;
                let Reply::GoogleStatus { enabled, .. } =
                    directory.call(None, Call::GoogleStatus).await?
                else {
                    return Err(CHANGED.into());
                };
                Ok(Outcome::GoogleStatus { enabled })
            }
            Action::GoogleBegin { origin } => {
                let directory = Directory::new(&origin)?;
                let Reply::GoogleAuthorization {
                    url,
                    poll_secret,
                    expires_at_ms,
                } = directory
                    .call(
                        None,
                        Call::GoogleBegin {
                            link_password: None,
                        },
                    )
                    .await?
                else {
                    return Err(CHANGED.into());
                };
                if !url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?") {
                    return Err(CHANGED.into());
                }
                Ok(Outcome::GoogleAuthorization {
                    url,
                    poll_secret,
                    expires_at_ms,
                })
            }
            Action::GoogleEnable {
                origin,
                label,
                poll_secret,
                code,
            } => {
                self.enable(origin, label, Call::GoogleFinish { poll_secret, code })
                    .await
            }
            Action::Resume => self.resume(true).await,
            Action::Disable => {
                self.disable(false)?;
                Ok(Outcome::Ok)
            }
            Action::SignOut => self.sign_out().await,
            Action::Revoke { client_id } => {
                self.revoke(&client_id)?;
                Ok(Outcome::Ok)
            }
            Action::StopActivity { id } => {
                let live = self.state()?.live.clone().ok_or(CHANGED)?;
                live.hub.io.stop(&id);
                Ok(Outcome::Ok)
            }
            Action::Invite => {
                let live = self.state()?.online()?;
                let Reply::Invitation {
                    code,
                    host_id,
                    expires_at_ms,
                } = live.call(Call::Invite).await?
                else {
                    return Err(CHANGED.into());
                };
                if host_id != live.host_id || !self.state()?.current(&live) {
                    return Err(CHANGED.into());
                }
                Ok(Outcome::Invitation {
                    code,
                    host_id,
                    expires_at_ms,
                })
            }
            Action::Suspend { endpoint_id } => {
                let live = self.state()?.online()?;
                if endpoint_id == live.host_id {
                    return Err("Use Sign out on this computer.".into());
                }
                if self.state()?.profile.as_ref().is_some_and(|p| {
                    p.grants
                        .iter()
                        .chain(&p.approvals)
                        .any(|g| g.client_id == endpoint_id)
                }) {
                    self.revoke(&endpoint_id)?;
                }
                if !matches!(live.call(Call::Suspend { endpoint_id }).await?, Reply::Ok) {
                    return Err(CHANGED.into());
                }
                live.wake.notify_one();
                Ok(Outcome::Ok)
            }
            Action::Decide {
                request_id,
                client_id,
                digits,
                approve,
                scopes,
            } => {
                let live = self.state()?.online()?;
                let _sync = live.sync.lock().await;
                let request = live
                    .snapshot()
                    .and_then(|s| {
                        s.pending.into_iter().find(|p| {
                            p.client_id == client_id
                                && p.request_id == request_id
                                && p.digits == digits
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
                {
                    let mut state = self.state()?;
                    if !state.current(&live) {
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
                        });
                        self.store()?.save(&p)?;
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
                if !matches!(accepted?, Reply::Ok) || !self.state()?.current(&live) {
                    return Err(CHANGED.into());
                }
                if let Ok(mut membership) = live.membership.lock()
                    && let Some(m) = membership.as_mut()
                {
                    m.snapshot.pending.retain(|v| v.request_id != request_id);
                }
                live.wake.notify_one();
                Ok(Outcome::Ok)
            }
        }
    }

    async fn enable(&self, origin: String, label: String, call: Call) -> Result<Outcome, String> {
        let _lock = self.0.enrollment.try_lock().map_err(|_| CHANGED)?;
        let store = self.store()?;
        let generation = {
            let state = self.state()?;
            if state.closed || state.profile.is_some() {
                return Err(CHANGED.into());
            }
            state.generation
        };
        let label = label.trim().to_owned();
        if label.is_empty() || label.len() > 64 || label.chars().any(char::is_control) {
            return Err("Choose a name for this computer.".into());
        }
        let directory = Directory::new(&origin)?;
        let key = profile::create_key().await?;
        let host_id = key.public().to_string();
        let mut recovery = None;
        let mut acquired = None;
        let enabled = async {
            let Reply::Account {
                account_id,
                token,
                recovery_code,
            } = directory.call(None, call).await.map_err(|msg| {
                if msg == DENIED {
                    "Check your username and password.".to_owned()
                } else {
                    msg
                }
            })?
            else {
                return Err(CHANGED.to_owned());
            };
            recovery = recovery_code;
            let token = Zeroizing::new(token);
            let member = directory
                .prove(&key, &account_id, &label, Some(&token))
                .await?;
            acquired = Some(member.token.clone());
            let profile = Profile {
                version: 1,
                origin: directory.origin.clone(),
                account_id,
                username: member.snapshot.username.clone(),
                label,
                host_id: host_id.clone(),
                enabled: true,
                grants: Vec::new(),
                approvals: Vec::new(),
                revocations: Vec::new(),
            };
            let live = Live::new(self.0.engine.clone(), &profile, key, Some(member))?;
            let mut state = self.state()?;
            if generation != state.generation || state.closed || state.profile.is_some() {
                return Err(CHANGED.into());
            }
            store.save(&profile)?;
            self.start(&mut state, profile, live);
            Ok(Outcome::Enabled {
                recovery_code: recovery.take(),
            })
        }
        .await;
        if let Err(message) = enabled {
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
            if let Some(recovery_code) = recovery {
                return Ok(Outcome::RegistrationIncomplete {
                    message,
                    recovery_code,
                });
            }
            return Err(message);
        }
        enabled
    }
    async fn resume(&self, explicit: bool) -> Result<Outcome, String> {
        let _lock = self.0.enrollment.try_lock().map_err(|_| CHANGED)?;
        let (mut profile, generation) = {
            let state = self.state()?;
            if state.closed || state.live.is_some() {
                return Err(CHANGED.into());
            }
            (state.profile.clone().ok_or(CHANGED)?, state.generation)
        };
        if !profile.enabled && !explicit {
            return Err(CHANGED.into());
        }
        let key = profile::read_key(profile.host_id.clone()).await?;
        profile.enabled = true;
        let live = Live::new(self.0.engine.clone(), &profile, key, None)?;
        let mut state = self.state()?;
        if state.closed || state.generation != generation {
            return Err(CHANGED.into());
        }
        // Reconcile local removals made while the keyring was locked.
        let mut latest = state.profile.clone().ok_or(CHANGED)?;
        latest.enabled = true;
        self.store()?.save(&latest)?;
        self.start(&mut state, latest, live);
        Ok(Outcome::Ok)
    }
    fn start(&self, state: &mut State, profile: Profile, live: Arc<Live>) {
        state.message = None;
        state.live = Some(live.clone());
        state.profile = Some(profile);
        let host = self.clone();
        tokio::spawn(async move {
            host.run(live).await;
        });
    }

    fn disable(&self, forget: bool) -> Result<(Option<Profile>, Option<Arc<Live>>), String> {
        let mut state = self.state()?;
        state.generation = state.generation.wrapping_add(1);
        let live = state.live.take();
        if let Some(l) = &live {
            l.end();
        }
        state.message = None;
        if let Some(p) = state.profile.as_mut() {
            p.enabled = false;
            if let Err(error) = self.store()?.save(p) {
                state.message =
                    Some("Access stopped for this run. Settings could not be saved.".into());
                return Err(error);
            }
        }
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

    fn revoke(&self, client: &str) -> Result<(), String> {
        let mut state = self.state()?;
        if let Some(live) = &state.live {
            live.hub.revoke(client);
            live.wake.notify_one();
        }
        let p = state.profile.as_mut().ok_or(CHANGED)?;
        if p.grants
            .iter()
            .chain(&p.approvals)
            .any(|g| g.client_id == client)
        {
            p.approvals.retain(|g| g.client_id != client);
            p.grants.retain(|g| g.client_id != client);
            if !p.revocations.iter().any(|v| v == client) {
                p.revocations.push(client.to_owned());
            }
            self.store()?.save(p)?;
        }
        Ok(())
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
    }
    async fn maintenance(&self, live: &Arc<Live>) {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            if !live.hub.valid() {
                live.hub.disconnect();
            }
            live.hub.io.expire();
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
                            live.bound.store(online, Ordering::Release);
                            if online {
                                tokio::time::sleep(Duration::from_secs(2)).await;
                            } else {
                                self.problem(live, "Cannot reach the encrypted relay.".into());
                            }
                            let latest = local_relay::discover(origin, &live.account).await;
                            if monitor.rebind(&observed, &latest, local, online) {
                                break;
                            }
                        }
                    };
                    let rotate = tokio::select! {_=accept=>false,_=monitor=>true};
                    live.bound.store(false, Ordering::Release);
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
            live.bound.store(false, Ordering::Release);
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
        let member = live.update().await?;
        let mut state = self.state()?;
        if !state.current(live) {
            return Err(CHANGED.into());
        }
        let profile = state.profile.as_mut().ok_or(CHANGED)?;
        let changed = profile.reconcile(&member.snapshot, |client| live.hub.revoke(client));
        if changed {
            self.store()?.save(profile)?;
        }
        live.hub.sync(profile, &member.snapshot);
        *live.membership.lock().map_err(|_| CHANGED)? = Some(member);
        live.fresh.store(true, Ordering::Release);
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
        acknowledge_revocation(self.store()?, profile, client_id)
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
        }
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
