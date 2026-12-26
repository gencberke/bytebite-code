//! A short authenticated request occupies one QUIC stream. A blocked download
//! cannot own the control channel. Slow observers consume a single cursor.
use super::{
    access::{Lease, allowed},
    changes::Changes,
    profile::Profile,
};
use bytebite_code_contracts::{
    RemoteAgentCall, RemoteAgentReply, RemoteDirectorySnapshot, RemoteFrame, RemoteGrant,
    RemoteIoReply, RemoteOperation as Op, RemoteResponse as Response, RemoteScope,
};
use bytebite_code_engine::Engine;
use bytebite_code_remote_io::RemoteIo;
use iroh::{
    Endpoint, RelayMode, RelayUrl, SecretKey,
    endpoint::{Connection, presets},
};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::{
    sync::{Semaphore, watch},
    task::JoinSet,
    time::timeout,
};
use uuid::Uuid;

pub(super) use bytebite_code_remote_wire::{
    ALPN, BULK_PRIORITY, BULK_THRESHOLD, MAX_REQUEST, MAX_RESPONSE,
};
pub(super) const VERSION: u8 = 1;

const BUSY: &str = "This computer is busy. Try again.";
const DEADLINE: Duration = Duration::from_secs(35);

/// Owns the relay across dial timeouts, dropped routes and host cancellation.
/// Closing runs on the binding runtime even when the last owner is synchronous.
pub(super) struct RelayEndpoint {
    pub socket: Endpoint,
    runtime: tokio::runtime::Handle,
}

impl RelayEndpoint {
    pub fn new(socket: Endpoint) -> Self {
        Self {
            socket,
            runtime: tokio::runtime::Handle::current(),
        }
    }
}

impl Drop for RelayEndpoint {
    fn drop(&mut self) {
        if !self.socket.is_closed() {
            let socket = self.socket.clone();
            self.runtime.spawn(async move { socket.close().await });
        }
    }
}

pub(super) async fn bind(key: SecretKey, relay: RelayUrl) -> Result<RelayEndpoint, String> {
    Endpoint::builder(presets::Minimal)
        .clear_ip_transports()
        .secret_key(key)
        .relay_mode(RelayMode::custom([relay]))
        .alpns(vec![ALPN.to_vec()])
        .bind()
        .await
        .map(RelayEndpoint::new)
        .map_err(|_| "Could not start the encrypted connection.".into())
}

pub(super) fn relay(origin: &str, account: &str) -> Result<RelayUrl, String> {
    if account.len() != 64 || !account.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Invalid account identity.".into());
    }
    let relay: RelayUrl = format!("{origin}/r/{account}/")
        .parse()
        .map_err(|_| "Invalid gateway address.")?;
    Ok(relay)
}

struct Link {
    id: String,
    grant_id: String,
    connection: Connection,
}

#[derive(Default)]
struct Access {
    lease: Option<Lease>,
    active: HashMap<String, RemoteGrant>,
    connections: HashMap<String, Link>,
    closed: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum Refusal {
    Offline,
    Denied,
}

impl Refusal {
    fn response(self) -> Response {
        match self {
            Self::Offline => Response::Error {
                message: "The computer is offline.".into(),
            },
            Self::Denied => Response::Denied,
        }
    }
}

impl Access {
    fn current(&self) -> bool {
        !self.closed && self.lease.as_ref().is_some_and(Lease::valid)
    }
    fn authorize(
        &self,
        device: &str,
        id: &str,
        grant_id: &str,
        scope: RemoteScope,
    ) -> Result<(), Refusal> {
        // A device may outlive our directory lease. It must reconnect,
        // not discard its draft as it would on a definitive revocation.
        if !self.current() {
            return Err(Refusal::Offline);
        }
        if self
            .connections
            .get(device)
            .is_some_and(|link| link.id == id && link.grant_id == grant_id)
            && self
                .active
                .get(device)
                .is_some_and(|g| g.request_id == grant_id && g.scopes.contains(&scope))
        {
            Ok(())
        } else {
            Err(Refusal::Denied)
        }
    }
    fn close(&mut self, device: &str) {
        if let Some(link) = self.connections.remove(device) {
            link.connection.close(1u32.into(), b"access ended");
        }
        self.active.remove(device);
    }
    fn close_all(&mut self) {
        for (_, link) in self.connections.drain() {
            link.connection.close(1u32.into(), b"offline");
        }
        self.lease = None;
        self.active.clear();
    }
}

pub(super) struct Hub {
    pub io: RemoteIo,
    engine: Engine,
    host: String,
    account: String,
    epoch: String,
    access: Mutex<Access>,
    updates: watch::Sender<Changes>,
    total: Semaphore,
    bulk: Semaphore,
    notices: Mutex<super::notices::Addresses>,
}
impl Hub {
    pub fn new(engine: Engine, profile: &Profile) -> Arc<Self> {
        Arc::new(Self {
            io: RemoteIo::new(),
            engine,
            host: profile.host_id.clone(),
            account: profile.account_id.clone(),
            epoch: Uuid::new_v4().to_string(),
            access: Mutex::default(),
            updates: watch::channel(Changes::default()).0,
            total: Semaphore::new(64),
            bulk: Semaphore::new(4),
            notices: Mutex::default(),
        })
    }
    pub fn sync(&self, profile: &Profile, snapshot: &RemoteDirectorySnapshot) {
        if let Ok(mut auth) = self.access.lock() {
            if auth.closed {
                return;
            }
            auth.lease = Some(Lease::from_snapshot(snapshot));
            auth.active = allowed(profile, snapshot);
            let Access {
                connections,
                active,
                ..
            } = &mut *auth;
            connections.retain(|device, link| {
                if active
                    .get(device)
                    .is_some_and(|g| g.request_id == link.grant_id)
                {
                    true
                } else {
                    link.connection.close(1u32.into(), b"membership ended");
                    false
                }
            });
        }
    }

