//! Foreground-only client. Status drives lease renewal and starts a dial to each
//! computer that is due, without waiting for it: an unreachable computer must
//! not hold back the lease the others depend on.
#[cfg(test)]
mod tests;

use super::{
    access::now_ms,
    client_peer::{CHANGED, Dial, Dialer, Greeting, INTERRUPTED, Line, Peer, Routes, other_device},
    client_profile::{self, Account, Profile, valid_scopes},
    computer,
    directory::{Companion, DENIED, Directory},
    profile::Store,
};
use bytebite_code_contracts::{
    RemoteClientAction as Action, RemoteClientResult as Outcome, RemoteClientStatus as Status,
    RemoteDirectoryCall as Call, RemoteDirectoryReply as Reply, RemoteResponse as Response,
};
use std::{
    path::Path,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};
use tokio::{
    sync::{Mutex as AsyncMutex, Notify},
    time::timeout,
};
use zeroize::Zeroizing;

const BUSY: &str = "This connection is busy. Try again.";
const SIGN_IN: &str = "Sign in to connect to another computer.";
const ABSENT: &str = "This computer is offline or no longer accepts connections.";
const INVALID: &str = "The gateway did not return a valid response.";

#[derive(Clone)]
pub struct RemoteClient(Arc<Owner>);
struct Owner {
    store: Store,
    control: AsyncMutex<State>,
    routes: Mutex<Routes>,
    line: AsyncMutex<Option<Arc<Line>>>,
    settled: Notify,
}
// More than one caller can request sign-out. Cancellation or a timeout
// retires only that caller's barrier, never a concurrent one.
struct SignOut<'a>(&'a RemoteClient);

impl Drop for SignOut<'_> {
    fn drop(&mut self) {
        if let Ok(mut routes) = self.0.routes() {
            routes.sign_outs -= 1;
        }
    }
}

struct Google {
    origin: String,
    secret: Zeroizing<String>,
    expires: u64,
}
#[derive(Default)]
struct State {
    profile: Option<Profile>,
    issue: Option<String>,
    account: Option<Account>,
    google: Option<Google>,
}

