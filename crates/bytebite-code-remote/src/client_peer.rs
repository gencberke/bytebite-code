//! Outbound only. The endpoint advertises no incoming protocols. Each operation
//! holds a specific connection, never a mutable "current host" across an await.
use super::{
    access::Lease,
    client_profile::Account,
    local_relay,
    peer::{RelayEndpoint, VERSION, relay},
};
use bytebite_code_contracts::{
    RemoteDirectoryBinding as Binding, RemoteDirectorySnapshot as Snapshot, RemoteFrame,
    RemoteOperation as Op, RemoteResponse as Response, RemoteScope as Scope,
};
use bytebite_code_remote_wire::{
    ALPN, BULK_PRIORITY, BULK_THRESHOLD, MAX_REQUEST, MAX_RESPONSE, decode_response,
};
use iroh::{
    Endpoint, EndpointAddr, RelayMode, RelayUrl,
    endpoint::{Connection, presets},
};
use std::{sync::Arc, time::Duration};
use tokio::time::timeout;

pub(super) const INTERRUPTED: &str =
    "Connection interrupted. Check the result on the computer before trying again.";
pub(super) const CHANGED: &str = "This pairing changed. Check the computer and its permissions.";
const INCOMPATIBLE: &str = "Update ByteBite Code on both computers to reconnect.";

pub(super) struct Peer {
    endpoint: RelayEndpoint,
    connection: Connection,
    account: String,
    grant: Binding,
}

impl Peer {
    pub async fn open(account: &Account, grant: Binding) -> Result<(Arc<Self>, Response), String> {
        let origin = &account.directory.origin;
        let account_id = &account.member.snapshot.account_id;
        let public = relay(origin, account_id)?;
        let observed = local_relay::discover(origin, account_id).await;
        if let Some(local) = observed.clone() {
            match Self::connect(account, grant.clone(), local, 4).await {
                Ok((peer, reply)) => {
                    peer.monitor(origin, observed, true);
                    return Ok((peer, reply));
                }
                Err(error) if error == INTERRUPTED => {}
                Err(error) => return Err(error),
            }
        }
        let (peer, reply) = Self::connect(account, grant, public, 13).await?;
        peer.monitor(origin, observed, false);
        Ok((peer, reply))
    }

    fn monitor(self: &Arc<Self>, origin: &str, observed: Option<RelayUrl>, local: bool) {
        if !local_relay::supported(origin) {
            return;
        }
        let weak = Arc::downgrade(self);
        let origin = origin.to_owned();
        tokio::spawn(async move {
            use iroh::Watcher;
            let mut monitor = local_relay::Monitor::default();
            loop {
                tokio::time::sleep(Duration::from_secs(2)).await;
                let Some(peer) = weak.upgrade() else { break };
                if peer.connection.close_reason().is_some() {
                    break;
                }
                let latest = local_relay::discover(&origin, &peer.account).await;
                let online = !local
                    || peer
                        .endpoint
                        .socket
                        .home_relay_status()
                        .get()
                        .iter()
                        .any(|r| r.is_connected());
                if monitor.rebind(&observed, &latest, local, online) {
                    peer.close();
                    break;
                }
            }
        });
    }