    pub fn notification(
        &self,
        notice: &super::notices::Notice,
        grant: &RemoteGrant,
    ) -> Option<bytebite_code_contracts::RemoteDirectoryCall> {
        if !self.valid() {
            return None;
        }
        self.notices.lock().ok()?.insert(notice, grant)
    }
    pub fn connected(&self) -> Vec<String> {
        self.access
            .lock()
            .map(|a| a.connections.keys().cloned().collect())
            .unwrap_or_default()
    }
    pub fn valid(&self) -> bool {
        self.access.lock().is_ok_and(|a| a.current())
    }
    pub fn revoke(&self, device: &str) {
        if let Ok(mut auth) = self.access.lock() {
            auth.close(device);
        }
        self.io.revoke(device);
    }
    // A relay change invalidates connection identities, not the directory lease.
    pub fn rebind(&self) {
        if let Ok(mut auth) = self.access.lock() {
            for (_, link) in auth.connections.drain() {
                link.connection.close(0u32.into(), b"relay changed");
            }
        }
        self.io.disconnect_all();
    }
    pub fn disconnect(&self) {
        if let Ok(mut auth) = self.access.lock() {
            auth.close_all();
        }
        self.io.disconnect_all();
    }
    pub fn pause(&self) {
        if let Ok(mut auth) = self.access.lock() {
            auth.close_all();
        }
        self.io.revoke_all();
    }
    pub fn shutdown(&self) {
        if let Ok(mut auth) = self.access.lock() {
            auth.closed = true;
            auth.close_all();
        }
        self.io.shutdown();
    }
    pub fn notify(&self, event: &bytebite_code_contracts::EngineUpdate) {
        self.updates
            .send_if_modified(|changes| changes.observe(event));
    }
    pub fn resync(&self, updates: &bytebite_code_contracts::ProviderUpdates) {
        self.updates.send_modify(|changes| changes.resync(updates));
    }
    fn cursor(&self, value: u64) -> String {
        format!("{}-{value}", self.epoch)
    }

    pub async fn accept(self: Arc<Self>, ep: Endpoint) {
        let mut tasks = JoinSet::new();
        loop {
            tokio::select! {
                Some(_)=tasks.join_next()=>{},
                incoming=ep.accept()=>{
                    let Some(incoming)=incoming else{break};
                    if tasks.len()>=32 || !self.valid() {incoming.refuse();continue;}
                    let hub=self.clone();
                    tasks.spawn(async move{
                        let Ok(Ok(conn))=timeout(Duration::from_secs(10),incoming).await else{return};
                        hub.serve(conn).await;
                    });
                }
            }
        }
    }

