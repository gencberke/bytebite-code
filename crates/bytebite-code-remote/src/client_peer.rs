//! Outbound only. The endpoint advertises no incoming protocols. Each operation
//! holds a specific connection, never a mutable "current host" across an await.
use super::{
    access::Lease,
    client_profile::Account,
    directory::DENIED,
    local_relay,
    peer::{self, FEATURE_SESSION_CONTROLS, LEGACY_VERSION, RelayEndpoint, VERSION, relay},
};
use bytebite_code_contracts::{
    RemoteClientConnection as Connected, RemoteDirectoryBinding as Binding,
    RemoteDirectorySnapshot as Snapshot, RemoteFrame, RemoteOperation as Op,
    RemoteResponse as Response, RemoteScope as Scope,
};
use bytebite_code_remote_wire::{
    ALPN, BULK_PRIORITY, BULK_THRESHOLD, MAX_REQUEST, MAX_RESPONSE, decode_response,
};
use iroh::{
    Endpoint, EndpointAddr, RelayMode, RelayUrl, SecretKey,
    endpoint::{Connection, presets},
};
use std::{
    collections::HashMap,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU8, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::{sync::Semaphore, time::timeout};

pub(super) const INTERRUPTED: &str =
    "Connection interrupted. Check the result on the computer before trying again.";
pub(super) const CHANGED: &str = "This pairing changed. Check the computer and its permissions.";
const INCOMPATIBLE: &str = "Update ByteBite Code on both computers to reconnect.";

/// The one relay connection of this device key. A relay delivers to a single
/// endpoint per key, so every computer has to be reached from the same one.
pub(super) struct Line {
    endpoint: RelayEndpoint,
    relay: RelayUrl,
    observed: Option<RelayUrl>,
    local: bool,
    active: AtomicUsize,
}

impl Line {
    pub fn closed(&self) -> bool {
        self.endpoint.socket.is_closed()
    }
    /// Ends every connection on it. The next dial binds a new one.
    pub fn close(&self) {
        let socket = self.endpoint.socket.clone();
        tokio::spawn(async move { socket.close().await });
    }
    pub fn is_local(&self) -> bool {
        self.local
    }

    fn monitor(self: &Arc<Self>, origin: &str, account: &str) {
        if !local_relay::supported(origin) {
            return;
        }
        let weak = Arc::downgrade(self);
        let origin = origin.to_owned();
        let account = account.to_owned();
        tokio::spawn(async move {
            use iroh::Watcher;
            let mut monitor = local_relay::Monitor::default();
            loop {
                let Some(line) = weak.upgrade() else { break };
                if line.closed() {
                    break;
                }
                let socket = line.endpoint.socket.clone();
                let connected = line.active.load(Ordering::Relaxed);
                drop(line);
                let wait = monitor_wait(&monitor, connected);
                // A relay that is already lost would end this wait at once, and
                // its loss counts only when it lasts.
                let linked = socket.home_relay_status().get();
                let linked = linked.iter().any(|relay| relay.is_connected());
                tokio::select! {
                    _=tokio::time::sleep(wait)=>{},
                    _=peer::relay_lost(&socket), if linked=>{},
                    _=socket.closed()=>{},
                }
                let Some(line) = weak.upgrade() else { break };
                if line.closed() {
                    break;
                }
                let latest = local_relay::discover(&origin, &account).await;
                let online = !line.local
                    || line
                        .endpoint
                        .socket
                        .home_relay_status()
                        .get()
                        .iter()
                        .any(|r| r.is_connected());
                if monitor.rebind(&line.observed, &latest, line.local, online) {
                    line.close();
                    break;
                }
            }
        });
    }
}

/// An idle line checks the registration less often; an active one keeps the
/// route fresh while it is in use.
fn monitor_wait(monitor: &local_relay::Monitor, active: usize) -> Duration {
    monitor.wait(active > 0)
}

/// What a dial needs of the account, so it never holds the account's lock.
#[derive(Clone)]
pub(super) struct Dialer {
    origin: String,
    account: String,
    key: SecretKey,
}

impl Dialer {
    pub fn new(account: &Account) -> Self {
        Self {
            origin: account.directory.origin.clone(),
            account: account.member.snapshot.account_id.clone(),
            key: account.key.clone(),
        }
    }

    /// Prefers a relay of the same user on this machine.
    pub async fn bind(&self) -> Result<Arc<Line>, String> {
        let observed = local_relay::discover(&self.origin, &self.account).await;
        match observed.clone() {
            Some(relay) => self.line(relay, observed, true).await,
            None => self.bind_public(None).await,
        }
    }

    /// Leaves a local relay that did not answer.
    pub async fn bind_public(&self, failed: Option<&Line>) -> Result<Arc<Line>, String> {
        let relay = relay(&self.origin, &self.account)?;
        self.line(relay, failed.and_then(|line| line.observed.clone()), false)
            .await
    }

    async fn line(
        &self,
        relay: RelayUrl,
        observed: Option<RelayUrl>,
        local: bool,
    ) -> Result<Arc<Line>, String> {
        let endpoint = Endpoint::builder(presets::Minimal)
            .clear_ip_transports()
            .secret_key(self.key.clone())
            .relay_mode(RelayMode::custom([relay.clone()]))
            .bind()
            .await
            .map_err(|_| INTERRUPTED)?;
        let line = Arc::new(Line {
            endpoint: RelayEndpoint::new(endpoint),
            relay,
            observed,
            local,
            active: AtomicUsize::new(0),
        });
        line.monitor(&self.origin, &self.account);
        Ok(line)
    }

    pub async fn connect(&self, line: &Arc<Line>, grant: Binding) -> Result<Greeting, String> {
        let id = grant.host_id.parse().map_err(|_| CHANGED)?;
        timeout(
            Duration::from_secs(if line.local { 4 } else { 13 }),
            async {
                let connection = line
                    .endpoint
                    .socket
                    .connect(
                        EndpointAddr::new(id).with_relay_url(line.relay.clone()),
                        ALPN,
                    )
                    .await
                    .map_err(|_| INTERRUPTED)?;
                if connection.remote_id() != id {
                    return Err(CHANGED.into());
                }
                let peer = Arc::new(Peer {
                    line: line.clone(),
                    connection,
                    account: self.account.clone(),
                    grant,
                    capacity: Semaphore::new(12),
                    version: AtomicU8::new(VERSION),
                    features: OnceLock::new(),
                });
                line.active.fetch_add(1, Ordering::Relaxed);
                let response = peer.exchange(Op::Hello).await?;
                let response = if let Some(next) = retry_version(VERSION, &response) {
                    peer.version.store(next, Ordering::Release);
                    peer.exchange(Op::Hello).await?
                } else {
                    response
                };
                match response {
                    Response::Ready {
                        cursor, features, ..
                    } => {
                        let _ = peer.features.set(features);
                        Ok((peer, cursor))
                    }
                    Response::Denied => Err(DENIED.into()),
                    Response::Error { message } => Err(message),
                    _ => Err(INCOMPATIBLE.into()),
                }
            },
        )
        .await
        .map_err(|_| INTERRUPTED)?
    }
}

fn retry_version(version: u8, response: &Response) -> Option<u8> {
    (version == VERSION && matches!(response, Response::Incompatible)).then_some(LEGACY_VERSION)
}

/// An accepted connection and the cursor its change stream starts from.
pub(super) type Greeting = (Arc<Peer>, String);

pub(super) struct Peer {
    line: Arc<Line>,
    connection: Connection,
    account: String,
    grant: Binding,
    /// A busy computer never takes the slots of another one.
    pub capacity: Semaphore,
    version: AtomicU8,
    features: OnceLock<Option<Vec<String>>>,
}

impl Drop for Peer {
    fn drop(&mut self) {
        self.line.active.fetch_sub(1, Ordering::Relaxed);
        self.close();
    }
}

impl Peer {
    fn close(&self) {
        self.connection.close(0u32.into(), b"left");
    }
    pub fn needs_session_controls(operation: &Op) -> bool {
        matches!(operation, Op::Agent { call } if call.requires_session_controls())
    }
    pub fn permits(&self, operation: &Op) -> bool {
        operation_permitted(
            &self.grant.scopes,
            self.features.get().and_then(|features| features.as_deref()),
            operation,
            Self::needs_session_controls(operation),
        )
    }
    pub fn features(&self) -> Option<Vec<String>> {
        self.features.get().cloned().flatten()
    }
    pub async fn exchange(&self, operation: Op) -> Result<Response, String> {
        let deadline = if matches!(operation, Op::Wait { .. }) {
            21
        } else {
            40
        };
        let version = self.version.load(Ordering::Acquire);
        let frame = RemoteFrame {
            version,
            account_id: self.account.clone(),
            host_id: self.grant.host_id.clone(),
            grant_id: self.grant.request_id.clone(),
            operation,
        };
        let bytes = serde_json::to_vec(&frame).map_err(|_| CHANGED)?;
        if bytes.len() > MAX_REQUEST {
            return Ok(Response::Error {
                message: "This request is too large for Remote.".into(),
            });
        }
        let result = timeout(Duration::from_secs(deadline), async {
            let (mut send, mut recv) = self.connection.open_bi().await.ok()?;
            if bytes.len() >= BULK_THRESHOLD {
                let _ = send.set_priority(BULK_PRIORITY);
            }
            send.write_all(&bytes).await.ok()?;
            send.finish().ok()?;
            let bytes = decode_response(recv.read_to_end(MAX_RESPONSE).await.ok()?)?;
            serde_json::from_slice::<Response>(&bytes).ok()
        })
        .await
        .ok()
        .flatten()
        .ok_or(INTERRUPTED)?;
        if matches!(result, Response::Ready { .. }) && !ready(&self.grant, &result, version) {
            return Err(INCOMPATIBLE.into());
        }
        Ok(result)
    }
}

fn feature_enabled(features: Option<&[String]>, feature: &str) -> bool {
    features.is_some_and(|features| features.iter().any(|item| item == feature))
}

fn operation_permitted(
    scopes: &[Scope],
    features: Option<&[String]>,
    operation: &Op,
    controls: bool,
) -> bool {
    scopes.contains(&operation.scope())
        && (!controls || feature_enabled(features, FEATURE_SESSION_CONTROLS))
}

fn ready(grant: &Binding, response: &Response, version: u8) -> bool {
    matches!(response,Response::Ready{version: ready_version,host_id,scopes,..}
        if matches!(version, LEGACY_VERSION | VERSION) && *ready_version==version && *host_id==grant.host_id && scopes.len()==grant.scopes.len()
            && grant.scopes.iter().all(|s|scopes.contains(s)) && scopes.contains(&Scope::Read))
}

struct Route {
    target: Binding,
    peer: Option<Arc<Peer>>,
    cursor: String,
    /// The dial that may publish. A replaced or forgotten one cannot.
    dialing: Option<u64>,
    failures: u32,
    retry: Option<Instant>,
    ended: bool,
    message: Option<String>,
}

impl Route {
    fn new(target: Binding) -> Self {
        Self {
            target,
            peer: None,
            cursor: String::new(),
            dialing: None,
            failures: 0,
            retry: None,
            ended: false,
            message: None,
        }
    }
    fn disconnect(&mut self) {
        self.dialing = None;
        if let Some(peer) = self.peer.take() {
            peer.close()
        }
    }
    fn receive(&mut self, response: &Response) {
        match response {
            // A failed local slot reservation does not close a healthy route.
            // Its status must reflect the last Wait, not only the initial Hello.
            Response::Changed { cursor, .. } => self.cursor.clone_from(cursor),
            Response::Denied => {
                self.disconnect();
                self.ended = true;
            }
            Response::Incompatible => {
                self.disconnect();
                self.postpone(INCOMPATIBLE.into());
            }
            _ => {}
        }
    }
    fn postpone(&mut self, message: String) {
        self.failures += 1;
        let wait = Duration::from_secs(2 << self.failures.min(5));
        self.retry = Some(Instant::now() + wait);
        self.message = Some(message);
    }
}

pub(super) struct Dial {
    pub generation: u64,
    pub binding: Binding,
    pub id: u64,
}

/// Every computer that granted access, each pinned to its own grant. One that
/// fails or refuses never touches another. The directory lease covers them all.
#[derive(Default)]
pub(super) struct Routes {
    generation: u64,
    pub sign_outs: usize,
    dials: u64,
    lease: Option<Lease>,
    routes: HashMap<String, Route>,
}

/// The gateway forgets every key on another device. Self-removal belongs
/// to SignOut, which also clears local credentials.
pub(super) fn other_device<'a>(
    snapshot: &'a Snapshot,
    client: &str,
    endpoint: &str,
) -> Result<Vec<&'a str>, String> {
    let group = |id: &str| {
        snapshot
            .devices
            .iter()
            .find(|key| key.endpoint_id == id)
            .map(|key| key.device_id.as_deref().unwrap_or(&key.endpoint_id))
            .ok_or(CHANGED)
    };
    let target = group(endpoint)?;
    if target == group(client)? {
        return Err(CHANGED.into());
    }
    Ok(snapshot
        .devices
        .iter()
        .filter(|key| key.device_id.as_deref().unwrap_or(&key.endpoint_id) == target)
        .map(|key| key.endpoint_id.as_str())
        .collect())
}

