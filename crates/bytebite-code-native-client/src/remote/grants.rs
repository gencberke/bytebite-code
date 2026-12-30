//! Only successful client refreshes establish grant ownership. Lease presence
//! and account preference versions say nothing about removal or reply order.
use super::{Peer, RemoteClientStatus};
use bytebite_code_contracts::{RemoteRole, RemoteScope};
use std::collections::{HashMap, HashSet};

type Binding = (String, String);

/// An approved computer can have a label before it has a route. This
/// identity can retain that label but cannot authorize reading or acting.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct ReadGrant {
    origin: String,
    account: String,
    client: String,
    binding: Binding,
}

impl ReadGrant {
    pub fn retained_by(&self, directory: &Directory) -> bool {
        self.origin == directory.origin
            && self.account == directory.account
            && self.client == directory.client
            && directory
                .bindings
                .get(&self.binding)
                .is_some_and(|scopes| scopes.contains(&RemoteScope::Read))
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Directory {
    pub(super) origin: String,
    pub(super) account: String,
    pub(super) client: String,
    bindings: HashMap<Binding, Vec<RemoteScope>>,
    routes: HashSet<Binding>,
    readable: HashSet<Binding>,
    pub(super) removed: HashSet<Binding>,
}

impl Directory {
    pub fn read(status: &RemoteClientStatus, previous: Option<&Self>) -> Option<Self> {
        let origin = status.origin.as_ref()?;
        let client = status.client_id.as_ref()?;
        let previous = previous.filter(|p| p.origin == *origin && p.client == *client);
        // Routes::sync_failed retains every known route on a network error.
        // Only a definitive rejection clears them even without a snapshot.
        // Never infer a removal for a route we have not observed ourselves.
        if !status.available && status.snapshot.is_none() && status.message.is_some() {
            let previous = previous?;
            let mut next = previous.clone();
            next.readable.clear();
            for key in &previous.routes {
                if !status
                    .connections
                    .iter()
                    .any(|c| c.host_id == key.0 && c.grant_id == key.1 && !c.ended)
                {
                    next.bindings.remove(key);
                    next.routes.remove(key);
                    next.removed.insert(key.clone());
                }
            }
            // Failed SQLite cleanup also needs a retry if the client stays
            // denied and no new route transitions can arrive.
            return (!next.removed.is_empty() || !previous.readable.is_empty()).then_some(next);
        }
        let snapshot = status.snapshot.as_ref()?;
        let account = &snapshot.account_id;
        if !status.available
            || status.message.is_some()
            || [origin, client, account]
                .iter()
                .any(|id| id.trim().is_empty())
            || !snapshot.devices.iter().any(|device| {
                device.role == RemoteRole::Client
                    && device.endpoint_id == *client
                    && !device.suspended
                    && device.online
            })
        {
            return None;
        }
        let mut bindings = HashMap::new();
        for binding in &snapshot.bindings {
            if binding.client_id.trim().is_empty()
                || binding.host_id.trim().is_empty()
                || binding.request_id.trim().is_empty()
                || !RemoteScope::valid_set(&binding.scopes)
            {
                return None;
            }
            if binding.client_id == *client
                && bindings
                    .insert(
                        (binding.host_id.clone(), binding.request_id.clone()),
                        binding.scopes.clone(),
                    )
                    .is_some()
            {
                return None;
            }
        }
        let mut routes = HashSet::new();
        for connection in &status.connections {
            let key = (connection.host_id.clone(), connection.grant_id.clone());
            if connection.ended {
                bindings.remove(&key);
            } else if bindings.contains_key(&key) {
                routes.insert(key);
            }
        }
        let readable = snapshot
            .bindings
            .iter()
            .filter_map(|b| {
                let key = (b.host_id.clone(), b.request_id.clone());
                (b.active
                    && b.client_id == *client
                    && b.scopes.contains(&RemoteScope::Read)
                    && bindings.contains_key(&key)
                    && status.connections.iter().any(|c| {
                        c.connected
                            && !c.ended
                            && c.host_id == b.host_id
                            && c.grant_id == b.request_id
                    })
                    && snapshot.devices.iter().any(|d| {
                        d.role == RemoteRole::Host
                            && d.endpoint_id == b.host_id
                            && !d.suspended
                            && d.online
                    }))
                .then_some(key)
            })
            .collect();
        let mut removed = HashSet::new();
        if let Some(previous) = previous.filter(|old| old.account == *account) {
            for key in previous.bindings.keys().chain(&previous.removed) {
                if !bindings.contains_key(key) {
                    // A contradictory pending entry cannot confirm removal.
                    if snapshot.pending.iter().any(|r| {
                        r.client_id == *client && r.host_id == key.0 && r.request_id == key.1
                    }) {
                        return None;
                    }
                    removed.insert(key.clone());
                }
            }
        }
        Some(Self {
            origin: origin.clone(),
            account: account.clone(),
            client: client.clone(),
            bindings,
            routes,
            readable,
            removed,
        })
    }

    fn grant(&self, binding: Binding) -> ReadGrant {
        ReadGrant {
            origin: self.origin.clone(),
            account: self.account.clone(),
            client: self.client.clone(),
            binding,
        }
    }

    pub fn read_grant(&self, host: &str, request: &str) -> Option<ReadGrant> {
        let grant = self.grant((host.to_owned(), request.to_owned()));
        (request != "local" && grant.retained_by(self)).then_some(grant)
    }

    /// Track which host can wake an idle reader even while another host
    /// stays connected. A removal alone does not schedule a status read.
    pub fn read_access(&self) -> HashMap<ReadGrant, bool> {
        self.bindings
            .iter()
            .filter(|((_, id), scopes)| id != "local" && scopes.contains(&RemoteScope::Read))
            .map(|(key, _)| (self.grant(key.clone()), self.readable.contains(key)))
            .collect()
    }

    pub fn has_bindings(&self) -> bool {
        !self.bindings.is_empty()
    }

    /// An approved host can still be dialing. It cannot supply rows until
    /// the live route also passes lists().
    pub fn has_read_grant(&self) -> bool {
        self.bindings
            .iter()
            .any(|((_, id), scopes)| id != "local" && scopes.contains(&RemoteScope::Read))
    }

    pub fn has_readable(&self) -> bool {
        !self.readable.is_empty()
    }

    /// Keep the owner so that a late edit for this account stays revoked.
    /// A fresh directory can establish grants again, including the same ones.
    pub(super) fn sign_out(&mut self) -> bool {
        let changed =
            !self.bindings.is_empty() || !self.readable.is_empty() || !self.routes.is_empty();
        self.bindings.clear();
        self.routes.clear();
        self.readable.clear();
        changed
    }

    pub(super) fn suspend(&mut self) -> bool {
        let changed = !self.readable.is_empty();
        self.readable.clear();
        changed
    }

    /// Retention only. A live route must still pass lists() before any read.
    pub fn retains_read_grant(&self, peer: &Peer) -> bool {
        peer.origin.as_ref() == Some(&self.origin)
            && peer.account_id == self.account
            && peer.client_id == self.client
            && peer.permits(RemoteScope::Read)
            && !self.revoked(peer)
    }

    /// Losing a live route hides Activity rows without deleting parked work.
    pub fn lists(&self, peer: &Peer) -> bool {
        peer.origin.as_ref() == Some(&self.origin)
            && peer.account_id == self.account
            && peer.client_id == self.client
            && self
                .readable
                .contains(&(peer.host_id.clone(), peer.grant_id.clone()))
            && !self.revoked(peer)
    }

    pub fn revoked(&self, peer: &Peer) -> bool {
        use RemoteScope::*;
        peer.origin.as_ref() == Some(&self.origin)
            && peer.account_id == self.account
            && peer.client_id == self.client
            && !self
                .bindings
                .get(&(peer.host_id.clone(), peer.grant_id.clone()))
                .is_some_and(|scopes| {
                    [
                        Read, Operate, Respond, FileRead, FileWrite, Terminal, Import,
                    ]
                    .into_iter()
                    .all(|scope| peer.permits(scope) == scopes.contains(&scope))
                })
    }
}
