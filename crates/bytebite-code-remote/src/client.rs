//! Foreground-only client. Status drives lease renewal and reconnects. Leave
//! invalidates a pending dial synchronously, even during a directory outage.
use super::{
    access::{Lease, now_ms},
    client_peer::{CHANGED, Peer, Route},
    client_profile::{self, Account, Profile, valid_scopes},
    computer,
    directory::{Companion, DENIED, Directory},
    profile::Store,
};
use bytebite_code_contracts::{
    RemoteClientAction as Action, RemoteClientResult as Outcome, RemoteClientStatus as Status,
    RemoteDirectoryBinding as Binding, RemoteDirectoryCall as Call, RemoteDirectoryReply as Reply,
    RemoteResponse as Response,
};
use std::{
    path::Path,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};
use tokio::{
    sync::{Mutex as AsyncMutex, Semaphore},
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
    route: Mutex<Route>,
    capacity: Semaphore,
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
            route: Mutex::default(),
            capacity: Semaphore::new(12),
        }))
    }
    fn route(&self) -> Result<MutexGuard<'_, Route>, String> {
        self.0.route.lock().map_err(|_| CHANGED.into())
    }
    pub async fn action(&self, action: Action) -> Result<Outcome, String> {
        match action {
            Action::Leave => {
                self.route()?.leave();
                return Ok(Outcome::Ok);
            }
            Action::Exchange {
                host_id,
                grant_id,
                operation,
            } => {
                let _slot = self.0.capacity.try_acquire().map_err(|_| BUSY)?;
                let peer = self.route()?.require(&host_id, &grant_id)?;
                if !peer.permits(&operation) {
                    return Ok(Outcome::Response {
                        response: Response::Denied,
                    });
                }
                let result = peer.exchange(operation).await;
                let response = self.route()?.finish(&peer, result)?;
                return Ok(Outcome::Response { response });
            }
            Action::SignOut => self.route()?.leave(),
            _ => {}
        }
        let generation = self.route()?.generation;
        let mut state = timeout(Duration::from_secs(45), self.0.control.lock())
            .await
            .map_err(|_| BUSY)?;
        match action {
            Action::Status => {
                let mut status = Status::default();
                if let Some(p) = &state.profile {
                    status.origin = Some(p.origin.clone());
                    status.username = Some(p.username.clone());
                    status.client_id = Some(p.client_id.clone());
                    match self.refresh(&mut state).await {
                        Ok((account, next)) => {
                            status.snapshot = Some(account.member.snapshot.clone());
                            status.available = true;
                            if let Some(binding) = next {
                                let lease = Lease::from_snapshot(&account.member.snapshot);
                                if let Err(message) =
                                    Peer::open(account, binding).await.and_then(|(peer, _)| {
                                        self.route()?.publish(generation, lease, peer)
                                    })
                                {
                                    status.message = Some(message)
                                }
                            }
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
                let route = self.route()?;
                status.connected = route.current().is_some();
                if let Some(target) = &route.target {
                    status.host_id = Some(target.host_id.clone());
                    status.grant_id = Some(target.request_id.clone());
                }
                Ok(Outcome::Status { status })
            }
            Action::SignOut => {
                self.route()?.leave();
                self.sign_out(&mut state).await
            }
            Action::Connect { host_id, grant_id } => {
                if self.route()?.generation != generation {
                    return Err(CHANGED.into());
                }
                let (account, _) = self.refresh(&mut state).await?;
                let snapshot = &account.member.snapshot;
                let binding = snapshot
                    .bindings
                    .iter()
                    .find(|b| b.host_id == host_id && b.request_id == grant_id && b.active)
                    .ok_or(CHANGED)?;
                let lease = Lease::from_snapshot(snapshot);
                let next = {
                    let mut route = self.route()?;
                    if route.generation != generation {
                        return Err(CHANGED.into());
                    }
                    route.begin_switch()
                };
                let (peer, response) = Peer::open(account, binding.clone()).await?;
                self.route()?.publish(next, lease, peer)?;
                Ok(Outcome::Response { response })
            }
            Action::Request { host_id, scopes } => {
                if !valid_scopes(&scopes) {
                    return Err("Check the permissions you asked for.".into());
                }
                let (account, _) = self.refresh(&mut state).await?;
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
            Action::Leave | Action::Exchange { .. } => unreachable!(),
        }
    }
    async fn refresh<'a>(
        &self,
        state: &'a mut State,
    ) -> Result<(&'a Account, Option<Binding>), String> {
        let profile = state.profile.as_mut().ok_or(SIGN_IN)?;
        let update = Account::refresh(profile, state.account.as_ref(), || {
            self.route()?.disconnect();
            Ok(())
        })
        .await
        .and_then(|mut account| {
            if let Err(message) = profile.reconcile(&self.0.store, &mut account.member.snapshot) {
                // An authoritative change that could not be persisted is
                // not a network outage. Stop using the previous permissions.
                self.route()?.disconnect();
                return Err(message);
            }
            Ok(account)
        });
        match update {
            Ok(account) => {
                let account = state.account.insert(account);
                // Every authoritative snapshot can end an existing grant,
                // including those fetched before redeeming a different code.
                let next = self.route()?.refresh(&account.member.snapshot)?;
                Ok((account, next))
            }
            Err(message) => {
                self.route()?.sync_failed(message == DENIED);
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
        let mut state = timeout(Duration::from_secs(45), self.0.control.lock())
            .await
            .map_err(|_| BUSY)?;
        if state.profile.is_some() || state.issue.is_some() {
            return Err("Sign out before changing accounts.".into());
        }
        self.enroll(&mut state, host.companion().await?).await?;
        Ok(Outcome::Ok)
    }

    pub(super) async fn companion(&self) -> Result<Companion, String> {
        let mut state = timeout(Duration::from_secs(45), self.0.control.lock())
            .await
            .map_err(|_| BUSY)?;
        let label = state.profile.as_ref().ok_or(SIGN_IN)?.label.clone();
        let (account, _) = self.refresh(&mut state).await?;
        account
            .directory
            .companion(&account.member.token, &label)
            .await
    }

    async fn manage(&self, state: &mut State, call: Call) -> Result<Outcome, String> {
        let (account, _) = self.refresh(state).await?;
        let token = account.member.token.clone();
        let Reply::Ok = account.directory.clone().call(Some(&token), call).await? else {
            return Err(INVALID.into());
        };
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