impl Routes {
    /// A snapshot belongs to the account that requested it. Sign-out
    /// invalidates the request before waiting for the account lock.
    pub fn active_generation(&self) -> Result<u64, String> {
        if self.sign_outs == 0 {
            Ok(self.generation)
        } else {
            Err(CHANGED.into())
        }
    }

    pub fn ensure_current(&self, generation: u64) -> Result<(), String> {
        if self.active_generation()? == generation {
            Ok(())
        } else {
            Err(CHANGED.into())
        }
    }

    pub fn ensure_dial(&self, dial: &Dial) -> Result<(), String> {
        self.ensure_current(dial.generation)?;
        self.routes
            .get(&dial.binding.request_id)
            .filter(|route| route.dialing == Some(dial.id))
            .map(|_| ())
            .ok_or_else(|| CHANGED.into())
    }

    pub fn forget(&mut self, endpoints: &[&str]) {
        self.retain(|binding| !endpoints.contains(&binding.host_id.as_str()));
    }

    fn retain(&mut self, granted: impl Fn(&Binding) -> bool) {
        self.routes.retain(|_, route| {
            let kept = granted(&route.target);
            if !kept {
                route.disconnect();
            }
            kept
        });
    }

    /// Forgets everything. A dial already under way can no longer publish.
    pub fn clear(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.disconnect();
        self.routes.clear();
    }
    pub fn disconnect(&mut self) {
        self.lease = None;
        for route in self.routes.values_mut() {
            route.disconnect();
        }
    }
    pub fn sync_failed(&mut self, denied: bool) {
        if denied {
            self.clear();
        } else if !self.leased() {
            self.disconnect();
        }
    }
    pub(super) fn leased(&self) -> bool {
        self.lease.as_ref().is_some_and(Lease::valid)
    }
    fn live(&self, route: &Route) -> Option<Arc<Peer>> {
        route
            .peer
            .as_ref()
            .filter(|p| self.leased() && p.connection.close_reason().is_none())
            .cloned()
    }
    pub fn require(&self, host: &str, grant: &str) -> Result<Arc<Peer>, String> {
        self.routes
            .get(grant)
            .filter(|route| route.target.host_id == host)
            .and_then(|route| self.live(route))
            .ok_or_else(|| INTERRUPTED.into())
    }
    /// Whether another computer is reached or still being dialed on the line.
    pub fn uses(&self, line: &Arc<Line>, dial: &Dial) -> bool {
        self.routes.values().any(|route| {
            self.live(route).is_some_and(|p| Arc::ptr_eq(&p.line, line))
                || route.dialing.is_some_and(|id| id != dial.id)
        })
    }
    pub fn idle(&self) -> bool {
        self.routes
            .values()
            .all(|route| route.dialing.is_none() && self.live(route).is_none())
    }
    pub fn finish(
        &mut self,
        peer: &Arc<Peer>,
        result: Result<Response, String>,
    ) -> Result<Response, String> {
        let leased = self.leased();
        let route = self
            .routes
            .get_mut(&peer.grant.request_id)
            .filter(|route| route.peer.as_ref().is_some_and(|p| Arc::ptr_eq(p, peer)))
            .ok_or(INTERRUPTED)?;
        if !leased || peer.connection.close_reason().is_some() || result.is_err() {
            route.disconnect();
            return result.and(Err(INTERRUPTED.into()));
        }
        if let Ok(response) = &result {
            route.receive(response);
        }
        result
    }
    /// Follows an authoritative snapshot and returns the computers to dial.
    pub fn refresh(&mut self, snapshot: &Snapshot, client: &str) -> Vec<Dial> {
        self.lease = Some(Lease::from_snapshot(snapshot));
        // A replaced grant is another pairing. It starts without the old route.
        self.retain(|target| snapshot.bindings.iter().any(|b| same_grant(b, target)));
        let mut due = Vec::new();
        for binding in snapshot.bindings.iter().filter(|b| b.client_id == client) {
            let route = self
                .routes
                .entry(binding.request_id.clone())
                .or_insert_with(|| Route::new(binding.clone()));
            if !same_grant(&route.target, binding) {
                continue;
            }
            if !binding.active {
                route.disconnect();
                route.failures = 0;
                route.retry = None;
                route.message = None;
                continue;
            }
            let live = route
                .peer
                .as_ref()
                .is_some_and(|p| p.connection.close_reason().is_none());
            if live
                || route.ended
                || route.dialing.is_some()
                || route.retry.is_some_and(|at| Instant::now() < at)
            {
                continue;
            }
            route.disconnect();
            self.dials += 1;
            route.dialing = Some(self.dials);
            due.push(Dial {
                generation: self.generation,
                binding: binding.clone(),
                id: self.dials,
            });
        }
        due
    }
    /// The user asked for this computer: forget what kept it from being dialed.
    pub fn retry(&mut self, host: &str, grant: &str) {
        if let Some(route) = self.routes.get_mut(grant)
            && route.target.host_id == host
        {
            route.ended = false;
            route.retry = None;
        }
    }
    /// The result of a computer the user asked for, once its dial is over.
    pub fn outcome(&self, grant: &str) -> Option<Result<(), String>> {
        let Some(route) = self.routes.get(grant) else {
            return Some(Err(CHANGED.into()));
        };
        if self.live(route).is_some() {
            return Some(Ok(()));
        }
        if route.dialing.is_some() {
            return None;
        }
        Some(Err(route.message.clone().unwrap_or(INTERRUPTED.into())))
    }
    pub fn settle(&mut self, dial: &Dial, result: Result<Greeting, String>) {
        let leased = self.leased();
        // Dropping the peer of a dial nobody waits for closes it.
        let Some(route) = self
            .routes
            .get_mut(&dial.binding.request_id)
            .filter(|route| route.dialing == Some(dial.id))
        else {
            return;
        };
        route.dialing = None;
        match result {
            Ok((peer, cursor)) if leased => {
                route.peer = Some(peer);
                route.cursor = cursor;
                route.failures = 0;
                route.retry = None;
                route.message = None;
            }
            Ok(_) => {}
            // Right after an approval the computer may not know the grant yet.
            Err(message) if message == DENIED => {
                route.postpone(CHANGED.into());
                route.ended = route.failures >= 3;
            }
            Err(message) => route.postpone(message),
        }
    }
    pub fn status(&self) -> Vec<Connected> {
        let mut entries: Vec<_> = self
            .routes
            .values()
            .map(|route| {
                let live = self.live(route);
                Connected {
                    host_id: route.target.host_id.clone(),
                    grant_id: route.target.request_id.clone(),
                    connected: live.is_some(),
                    cursor: route.cursor.clone(),
                    ended: route.ended,
                    message: route.message.clone(),
                    features: live.and_then(|peer| peer.features()),
                }
            })
            .collect();
        entries.sort_by(|a, b| a.grant_id.cmp(&b.grant_id));
        entries
    }
}
fn same_grant(a: &Binding, b: &Binding) -> bool {
    a.host_id == b.host_id
        && a.client_id == b.client_id
        && a.request_id == b.request_id
        && a.scopes == b.scopes
}