    async fn connect(
        account: &Account,
        grant: Binding,
        relay: RelayUrl,
        seconds: u64,
    ) -> Result<(Arc<Self>, Response), String> {
        let id = grant.host_id.parse().map_err(|_| CHANGED)?;
        let account_id = &account.member.snapshot.account_id;
        timeout(Duration::from_secs(seconds), async {
            let endpoint = Endpoint::builder(presets::Minimal)
                .clear_ip_transports()
                .secret_key(account.key.clone())
                .relay_mode(RelayMode::custom([relay.clone()]))
                .bind()
                .await
                .map_err(|_| INTERRUPTED)?;
            let endpoint = RelayEndpoint::new(endpoint);
            let connection = endpoint
                .socket
                .connect(EndpointAddr::new(id).with_relay_url(relay), ALPN)
                .await
                .map_err(|_| INTERRUPTED)?;
            if connection.remote_id() != id {
                return Err(CHANGED.into());
            }
            let peer = Arc::new(Self {
                endpoint,
                connection,
                account: account_id.clone(),
                grant,
            });
            let response = peer.exchange(Op::Hello).await?;
            if !ready(&peer.grant, &response) {
                return Err(INCOMPATIBLE.into());
            }
            Ok((peer, response))
        })
        .await
        .map_err(|_| INTERRUPTED)?
    }
    fn close(&self) {
        self.connection.close(0u32.into(), b"left");
    }
    pub fn permits(&self, operation: &Op) -> bool {
        self.grant.scopes.contains(&operation.scope())
    }
    pub async fn exchange(&self, operation: Op) -> Result<Response, String> {
        let deadline = if matches!(operation, Op::Wait { .. }) {
            21
        } else {
            40
        };
        let frame = RemoteFrame {
            version: VERSION,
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
        if matches!(result, Response::Ready { .. }) && !ready(&self.grant, &result) {
            return Err(INCOMPATIBLE.into());
        }
        Ok(result)
    }
}

fn ready(grant: &Binding, response: &Response) -> bool {
    matches!(response,Response::Ready{version:VERSION,host_id,scopes,..}
        if *host_id==grant.host_id && scopes.len()==grant.scopes.len()
            && grant.scopes.iter().all(|s|scopes.contains(s)) && scopes.contains(&Scope::Read))
}

#[derive(Default)]
pub(super) struct Route {
    pub generation: u64,
    pub target: Option<Binding>,
    peer: Option<Arc<Peer>>,
    lease: Option<Lease>,
}
impl Route {
    pub fn leave(&mut self) {
        self.target = None;
        self.begin_switch();
    }
    // The endpoint identity can only dial one host at a time. Keep the last
    // accepted grant pinned until publish commits the replacement handshake.
    pub fn begin_switch(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.disconnect();
        self.generation
    }
    pub fn sync_failed(&mut self, denied: bool) {
        if denied {
            self.leave();
        } else if !self.lease.as_ref().is_some_and(Lease::valid) {
            self.disconnect();
        }
    }
    pub fn disconnect(&mut self) {
        self.lease = None;
        if let Some(peer) = self.peer.take() {
            peer.close()
        }
    }
    pub fn current(&self) -> Option<Arc<Peer>> {
        self.peer
            .as_ref()
            .filter(|p| {
                self.lease.as_ref().is_some_and(Lease::valid)
                    && p.connection.close_reason().is_none()
            })
            .cloned()
    }
    pub fn require(&self, host: &str, grant: &str) -> Result<Arc<Peer>, String> {
        self.current()
            .filter(|p| p.grant.host_id == host && p.grant.request_id == grant)
            .ok_or_else(|| INTERRUPTED.into())
    }
    pub fn finish(
        &mut self,
        peer: &Arc<Peer>,
        result: Result<Response, String>,
    ) -> Result<Response, String> {
        if !self.peer.as_ref().is_some_and(|p| Arc::ptr_eq(p, peer)) {
            return Err(INTERRUPTED.into());
        }
        if self.current().is_none() || result.is_err() {
            self.disconnect();
            return result.and(Err(INTERRUPTED.into()));
        }
        if matches!(result, Ok(Response::Denied | Response::Incompatible)) {
            self.leave()
        }
        result
    }
    pub fn refresh(&mut self, snapshot: &Snapshot) -> Result<Option<Binding>, String> {
        let Some(target) = &self.target else {
            return Ok(None);
        };
        let Some(binding) = snapshot.bindings.iter().find(|b| same_grant(b, target)) else {
            self.leave();
            return Err(CHANGED.into());
        };
        if !binding.active {
            self.disconnect();
            return Ok(None);
        }
        self.lease = Some(Lease::from_snapshot(snapshot));
        if self.current().is_some() {
            return Ok(None);
        }
        self.disconnect();
        Ok(Some(binding.clone()))
    }
    pub fn publish(
        &mut self,
        generation: u64,
        lease: Lease,
        peer: Arc<Peer>,
    ) -> Result<(), String> {
        if generation != self.generation || !lease.valid() {
            peer.close();
            return Err(INTERRUPTED.into());
        }
        self.disconnect();
        self.target = Some(peer.grant.clone());
        self.lease = Some(lease);
        self.peer = Some(peer);
        Ok(())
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
    fn pinned_route() -> (Route, Snapshot) {
        let grant = Binding {
            host_id: "host".into(),
            client_id: "client".into(),
            request_id: "original".into(),
            active: true,
            scopes: vec![Scope::Read],
        };
        let route = Route {
            target: Some(grant.clone()),
            ..Default::default()
        };
        let snapshot = Snapshot {
            username: "user".into(),
            account_id: "account".into(),
            version: 1,
            theme: "system".into(),
            language: "en".into(),
            devices: vec![],
            pending: vec![],
            bindings: vec![grant],
            lease_until_ms: super::super::access::now_ms() + 45_000,
        };
        (route, snapshot)
    }
    #[test]
    fn failed_switch_and_outage_reconnect_only_the_last_accepted_pairing() {
        let (mut route, mut snapshot) = pinned_route();
        snapshot.bindings.insert(
            0,
            Binding {
                host_id: "other".into(),
                request_id: "candidate".into(),
                ..snapshot.bindings[0].clone()
            },
        );
        let before = route.generation;
        let dial = route.begin_switch();
        assert_ne!(dial, before);
        // A failed handshake never reaches publish, and the next sync fails.
        route.sync_failed(false);
        assert!(route.require("other", "candidate").is_err());
        let retry = route.refresh(&snapshot).unwrap().unwrap();
        assert!(same_grant(&retry, &snapshot.bindings[1]));
        route.leave();
        assert_ne!(route.generation, dial);
        assert!(route.refresh(&snapshot).unwrap().is_none());
    }
    #[test]
    fn interrupted_sync_retains_only_an_unexpired_lease_and_denial_clears_the_pin() {
        let (mut route, mut snapshot) = pinned_route();
        route.lease = Some(Lease::from_snapshot(&snapshot));
        route.sync_failed(false);
        assert!(route.lease.as_ref().is_some_and(Lease::valid));
        snapshot.lease_until_ms = 0;
        route.lease = Some(Lease::from_snapshot(&snapshot));
        route.sync_failed(false);
        assert!(route.lease.is_none());
        assert!(route.target.is_some());
        snapshot.lease_until_ms = super::super::access::now_ms() + 45_000;
        route.lease = Some(Lease::from_snapshot(&snapshot));
        route.sync_failed(true);
        assert!(route.lease.is_none());
        assert!(route.refresh(&snapshot).unwrap().is_none());
    }
    #[test]
    fn token_expiry_keeps_the_target_until_reproof_is_denied() {
        let (mut route, snapshot) = pinned_route();
        route.lease = Some(Lease::from_snapshot(&snapshot));
        route.disconnect();
        route.sync_failed(false);
        assert!(route.lease.is_none());
        let retry = route.refresh(&snapshot).unwrap().unwrap();
        assert!(same_grant(&retry, &snapshot.bindings[0]));
        route.sync_failed(true);
        assert!(route.refresh(&snapshot).unwrap().is_none());
    }
    #[test]
    fn reconnect_survives_offline_but_never_follows_a_replacement_grant() {
        let (mut route, mut snapshot) = pinned_route();
        let grant = snapshot.bindings[0].clone();
        snapshot.bindings[0].active = false;
        assert!(route.refresh(&snapshot).unwrap().is_none());
        snapshot.bindings[0].active = true;
        assert!(route.refresh(&snapshot).unwrap().is_some());
        snapshot.bindings[0].request_id = "replacement".into();
        assert!(route.refresh(&snapshot).is_err());
        snapshot.bindings[0] = grant;
        assert!(route.refresh(&snapshot).unwrap().is_none());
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
        let hello = |version, id: &str, scopes| Response::Ready {
            version,
            host_id: id.into(),
            scopes,
            cursor: "cursor".into(),
        };
        assert!(ready(&grant, &hello(VERSION, "host", vec![Scope::Read])));
        assert!(!ready(&grant, &hello(VERSION, "other", vec![Scope::Read])));
        assert!(!ready(
            &grant,
            &hello(VERSION + 1, "host", vec![Scope::Read])
        ));
        assert!(!ready(
            &grant,
            &hello(VERSION, "host", vec![Scope::Read, Scope::Terminal])
        ));
    }
}