impl RemoteClient {
    pub fn new(directory: &Path) -> Self {
        let store = Store::client(directory);
        let mut state = State::default();
        match Profile::load(&store) {
            Ok(profile) => state.profile = profile,
            Err(message) => state.issue = Some(message),
        }
        Self(Arc::new(Owner {
            store,
            control: AsyncMutex::new(state),
            routes: Mutex::default(),
            line: AsyncMutex::default(),
            settled: Notify::new(),
        }))
    }
    fn routes(&self) -> Result<MutexGuard<'_, Routes>, String> {
        self.0.routes.lock().map_err(|_| CHANGED.into())
    }

    async fn lock(&self) -> Result<tokio::sync::MutexGuard<'_, State>, String> {
        timeout(Duration::from_secs(45), self.0.control.lock())
            .await
            .map_err(|_| BUSY.into())
    }

    async fn control(&self) -> Result<tokio::sync::MutexGuard<'_, State>, String> {
        let generation = self.routes()?.active_generation()?;
        let state = self.lock().await?;
        self.routes()?.ensure_current(generation)?;
        Ok(state)
    }

    fn revoke(&self) -> Result<SignOut<'_>, String> {
        let mut routes = self.routes()?;
        routes.sign_outs += 1;
        routes.clear();
        drop(routes);
        self.0.settled.notify_waiters();
        Ok(SignOut(self))
    }

    /// Dials in the background. The next status reports the result.
    fn start(&self, dialer: Dialer, due: Vec<Dial>) {
        for dial in due {
            let client = self.clone();
            let dialer = dialer.clone();
            tokio::spawn(async move {
                let result = client.reach(&dialer, &dial).await;
                client.settle(&dial, result).await;
            });
        }
    }

    async fn settle(&self, dial: &Dial, result: Result<Greeting, String>) {
        let mut line = self.0.line.lock().await;
        let idle = self.routes().is_ok_and(|mut routes| {
            routes.settle(dial, result);
            routes.idle()
        });
        // Nobody answered on it. The next dial starts from a new endpoint.
        if idle && let Some(line) = line.take() {
            line.close();
        }
        drop(line);
        self.0.settled.notify_waiters();
    }

    async fn reach(&self, dialer: &Dialer, dial: &Dial) -> Result<Greeting, String> {
        let line = {
            let mut slot = self.0.line.lock().await;
            self.routes()?.ensure_dial(dial)?;
            match slot.as_ref().filter(|line| !line.closed()) {
                Some(line) => line.clone(),
                None => slot.insert(dialer.bind().await?).clone(),
            }
        };
        self.routes()?.ensure_dial(dial)?;
        let result = dialer.connect(&line, dial.binding.clone()).await;
        if !line.is_local()
            || !matches!(&result, Err(e) if e == INTERRUPTED)
            || self.routes()?.uses(&line, dial)
        {
            return result;
        }
        let public = {
            let mut slot = self.0.line.lock().await;
            self.routes()?.ensure_dial(dial)?;
            match slot
                .as_ref()
                .filter(|next| !Arc::ptr_eq(next, &line) && !next.closed())
            {
                Some(next) => next.clone(),
                None => {
                    line.close();
                    slot.insert(dialer.bind_public(Some(&line)).await?).clone()
                }
            }
        };
        self.routes()?.ensure_dial(dial)?;
        dialer.connect(&public, dial.binding.clone()).await
    }

    /// Drops the line once no computer is reached or dialed on it.
    async fn rest(&self) {
        let mut line = self.0.line.lock().await;
        if self.routes().is_ok_and(|routes| routes.idle())
            && let Some(line) = line.take()
        {
            line.close();
        }
    }

    async fn hang_up(&self) {
        if let Some(line) = self.0.line.lock().await.take() {
            line.close();
        }
    }
    pub async fn action(&self, action: Action) -> Result<Outcome, String> {
        match action {
            Action::Exchange {
                host_id,
                grant_id,
                operation,
            } => {
                let peer = self.routes()?.require(&host_id, &grant_id)?;
                let _slot = peer.capacity.try_acquire().map_err(|_| BUSY)?;
                if !peer.permits(&operation) {
                    let response = if Peer::needs_session_controls(&operation) {
                        Response::Error {
                            message: "Session management is not allowed for this device.".into(),
                        }
                    } else {
                        Response::Denied
                    };
                    return Ok(Outcome::Response { response });
                }
                let result = peer.exchange(operation).await;
                let response = self.routes()?.finish(&peer, result)?;
                return Ok(Outcome::Response { response });
            }
            Action::SignOut => {
                let _revocation = self.revoke()?;
                let mut state = self.lock().await?;
                self.hang_up().await;
                return self.sign_out(&mut state).await;
            }
            _ => {}
        }
        let mut state = self.control().await?;
        match action {
            Action::Status => {
                let generation = self.routes()?.active_generation()?;
                let mut status = Status::default();
                if let Some(p) = &state.profile {
                    status.origin = Some(p.origin.clone());
                    status.username = Some(p.username.clone());
                    status.client_id = Some(p.client_id.clone());
                    match self.refresh(&mut state).await {
                        Ok((account, due)) => {
                            status.snapshot = Some(account.member.snapshot.clone());
                            status.available = true;
                            self.start(Dialer::new(account), due);
                        }
                        Err(message) => status.message = Some(message),
                    }
                } else {
                    status.message = state.issue.clone();
                    status.suggested_label = computer::name().await;
                }
                // The refresh above may have picked up a new name.
                if let Some(p) = &state.profile {
                    status.label = Some(p.label.clone());
                }
                self.rest().await;
                let routes = self.routes()?;
                // Waiting for the line can yield after a successful Sync.
                // Nothing from the old account may cross sign-out.
                if routes.sign_outs > 0
                    || (status.available && routes.ensure_current(generation).is_err())
                {
                    status = Status {
                        message: Some(CHANGED.into()),
                        ..Default::default()
                    };
                } else {
                    status.connections = routes.status();
                }
                Ok(Outcome::Status { status })
            }
            Action::Connect { host_id, grant_id } => {
                self.routes()?.retry(&host_id, &grant_id);
                // Every due computer starts, also when the chosen one is gone.
                self.synced(&mut state)
                    .await?
                    .member
                    .snapshot
                    .bindings
                    .iter()
                    .find(|b| b.host_id == host_id && b.request_id == grant_id && b.active)
                    .ok_or(CHANGED)?;
                drop(state);
                timeout(Duration::from_secs(20), async {
                    loop {
                        let settled = self.0.settled.notified();
                        tokio::pin!(settled);
                        settled.as_mut().enable();
                        if let Some(outcome) = self.routes()?.outcome(&grant_id) {
                            return outcome.map(|()| Outcome::Ok);
                        }
                        settled.await;
                    }
                })
                .await
                .map_err(|_| INTERRUPTED)?
            }
            Action::Request { host_id, scopes } => {
                if !valid_scopes(&scopes) {
                    return Err("Check the permissions you asked for.".into());
                }
                let account = self.synced(&mut state).await?;
                let Reply::Pending { request } = account
                    .directory
                    .call(
                        Some(&account.member.token),
                        Call::Request {
                            host_id: host_id.clone(),
                            scopes: scopes.clone(),
                        },
                    )
                    .await
                    .map_err(|e| if e == DENIED { ABSENT.into() } else { e })?
                else {
                    return Err(INVALID.into());
                };
                if request.host_id != host_id {
                    return Err(INVALID.into());
                }
                state.profile.as_mut().ok_or(SIGN_IN)?.remember(
                    &self.0.store,
                    &request,
                    &scopes,
                )?;
                Ok(Outcome::Pending { request })
            }
            Action::Rename { endpoint_id, label } => {
                self.manage(&mut state, Call::Rename { endpoint_id, label })
                    .await
            }
            Action::Forget { endpoint_id } => {
                self.manage(&mut state, Call::Forget { endpoint_id }).await
            }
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
                self.enable(&mut state, Directory::new(&origin)?, label, call)
                    .await
            }
            Action::GoogleStatus { origin } => {
                let Reply::GoogleStatus { enabled, .. } = Directory::new(&origin)?
                    .call(None, Call::GoogleStatus)
                    .await?
                else {
                    return Err(INVALID.into());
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
                    return Err(INVALID.into());
                };
                if !url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?")
                    || expires_at_ms <= now_ms()
                {
                    return Err(INVALID.into());
                }
                state.google = Some(Google {
                    origin: directory.origin,
                    secret: Zeroizing::new(poll_secret),
                    expires: expires_at_ms,
                });
                Ok(Outcome::GoogleAuthorization { url, expires_at_ms })
            }
            Action::GoogleEnable {
                origin,
                label,
                code,
            } => {
                let directory = Directory::new(&origin)?;
                let flow = state
                    .google
                    .as_ref()
                    .filter(|f| f.origin == directory.origin && f.expires > now_ms())
                    .ok_or("Start Google sign-in again.")?;
                let call = Call::GoogleFinish {
                    poll_secret: flow.secret.to_string(),
                    code,
                };
                self.enable(&mut state, directory, label, call).await
            }
            Action::Join => Err(SIGN_IN.into()),
            Action::Exchange { .. } | Action::SignOut => unreachable!(),
        }
    }
    /// A refresh whose caller only needs the account. The dials it finds due
    /// still start, or their routes would wait for them forever.
    async fn synced<'a>(&self, state: &'a mut State) -> Result<&'a Account, String> {
        let (account, due) = self.refresh(state).await?;
        self.start(Dialer::new(account), due);
        Ok(account)
    }

    async fn refresh<'a>(&self, state: &'a mut State) -> Result<(&'a Account, Vec<Dial>), String> {
        let generation = self.routes()?.active_generation()?;
        let profile = state.profile.as_mut().ok_or(SIGN_IN)?;
        let update = Account::refresh(profile, state.account.as_ref(), || {
            self.routes()?.disconnect();
            Ok(())
        })
        .await
        .and_then(|mut account| {
            self.routes()?.ensure_current(generation)?;
            if let Err(message) = profile.reconcile(&self.0.store, &mut account.member.snapshot) {
                // An authoritative change that could not be persisted is
                // not a network outage. Stop using the previous permissions.
                self.routes()?.disconnect();
                return Err(message);
            }
            Ok(account)
        });
        match update {
            Ok(account) => {
                // Validate and publish under one lock, never across the network
                // or the profile write. A late reply cannot restore a lease.
                let mut routes = self.routes()?;
                routes.ensure_current(generation)?;
                let account = state.account.insert(account);
                // Every authoritative snapshot can end an existing grant,
                // including those fetched before redeeming a different code.
                let due = routes.refresh(&account.member.snapshot, &profile.client_id);
                Ok((account, due))
            }
            Err(message) => {
                self.routes()?.sync_failed(message == DENIED);
                if message == DENIED {
                    state.account = None
                }
                Err(message)
            }
        }
    }
    async fn enable(
        &self,
        state: &mut State,
        directory: Directory,
        label: String,
        call: Call,
    ) -> Result<Outcome, String> {
        if state.profile.is_some() || state.issue.is_some() {
            return Err("Sign out before changing accounts.".into());
        }
        let label = label.trim().to_owned();
        if label.is_empty()
            || label.chars().count() > 64
            || label.chars().any(|c| {
                c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            })
        {
            return Err("Choose a name for this computer.".into());
        }
        let reply = directory.call(None, call).await.map_err(|e| {
            if e == DENIED {
                "Check your sign-in details.".to_owned()
            } else {
                e
            }
        })?;
        let Reply::Account {
            account_id,
            token,
            recovery_code,
        } = reply
        else {
            return Err("Complete sign-in and try again.".to_owned());
        };
        state.google = None;
        let companion = Companion {
            directory,
            account_id,
            label,
            token: Zeroizing::new(token),
        };
        match (self.enroll(state, companion).await, recovery_code) {
            (Ok(()), recovery_code) => Ok(Outcome::Enabled { recovery_code }),
            // The account exists now. Its one-time code must still be shown.
            (Err(message), Some(recovery_code)) => Ok(Outcome::RegistrationIncomplete {
                message,
                recovery_code,
            }),
            (Err(message), None) => Err(message),
        }
    }

    async fn enroll(&self, state: &mut State, sign_in: Companion) -> Result<(), String> {
        let Companion {
            directory,
            account_id,
            label,
            token,
        } = sign_in;
        let key = client_profile::create_key().await?;
        let id = key.public().to_string();
        let mut acquired = None;
        let result = async {
            let mut profile = Profile::new(&directory, &key, account_id, label, String::new())?;
            let mut member = profile.prove(&directory, &key, Some(&token)).await?;
            acquired = Some(member.token.clone());
            profile.username = member.snapshot.username.clone();
            profile.reconcile(&self.0.store, &mut member.snapshot)?;
            self.0.store.save(&profile)?;
            state.profile = Some(profile);
            state.account = Some(Account {
                directory: directory.clone(),
                key,
                member,
            });
            Ok(())
        }
        .await;
        if result.is_err() {
            if let Some(token) = acquired {
                client_profile::forget(&directory, &token, &id).await;
            }
            let _ = client_profile::erase_key(id).await;
        }
        result
    }

    /// Open other computers with the sign-in this one already accepts
    /// connections with. It grants no access to any of them.
    pub async fn join(&self, host: &super::RemoteHost) -> Result<Outcome, String> {
        let mut state = self.control().await?;
        if state.profile.is_some() || state.issue.is_some() {
            return Err("Sign out before changing accounts.".into());
        }
        self.enroll(&mut state, host.companion().await?).await?;
        Ok(Outcome::Ok)
    }

    pub(super) async fn companion(&self) -> Result<Companion, String> {
        let mut state = self.control().await?;
        let label = state.profile.as_ref().ok_or(SIGN_IN)?.label.clone();
        let account = self.synced(&mut state).await?;
        account
            .directory
            .companion(&account.member.token, &label)
            .await
    }

    async fn manage(&self, state: &mut State, call: Call) -> Result<Outcome, String> {
        let account = self.synced(state).await?;
        let forgotten = match &call {
            Call::Forget { endpoint_id } => Some(other_device(
                &account.member.snapshot,
                &account.key.public().to_string(),
                endpoint_id,
            )?),
            _ => None,
        };
        let token = account.member.token.clone();
        let Reply::Ok = account.directory.clone().call(Some(&token), call).await? else {
            return Err(INVALID.into());
        };
        if let Some(endpoints) = forgotten {
            self.routes()?.forget(&endpoints);
            self.0.settled.notify_waiters();
            self.rest().await;
        }
        Ok(Outcome::Ok)
    }

    async fn sign_out(&self, state: &mut State) -> Result<Outcome, String> {
        state.google = None;
        let account = state.account.take();
        if let Some(profile) = state.profile.as_ref() {
            let id = &profile.client_id;
            let remote = async {
                if let Some(account) = &account
                    && client_profile::forget(&account.directory, &account.member.token, id).await
                {
                    return true;
                }
                let Ok(account) = Account::refresh(profile, None, || Ok(())).await else {
                    return false;
                };
                client_profile::forget(&account.directory, &account.member.token, id).await
            };
            let confirmed = timeout(Duration::from_secs(8), remote)
                .await
                .unwrap_or(false);
            client_profile::erase_key(id.clone()).await?;
            self.0.store.forget()?;
            state.profile = None;
            if !confirmed {
                return Err("Signed out locally. Check removal on another device when the gateway is online.".into());
            }
        } else {
            self.0.store.forget()?;
            state.issue = None;
        }
        Ok(Outcome::Ok)
    }
}
