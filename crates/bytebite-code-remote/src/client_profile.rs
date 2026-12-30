//! A directory cannot add a paired host by itself. Bindings must match a
//! request made here, including its device keys and scope ceiling.
use super::{
    access::{Lease, now_ms, verified_pairing},
    computer,
    directory::{DENIED, Directory, Membership, OFFLINE, label_of, origin, sync_snapshot},
    peer::relay,
    profile::{self, Store},
};
use bytebite_code_contracts::{
    RemoteDirectoryBinding as Binding, RemoteDirectoryCall as Call, RemoteDirectoryReply as Reply,
    RemoteDirectorySnapshot as Snapshot, RemotePairRequest as Request, RemoteRole as Role,
    RemoteScope as Scope,
};
use iroh::{EndpointId, SecretKey};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio::time::timeout;

const SERVICE: &str = "dev.bytebite.code.remote.client";
const KEY_WAIT: Duration = Duration::from_secs(15);
const KEY_TIMEOUT: &str =
    "The operating system credential store did not respond. Unlock it and try again.";
const INVALID: &str = "These device settings are incompatible. Sign out and pair again.";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Profile {
    version: u8,
    pub origin: String,
    pub username: String,
    pub account_id: String,
    pub label: String,
    pub client_id: String,
    grants: Vec<Binding>,
    #[serde(skip)]
    pending_write: bool,
}

fn endpoint(id: &str) -> bool {
    id.parse::<EndpointId>()
        .is_ok_and(|key| key.to_string() == id)
}
fn request_id(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit())
}
pub(super) fn valid_scopes(scopes: &[Scope]) -> bool {
    Scope::valid_set(scopes)
}

impl Profile {
    pub fn load(store: &Store) -> Result<Option<Self>, String> {
        let Some(profile) = store.read::<Self>()? else {
            return Ok(None);
        };
        if profile.version != 1
            || origin(&profile.origin)? != profile.origin
            || !endpoint(&profile.client_id)
            || !request_id(&profile.account_id)
            || profile.grants.len() > 64
        {
            return Err(INVALID.into());
        }
        Ok(Some(profile))
    }
    pub fn new(
        directory: &Directory,
        key: &SecretKey,
        account_id: String,
        label: String,
        username: String,
    ) -> Result<Self, String> {
        relay(&directory.origin, &account_id)?;
        Ok(Self {
            version: 1,
            origin: directory.origin.clone(),
            account_id,
            label,
            username,
            client_id: key.public().to_string(),
            grants: vec![],
            pending_write: false,
        })
    }
    pub async fn key(&self) -> Result<SecretKey, String> {
        timeout(
            KEY_WAIT,
            profile::read_credential(SERVICE, self.client_id.clone()),
        )
        .await
        .map_err(|_| KEY_TIMEOUT)?
    }
    pub async fn prove(
        &self,
        directory: &Directory,
        key: &SecretKey,
        enrollment: Option<&str>,
    ) -> Result<Membership, String> {
        let kind = match enrollment {
            Some(_) => Some(computer::kind().await),
            None => None,
        };
        directory
            .prove_role(
                key,
                &self.account_id,
                &self.label,
                enrollment,
                Role::Client,
                kind,
            )
            .await
    }
    fn valid_request(&self, r: &Request) -> bool {
        r.client_id == self.client_id
            && endpoint(&r.host_id)
            && request_id(&r.request_id)
            && valid_scopes(&r.scopes)
            && verified_pairing(r, &r.host_id)
    }
    pub fn remember(
        &mut self,
        store: &Store,
        r: &Request,
        requested: &[Scope],
    ) -> Result<(), String> {
        if !self.valid_request(r) || r.scopes != requested || self.grants.len() >= 64 {
            return Err(
                "Invalid pairing response. Deny the request on the other computer and connect again.".into(),
            );
        }
        self.grants.push(Binding {
            host_id: r.host_id.clone(),
            client_id: r.client_id.clone(),
            request_id: r.request_id.clone(),
            scopes: r.scopes.clone(),
            active: false,
        });
        if let Err(e) = store.save(self) {
            self.grants.pop();
            self.pending_write = true;
            return Err(e);
        }
        self.pending_write = false;
        Ok(())
    }
    // Pin the host's actual approval, which may be narrower than requested.
    // Drop stale receipts so a revoked request cannot come back on a later sync.
    pub fn reconcile(&mut self, store: &Store, s: &mut Snapshot) -> Result<(), String> {
        if s.account_id != self.account_id
            || !s.devices.iter().any(|d| {
                d.endpoint_id == self.client_id
                    && d.role == Role::Client
                    && d.online
                    && !d.suspended
            })
        {
            return Err(DENIED.into());
        }
        // A stale directory response stops access until renewal. It does not
        // revoke the pairing or retire the client's outstanding send receipts.
        if !Lease::from_snapshot(s).valid() {
            return Err(OFFLINE.into());
        }
        let known = |host: &str, client: &str, id: &str| {
            self.grants.iter().find(|g| {
                g.client_id == self.client_id
                    && g.client_id == client
                    && g.host_id == host
                    && g.request_id == id
            })
        };
        s.pending.retain(|r| {
            self.valid_request(r)
                && known(&r.host_id, &r.client_id, &r.request_id)
                    .is_some_and(|g| g.scopes == r.scopes)
        });
        s.bindings.retain_mut(|b| {
            if !valid_scopes(&b.scopes)
                || !endpoint(&b.host_id)
                || !request_id(&b.request_id)
                || !known(&b.host_id, &b.client_id, &b.request_id)
                    .is_some_and(|g| b.scopes.iter().all(|sc| g.scopes.contains(sc)))
            {
                return false;
            }
            let Some(d) = s
                .devices
                .iter()
                .find(|d| d.role == Role::Host && d.endpoint_id == b.host_id && !d.suspended)
            else {
                return false;
            };
            b.active &= d.online;
            true
        });
        let mut changed = false;
        if let Some(label) = label_of(s, &self.client_id)
            && label != self.label
        {
            self.label = label.to_owned();
            changed = true;
        }
        self.grants.retain_mut(|g| {
            if let Some(b) = s
                .bindings
                .iter()
                .find(|b| b.host_id == g.host_id && b.request_id == g.request_id)
            {
                if g.scopes != b.scopes {
                    g.scopes = b.scopes.clone();
                    changed = true
                }
                return true;
            }
            let pending = s
                .pending
                .iter()
                .any(|r| r.host_id == g.host_id && r.request_id == g.request_id);
            changed |= !pending;
            pending
        });
        self.pending_write |= changed;
        if self.pending_write {
            store.save(self)?;
            self.pending_write = false;
        }
        Ok(())
    }
}