    async fn serve(self: Arc<Self>, conn: Connection) {
        let device = conn.remote_id().to_string();
        let id = Uuid::new_v4().to_string();
        {
            let Ok(mut auth) = self.access.lock() else {
                return;
            };
            let Some(grant) = auth.active.get(&device).filter(|_| auth.current()) else {
                conn.close(1u32.into(), b"not admitted");
                return;
            };
            let grant_id = grant.request_id.clone();
            if let Some(old) = auth.connections.insert(
                device.clone(),
                Link {
                    id: id.clone(),
                    grant_id,
                    connection: conn.clone(),
                },
            ) {
                old.connection.close(0u32.into(), b"replaced");
                self.io.disconnect(&old.id);
            }
        }
        let peer = Arc::new(Peer {
            hub: self.clone(),
            device,
            id,
            hello: AtomicBool::new(false),
        });
        let mut requests = JoinSet::new();
        loop {
            tokio::select! {
                biased;
                _=conn.closed()=>break,
                Some(_)=requests.join_next()=>{},
                incoming=conn.accept_bi()=>{
                    let Ok((mut send,mut recv))=incoming else{break};
                    if requests.len()>=16{conn.close(2u32.into(),b"request limit");break}
                    let peer=peer.clone();
                    requests.spawn(async move{
                        let Ok(Ok(data))=timeout(Duration::from_secs(10),recv.read_to_end(MAX_REQUEST)).await else{return};
                        let Ok(frame)=serde_json::from_slice::<RemoteFrame>(&data) else{return};
                        let grant=frame.grant_id.clone();
                        let Ok(answer)=timeout(DEADLINE,peer.handle(frame)).await else{return};
                        if !matches!(answer,Response::Denied|Response::Incompatible) &&
                            peer.authorize(&grant,RemoteScope::Read).is_err(){return}
                        let Ok(bytes)=serde_json::to_vec(&answer) else{return};
                        let response=if bytes.len()<=MAX_RESPONSE{
                            // Compress each independent file block to avoid paying
                            // the base64 expansion on a metered or relayed link.
                            if matches!(answer,Response::Agent { .. } | Response::Io { reply: RemoteIoReply::Chunk {..} }) {
                                bytebite_code_remote_wire::encode_response(bytes)
                            } else {bytes}
                        }else{
                            br#"{"kind":"error","message":"Too large for remote viewing. Open on the host."}"#.to_vec()
                        };
                        if response.len() >= BULK_THRESHOLD {
                            let _ = send.set_priority(BULK_PRIORITY);
                        }
                        if let Ok(Ok(()))=timeout(Duration::from_secs(10),send.write_all(&response)).await{let _=send.finish();}
                    });
                }
            }
        }
        requests.abort_all();
        if let Ok(mut auth) = self.access.lock()
            && auth
                .connections
                .get(&peer.device)
                .is_some_and(|link| link.id == peer.id)
        {
            auth.connections.remove(&peer.device);
        }
        self.io.disconnect(&peer.id);
    }
}

struct Peer {
    hub: Arc<Hub>,
    device: String,
    id: String,
    hello: AtomicBool,
}
impl Peer {
    fn authorize(&self, grant: &str, scope: RemoteScope) -> Result<(), Refusal> {
        self.hub
            .access
            .lock()
            .map_err(|_| Refusal::Offline)?
            .authorize(&self.device, &self.id, grant, scope)
    }
    async fn handle(&self, frame: RemoteFrame) -> Response {
        let hub = &self.hub;
        if frame.version != VERSION {
            return Response::Incompatible;
        }
        if frame.host_id != hub.host
            || frame.account_id != hub.account
            || (!matches!(frame.operation, Op::Hello) && !self.hello.load(Ordering::Acquire))
        {
            return Response::Denied;
        }
        if let Err(reason) = self.authorize(&frame.grant_id, frame.operation.scope()) {
            return reason.response();
        }
        let Ok(_capacity) = hub.total.try_acquire() else {
            return Response::Error {
                message: BUSY.into(),
            };
        };
        let outcome = match frame.operation {
            Op::Hello => {
                let Ok(access) = hub.access.lock() else {
                    return Response::Denied;
                };
                let Some(grant) = access.active.get(&self.device) else {
                    return Response::Denied;
                };
                self.hello.store(true, Ordering::Release);
                return Response::Ready {
                    version: VERSION,
                    host_id: hub.host.clone(),
                    cursor: hub.cursor(hub.updates.borrow().revision),
                    scopes: grant.scopes.clone(),
                };
            }
            Op::Wait { cursor } => {
                let mut rx = hub.updates.subscribe();
                let previous = cursor
                    .rsplit_once('-')
                    .filter(|(epoch, _)| *epoch == hub.epoch)
                    .and_then(|(_, n)| n.parse::<u64>().ok());
                let current = rx.borrow_and_update().revision;
                if Some(current) != previous
                    || timeout(Duration::from_secs(12), rx.changed()).await.is_ok()
                {
                    // One bounded wake can represent a whole burst of tokens.
                    tokio::time::sleep(Duration::from_millis(85)).await;
                }
                let changes = rx.borrow();
                return Response::Changed {
                    cursor: hub.cursor(changes.revision),
                    session_ids: previous.and_then(|revision| changes.since(revision)),
                };
            }
            Op::OpenNotification { reference } => {
                return hub
                    .notices
                    .lock()
                    .ok()
                    .and_then(|cache| cache.resolve(&reference, &frame.grant_id))
                    .map(|session_id| Response::Notification { session_id })
                    .unwrap_or_else(|| Response::Error {
                        message:
                            "This notification expired. Check recent Sessions on this computer."
                                .into(),
                    });
            }
            Op::Agent { call } => {
                let principal = format!("{}:{}:{}", hub.account, hub.host, self.device);
                let update_read = match &call {
                    RemoteAgentCall::MarkRead { session_id, .. } => Some(session_id.clone()),
                    _ => None,
                };
                let guard = hub.clone();
                let device = self.device.clone();
                let connection = self.id.clone();
                let result = hub
                    .engine
                    .remote_call_if(&principal, &hub.account, call, move |scope| {
                        guard.access.lock().is_ok_and(|a| {
                            a.authorize(&device, &connection, &frame.grant_id, scope)
                                .is_ok()
                        })
                    })
                    .await;
                if let Some(id) = update_read
                    && matches!(result, Ok(RemoteAgentReply::Accepted))
                {
                    hub.updates.send_modify(|changes| changes.session(&id));
                }
                result.map(|reply| Response::Agent { reply })
            }
            Op::Io { call } => {
                let _bulk = if call.scope() != RemoteScope::Terminal {
                    let Ok(slot) = hub.bulk.try_acquire() else {
                        return Response::Error {
                            message: BUSY.into(),
                        };
                    };
                    Some(slot)
                } else {
                    None
                };
                let Ok((workspace, reservation)) =
                    hub.engine.reserve_remote_workspace(call.session_id())
                else {
                    return Response::Error {
                        message: "This Session’s workspace is unavailable.".into(),
                    };
                };
                if let Err(reason) = self.authorize(&frame.grant_id, call.scope()) {
                    return reason.response();
                }
                let scope = call.scope();
                hub.io
                    .call_if(
                        &self.device,
                        &self.id,
                        &workspace,
                        reservation,
                        call,
                        || self.authorize(&frame.grant_id, scope).is_ok(),
                    )
                    .await
                    .map(|reply| Response::Io { reply })
            }
        };
        outcome.unwrap_or_else(|message| Response::Error { message })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_expired_host_lease_does_not_revoke_a_clients_draft() {
        let mut snapshot = RemoteDirectorySnapshot {
            username: "user".into(),
            account_id: "account".into(),
            version: 1,
            theme: "system".into(),
            language: "en".into(),
            devices: vec![],
            pending: vec![],
            bindings: vec![],
            lease_until_ms: 0,
        };
        let mut access = Access {
            lease: Some(Lease::from_snapshot(&snapshot)),
            ..Access::default()
        };
        let wait = |access: &Access| {
            access
                .authorize("client", "link", "grant", RemoteScope::Read)
                .unwrap_err()
                .response()
        };
        assert!(matches!(wait(&access), Response::Error { .. }));
        // An authoritative snapshot with no grant is a real denial.
        snapshot.lease_until_ms = super::super::access::now_ms() + 45_000;
        access.lease = Some(Lease::from_snapshot(&snapshot));
        assert!(matches!(wait(&access), Response::Denied));
    }

    #[tokio::test]
    async fn cancelling_the_owner_closes_a_relay_even_with_an_acceptor_still_alive() {
        let socket = Endpoint::builder(presets::Minimal)
            .relay_mode(RelayMode::Disabled)
            .bind()
            .await
            .unwrap();
        let acceptor = socket.clone();
        let owner_socket = RelayEndpoint::new(socket);
        let owner = tokio::spawn(async move {
            let _socket = owner_socket;
            std::future::pending::<()>().await;
        });
        owner.abort();
        let _ = owner.await;
        timeout(Duration::from_secs(2), acceptor.closed())
            .await
            .unwrap();
    }
}