#[cfg(test)]
mod tests {
    use super::*;
    fn grant(host: &str, request: &str) -> Binding {
        Binding {
            host_id: host.into(),
            client_id: "client".into(),
            request_id: request.into(),
            active: true,
            scopes: vec![Scope::Read],
        }
    }
    #[test]
    fn an_idle_client_line_waits_longer_between_route_checks() {
        let monitor = local_relay::Monitor::default();
        assert_eq!(monitor_wait(&monitor, 0), Duration::from_secs(15));
        assert_eq!(monitor_wait(&monitor, 1), Duration::from_secs(2));
    }

    fn snapshot(bindings: Vec<Binding>) -> Snapshot {
        Snapshot {
            username: "user".into(),
            account_id: "account".into(),
            version: 1,
            theme: "system".into(),
            language: "en".into(),
            devices: vec![],
            pending: vec![],
            bindings,
            lease_until_ms: super::super::access::now_ms() + 45_000,
        }
    }
    fn hosts(due: &[Dial]) -> Vec<&str> {
        due.iter().map(|d| d.binding.host_id.as_str()).collect()
    }
    #[test]
    fn forgetting_another_device_ends_only_its_routes_and_pending_dials() {
        use bytebite_code_contracts::{RemoteDirectoryDevice, RemoteRole};
        let key = |endpoint: &str, group: Option<&str>, role| RemoteDirectoryDevice {
            endpoint_id: endpoint.into(),
            device_id: group.map(str::to_owned),
            kind: None,
            role,
            label: endpoint.into(),
            suspended: false,
            online: true,
            last_seen_ms: 0,
        };
        let mut directory = snapshot(vec![
            grant("server", "a"),
            grant("second", "b"),
            grant("laptop", "c"),
        ]);
        directory.devices = vec![
            key("client", Some("this"), RemoteRole::Client),
            key("local-host", Some("this"), RemoteRole::Host),
            key("other-client", Some("remote"), RemoteRole::Client),
            key("server", Some("remote"), RemoteRole::Host),
            key("second", Some("remote"), RemoteRole::Host),
            key("laptop", None, RemoteRole::Host),
        ];
        for invalid in ["client", "local-host", "missing"] {
            assert!(other_device(&directory, "client", invalid).is_err());
        }
        let mut routes = Routes::default();
        let due = routes.refresh(&directory, "client");
        routes.forget(&other_device(&directory, "client", "other-client").unwrap());
        for dial in &due[..2] {
            assert!(routes.ensure_dial(dial).is_err());
            routes.settle(dial, Err(INTERRUPTED.into()));
            assert_eq!(
                routes.outcome(&dial.binding.request_id),
                Some(Err(CHANGED.into()))
            );
        }
        assert!(routes.ensure_dial(&due[2]).is_ok());
        assert!(routes.outcome("c").is_none());
        assert_eq!(routes.status().len(), 1);
        routes.forget(&other_device(&directory, "client", "laptop").unwrap());
        assert!(routes.status().is_empty());
    }
    #[test]
    fn resumed_watch_sees_the_last_change_on_the_same_route() {
        let mut routes = Routes::default();
        routes.refresh(
            &snapshot(vec![grant("server", "a"), grant("laptop", "b")]),
            "client",
        );
        let route = routes.routes.get_mut("a").unwrap();
        route.cursor = "epoch-1".into();
        route.receive(&Response::Changed {
            cursor: "epoch-2".into(),
            session_ids: Some(vec!["session".into()]),
        });
        // A busy local slot can interrupt the next Wait without closing the route.
        // Status must tell a returning UI that its last applied cursor is current.
        routes.refresh(
            &snapshot(vec![grant("server", "a"), grant("laptop", "b")]),
            "client",
        );
        let status = routes.status();
        assert_eq!(status[0].cursor, "epoch-2");
        assert_eq!(status[1].cursor, "");
    }

