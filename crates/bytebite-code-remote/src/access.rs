use super::profile::Profile;
use bytebite_code_contracts::{
    RemoteDirectorySnapshot, RemoteGrant, RemotePairRequest, RemoteRole, RemoteScope,
};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub(super) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub(super) fn verified_pairing(request: &RemotePairRequest, host_id: &str) -> bool {
    if request.host_id != host_id
        || request.client_id.parse::<iroh::EndpointId>().is_err()
        || request.expires_at_ms <= now_ms()
        || !RemoteScope::valid_set(&request.scopes)
    {
        return false;
    }
    let hash = Sha256::digest(format!(
        "ByteBite pair v1\n{host_id}\n{}\n{}",
        request.client_id, request.request_id
    ));
    let value = u32::from_be_bytes([hash[0], hash[1], hash[2], hash[3]]) % 100_000_000;
    request.digits == format!("{value:08}")
}

/// Both clocks have to agree that a lease is valid. A suspend or clock change
/// must not turn a short-lived directory decision into an indefinite grant.
#[derive(Clone)]
pub(super) struct Lease {
    issued: Instant,
    wall: u64,
    expires: u64,
}
impl Lease {
    pub fn from_snapshot(snapshot: &RemoteDirectorySnapshot) -> Self {
        let now = now_ms();
        Self {
            issued: Instant::now(),
            wall: now,
            expires: snapshot.lease_until_ms.min(now.saturating_add(15_000)),
        }
    }
    pub fn valid(&self) -> bool {
        !self.remaining().is_zero()
    }
    /// How long both clocks still allow it. Zero once either has ended it.
    pub fn remaining(&self) -> Duration {
        let now = now_ms();
        if now < self.wall {
            return Duration::ZERO;
        }
        Duration::from_secs(15)
            .saturating_sub(self.issued.elapsed())
            .min(Duration::from_millis(self.expires.saturating_sub(now)))
    }
}

pub(super) fn allowed(
    profile: &Profile,
    snapshot: &RemoteDirectorySnapshot,
) -> HashMap<String, RemoteGrant> {
    if !profile.enabled
        || profile.account_id != snapshot.account_id
        || !snapshot.devices.iter().any(|v| {
            v.endpoint_id == profile.host_id
                && v.role == RemoteRole::Host
                && v.online
                && !v.suspended
        })
    {
        return HashMap::new();
    }
    profile
        .grants
        .iter()
        .filter(|grant| {
            RemoteScope::valid_set(&grant.scopes)
                && !profile.revocations.contains(&grant.client_id)
                && snapshot.bindings.iter().any(|b| {
                    b.active
                        && b.host_id == profile.host_id
                        && b.request_id == grant.request_id
                        && b.client_id == grant.client_id
                        && RemoteScope::valid_set(&b.scopes)
                        && b.scopes.len() == grant.scopes.len()
                        && b.scopes.iter().all(|s| grant.scopes.contains(s))
                })
                && snapshot.devices.iter().any(|d| {
                    d.role == RemoteRole::Client
                        && d.endpoint_id == grant.client_id
                        && !d.suspended
                        && d.online
                })
        })
        .map(|g| (g.client_id.clone(), g.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shorter_clock_ends_a_lease_and_a_clock_set_back_ends_it_at_once() {
        let lease = |expires_in: u64| Lease {
            issued: Instant::now(),
            wall: now_ms(),
            expires: now_ms() + expires_in,
        };
        let short = lease(5_000);
        assert!(short.valid() && short.remaining() <= Duration::from_secs(5));
        // The monotonic limit holds even if the wall clock allows more.
        let long = lease(60_000);
        assert!(long.valid() && long.remaining() <= Duration::from_secs(15));
        assert!(!lease(0).valid());
        let mut moved = lease(5_000);
        moved.wall += 60_000;
        moved.expires += 60_000;
        assert!(!moved.valid());
        if let Some(issued) = Instant::now().checked_sub(Duration::from_secs(16)) {
            let suspended = Lease {
                issued,
                ..lease(5_000)
            };
            assert!(!suspended.valid());
        }
    }
}