pub(super) async fn create_key() -> Result<SecretKey, String> {
    // A platform keychain prompt can outlive the caller. If it eventually
    // succeeds after the deadline, remove the unused key.
    let (tx, rx) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        if let Err(Ok(key)) = tx.send(profile::create_credential(SERVICE).await) {
            let _ = erase_key(key.public().to_string()).await;
        }
    });
    timeout(KEY_WAIT, rx)
        .await
        .map_err(|_| KEY_TIMEOUT)?
        .map_err(|_| KEY_TIMEOUT)?
}
pub(super) async fn erase_key(id: String) -> Result<(), String> {
    timeout(KEY_WAIT, profile::erase_credential(SERVICE, id))
        .await
        .map_err(|_| KEY_TIMEOUT)?
}
pub(super) async fn forget(directory: &Directory, token: &str, id: &str) -> bool {
    matches!(
        timeout(
            Duration::from_secs(4),
            directory.call(
                Some(token),
                Call::Forget {
                    endpoint_id: id.to_owned()
                }
            )
        )
        .await,
        Ok(Ok(Reply::Ok))
    )
}

pub(super) struct Account {
    pub directory: Directory,
    pub key: SecretKey,
    pub member: Membership,
}

impl Account {
    pub async fn refresh(
        profile: &Profile,
        previous: Option<&Self>,
        disconnect: impl FnOnce() -> Result<(), String>,
    ) -> Result<Self, String> {
        let Some(previous) = previous else {
            let directory = Directory::new(&profile.origin)?;
            let key = profile.key().await?;
            let member = profile.prove(&directory, &key, None).await?;
            return Ok(Self {
                directory,
                key,
                member,
            });
        };
        let directory = previous.directory.clone();
        let key = previous.key.clone();
        if previous.member.snapshot.lease_until_ms > now_ms() + 25_000 {
            let token = previous.member.token.clone();
            let result = directory.call(Some(&token), Call::Sync).await;
            if let Some(snapshot) = sync_snapshot(result, disconnect)? {
                return Ok(Self {
                    directory,
                    key,
                    member: Membership { token, snapshot },
                });
            }
        }
        let member = profile.prove(&directory, &key, None).await?;
        Ok(Self {
            directory,
            key,
            member,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::RemoteDirectoryDevice;
    use sha2::{Digest, Sha256};

    #[test]
    fn a_stale_snapshot_can_recover_but_cannot_mask_a_suspension() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::client(temp.path());
        let mut profile = Profile::new(
            &Directory::new("https://remote.example").unwrap(),
            &SecretKey::generate(),
            "a".repeat(64),
            "Client".into(),
            "user".into(),
        )
        .unwrap();
        let mut snapshot = Snapshot {
            username: profile.username.clone(),
            account_id: profile.account_id.clone(),
            version: 1,
            theme: "system".into(),
            language: "en".into(),
            devices: vec![RemoteDirectoryDevice {
                role: Role::Client,
                endpoint_id: profile.client_id.clone(),
                label: profile.label.clone(),
                online: true,
                suspended: false,
                last_seen_ms: now_ms(),
                device_id: None,
                kind: None,
            }],
            pending: vec![],
            bindings: vec![],
            lease_until_ms: 0,
        };
        assert_eq!(
            profile.reconcile(&store, &mut snapshot),
            Err(OFFLINE.into())
        );
        snapshot.devices[0].suspended = true;
        assert_eq!(profile.reconcile(&store, &mut snapshot), Err(DENIED.into()));
        snapshot.devices[0].suspended = false;
        snapshot.lease_until_ms = now_ms() + 45_000;
        profile.reconcile(&store, &mut snapshot).unwrap();
    }

    #[test]
    fn approval_can_narrow_local_consent_but_cannot_be_replayed_or_widened() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::client(temp.path());
        let key = SecretKey::generate();
        let host = SecretKey::generate().public().to_string();
        let client = key.public().to_string();
        let account_id = "a".repeat(64);
        let mut profile = Profile {
            version: 1,
            origin: "https://remote.example".into(),
            username: "user".into(),
            label: "Client".into(),
            account_id: account_id.clone(),
            client_id: client.clone(),
            grants: vec![],
            pending_write: false,
        };
        let id = "b".repeat(64);
        let scopes = vec![Scope::Read, Scope::Operate];
        let mut request = Request {
            request_id: id.clone(),
            host_id: host.clone(),
            client_id: client.clone(),
            scopes: scopes.clone(),
            digits: "unverified".into(),
            expires_at_ms: now_ms() + 60_000,
            label: "Client".into(),
        };
        assert!(profile.remember(&store, &request, &scopes).is_err());
        let digest = Sha256::digest(format!("ByteBite pair v1\n{host}\n{client}\n{id}"));
        request.digits = format!(
            "{:08}",
            u32::from_be_bytes(digest[..4].try_into().unwrap()) % 100_000_000
        );
        assert!(profile.remember(&store, &request, &[Scope::Read]).is_err());
        profile.remember(&store, &request, &scopes).unwrap();
        assert!(Store::new(temp.path()).load().unwrap().is_none());
        let device = |role, endpoint_id: String| RemoteDirectoryDevice {
            role,
            endpoint_id,
            label: String::new(),
            online: true,
            suspended: false,
            last_seen_ms: now_ms(),
            device_id: None,
            kind: None,
        };
        let approved = Binding {
            host_id: host.clone(),
            client_id: client.clone(),
            request_id: id,
            active: true,
            scopes: vec![Scope::Read],
        };
        let mut snapshot = Snapshot {
            username: "user".into(),
            account_id: account_id.clone(),
            version: 1,
            theme: "system".into(),
            language: "en".into(),
            devices: vec![device(Role::Host, host), device(Role::Client, client)],
            pending: vec![request],
            bindings: vec![],
            lease_until_ms: now_ms() + 45_000,
        };
        let restore = || Profile::load(&store).unwrap().unwrap();
        snapshot.account_id = "c".repeat(64);
        assert!(restore().reconcile(&store, &mut snapshot).is_err());
        snapshot.account_id = account_id;
        snapshot.devices[1].suspended = true;
        assert!(restore().reconcile(&store, &mut snapshot).is_err());
        snapshot.devices[1].suspended = false;
        restore().reconcile(&store, &mut snapshot).unwrap();
        assert_eq!(snapshot.pending.len(), 1);
        snapshot.pending.clear();
        snapshot.bindings = vec![
            Binding {
                request_id: "d".repeat(64),
                ..approved.clone()
            },
            approved.clone(),
        ];
        let mut client = restore();
        let unavailable = Store::client(&temp.path().join("missing"));
        assert!(client.reconcile(&unavailable, &mut snapshot).is_err());
        // The repeated snapshot no longer changes the in-memory grant.
        // Its narrower scope must still survive a restart.
        client.reconcile(&store, &mut snapshot).unwrap();
        assert_eq!(restore().grants[0].scopes, [Scope::Read]);
        assert_eq!(snapshot.bindings.len(), 1);
        assert_eq!(snapshot.bindings[0].request_id, approved.request_id);
        snapshot.bindings[0].scopes.push(Scope::Operate);
        restore().reconcile(&store, &mut snapshot).unwrap();
        assert!(snapshot.bindings.is_empty());
        snapshot.bindings.push(approved);
        restore().reconcile(&store, &mut snapshot).unwrap();
        assert!(snapshot.bindings.is_empty());
    }
}