    #[test]
    fn every_online_computer_is_dialed_once_and_one_failure_holds_back_only_itself() {
        let mut routes = Routes::default();
        let both = snapshot(vec![grant("server", "a"), grant("laptop", "b")]);
        let due = routes.refresh(&both, "client");
        assert_eq!(hosts(&due), ["server", "laptop"]);
        assert!(routes.refresh(&both, "client").is_empty());
        routes.settle(&due[0], Err(INTERRUPTED.into()));
        assert!(routes.refresh(&both, "client").is_empty());
        assert!(routes.outcome("b").is_none());
        // A refusal right after an approval is retried. A repeated one ends it.
        routes.settle(&due[1], Err(DENIED.into()));
        assert!(routes.status().iter().all(|c| !c.ended));
        for _ in 0..2 {
            routes.retry("laptop", "b");
            let again = routes.refresh(&both, "client").remove(0);
            routes.settle(&again, Err(DENIED.into()));
        }
        routes.retry("server", "a");
        assert_eq!(hosts(&routes.refresh(&both, "client")), ["server"]);
        // A computer that refused stays closed until the user asks for it.
        routes.retry("laptop", "a");
        assert!(routes.status().iter().any(|c| c.grant_id == "b" && c.ended));
        routes.retry("laptop", "b");
        assert_eq!(hosts(&routes.refresh(&both, "client")), ["laptop"]);
    }
    #[test]
    fn only_grants_of_this_device_are_dialed() {
        let mut other = grant("server", "a");
        other.client_id = "another".into();
        let mut routes = Routes::default();
        assert!(routes.refresh(&snapshot(vec![other]), "client").is_empty());
        assert!(routes.status().is_empty());
    }
    #[test]
    fn an_offline_computer_discards_the_previous_dial_before_coming_online() {
        let mut routes = Routes::default();
        let mut one = snapshot(vec![grant("server", "a")]);
        let stale = routes.refresh(&one, "client").remove(0);
        one.bindings[0].active = false;
        assert!(routes.refresh(&one, "client").is_empty());
        routes.settle(&stale, Err(DENIED.into()));
        one.bindings[0].active = true;
        assert_eq!(hosts(&routes.refresh(&one, "client")), ["server"]);
    }

    #[test]
    fn a_late_dial_cannot_publish_after_removal_sign_out_or_a_newer_dial() {
        let mut routes = Routes::default();
        let one = snapshot(vec![grant("server", "a")]);
        let stale = routes.refresh(&one, "client").remove(0);
        assert!(routes.refresh(&snapshot(vec![]), "client").is_empty());
        let next = routes.refresh(&one, "client").remove(0);
        routes.settle(&stale, Err(DENIED.into()));
        assert!(routes.outcome("a").is_none());
        let before = routes.generation;
        routes.clear();
        assert_ne!(routes.generation, before);
        routes.settle(&next, Err(DENIED.into()));
        assert!(routes.status().is_empty());
        assert!(routes.require("server", "a").is_err());
    }
    #[test]
    fn interrupted_sync_retains_only_an_unexpired_lease_and_denial_clears_every_route() {
        let mut routes = Routes::default();
        let mut one = snapshot(vec![grant("server", "a")]);
        routes.refresh(&one, "client");
        routes.sync_failed(false);
        assert!(routes.leased());
        one.lease_until_ms = 0;
        routes.refresh(&one, "client");
        routes.sync_failed(false);
        assert!(routes.lease.is_none());
        assert_eq!(routes.status().len(), 1);
        routes.sync_failed(true);
        assert!(routes.status().is_empty());
    }
    #[test]
    fn a_route_survives_offline_but_never_follows_a_replacement_grant() {
        let mut routes = Routes::default();
        let mut one = snapshot(vec![grant("server", "a")]);
        let due = routes.refresh(&one, "client");
        routes.settle(&due[0], Err(INTERRUPTED.into()));
        one.bindings[0].active = false;
        assert!(routes.refresh(&one, "client").is_empty());
        // Back online: no wait is left from the failure before.
        one.bindings[0].active = true;
        assert_eq!(hosts(&routes.refresh(&one, "client")), ["server"]);
        one.bindings[0].request_id = "replacement".into();
        let due = routes.refresh(&one, "client");
        assert_eq!(due[0].binding.request_id, "replacement");
        assert!(routes.require("server", "a").is_err());
        assert_eq!(routes.status().len(), 1);
    }
    #[test]
    fn handshake_requires_pinned_host_protocol_and_exact_scopes() {
        let grant = Binding {
            host_id: "host".into(),
            client_id: "client".into(),
            request_id: "id".into(),
            active: true,
            scopes: vec![Scope::Read],
        };
        let hello = |version, id: &str, scopes, features| Response::Ready {
            version,
            host_id: id.into(),
            scopes,
            cursor: "cursor".into(),
            features,
        };
        assert!(ready(
            &grant,
            &hello(
                VERSION,
                "host",
                vec![Scope::Read],
                Some(vec!["catalog".into()])
            ),
            VERSION
        ));
        assert!(ready(
            &grant,
            &hello(LEGACY_VERSION, "host", vec![Scope::Read], None),
            LEGACY_VERSION
        ));
        assert!(!ready(
            &grant,
            &hello(LEGACY_VERSION, "host", vec![Scope::Read], None),
            VERSION
        ));
        assert!(!ready(
            &grant,
            &hello(VERSION, "host", vec![Scope::Read], None),
            LEGACY_VERSION
        ));
        assert!(!ready(
            &grant,
            &hello(VERSION, "other", vec![Scope::Read], None),
            VERSION
        ));
        assert!(!ready(
            &grant,
            &hello(VERSION + 1, "host", vec![Scope::Read], None),
            VERSION + 1
        ));
        assert!(!ready(
            &grant,
            &hello(VERSION, "host", vec![Scope::Read, Scope::Terminal], None),
            VERSION
        ));
    }

    #[test]
    fn hello_downgrades_only_on_an_explicit_incompatible_from_v2() {
        assert_eq!(
            retry_version(VERSION, &Response::Incompatible),
            Some(LEGACY_VERSION)
        );
        assert_eq!(retry_version(LEGACY_VERSION, &Response::Incompatible), None);
        assert_eq!(retry_version(VERSION, &Response::Denied), None);
        assert_eq!(
            retry_version(
                VERSION,
                &Response::Error {
                    message: "busy".into()
                }
            ),
            None
        );
        assert_eq!(
            retry_version(
                VERSION,
                &Response::Ready {
                    version: VERSION,
                    cursor: String::new(),
                    host_id: "host".into(),
                    scopes: vec![Scope::Read],
                    features: None,
                }
            ),
            None
        );
    }

    #[test]
    fn session_controls_need_the_negotiated_feature_and_operate_scope() {
        let call = Op::Agent {
            call: bytebite_code_contracts::RemoteAgentCall::Stop {
                session_id: "session".into(),
                turn_id: "turn".into(),
            },
        };
        let features = vec![FEATURE_SESSION_CONTROLS.to_owned()];
        assert!(operation_permitted(
            &[Scope::Read, Scope::Operate],
            Some(features.as_slice()),
            &call,
            true
        ));
        assert!(!operation_permitted(
            &[Scope::Read, Scope::Operate],
            None,
            &call,
            true
        ));
        let old = vec!["catalog".to_owned()];
        assert!(!operation_permitted(
            &[Scope::Read, Scope::Operate],
            Some(old.as_slice()),
            &call,
            true
        ));
        assert!(!operation_permitted(
            &[Scope::Read],
            Some(features.as_slice()),
            &call,
            true
        ));
        // Existing calls keep working without the new feature.
        assert!(operation_permitted(
            &[Scope::Read, Scope::Operate],
            None,
            &call,
            false
        ));
    }
}
