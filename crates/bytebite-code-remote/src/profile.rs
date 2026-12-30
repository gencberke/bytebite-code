//! One durable host key in the OS credential store. The desktop data directory
//! contains only the public identity, grant decisions and pending revocations.
use super::directory::origin;
use bytebite_code_contracts::{RemoteDirectorySnapshot, RemoteGrant};
use iroh::SecretKey;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use zeroize::Zeroizing;

const CREDENTIAL_ERROR: &str = "Unlock the operating system credential store before enabling Remote access. On Linux, start a Secret Service keyring.";
const FILE_ERROR: &str =
    "Remote settings could not be saved. Check this computer’s data directory.";
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Profile {
    pub version: u8,
    pub origin: String,
    pub account_id: String,
    pub username: String,
    pub label: String,
    pub host_id: String,
    pub enabled: bool,
    pub grants: Vec<RemoteGrant>,
    // Local consent is durable before the directory can publish a pairing.
    // Never authorize a staged grant until the matching decision is visible.
    #[serde(default)]
    pub approvals: Vec<RemoteGrant>,
    pub revocations: Vec<String>,
}

impl Profile {
    pub fn stage(&mut self, grant: RemoteGrant) {
        self.approvals.retain(|g| g.client_id != grant.client_id);
        self.approvals.push(grant);
    }

    /// A retry may be a denial after a lost approval reply. Never withdraw
    /// an established grant or an approval for a different request.
    pub fn withdraw_approval(&mut self, client: &str, request: &str) -> bool {
        let before = self.approvals.len();
        self.approvals
            .retain(|g| g.client_id != client || g.request_id != request);
        self.approvals.len() != before
    }

    /// Resolve lost replies from authoritative membership. An unconfirmed
    /// replacement does not remove a previous working pairing.
    pub fn reconcile(
        &mut self,
        snapshot: &RemoteDirectorySnapshot,
        mut revoke: impl FnMut(&str),
    ) -> bool {
        let host = &self.host_id;
        let confirmed = |grant: &RemoteGrant| {
            snapshot.bindings.iter().any(|b| {
                snapshot.account_id == self.account_id
                    && b.host_id == *host
                    && b.client_id == grant.client_id
                    && b.request_id == grant.request_id
                    && b.scopes.len() == grant.scopes.len()
                    && grant.scopes.iter().all(|s| b.scopes.contains(s))
            })
        };
        let before = (self.grants.len(), self.approvals.len());
        self.grants.retain(|g| {
            let keep = confirmed(g) && !self.revocations.contains(&g.client_id);
            if !keep {
                revoke(&g.client_id);
            }
            keep
        });
        self.approvals.retain(|g| {
            if self.revocations.contains(&g.client_id) {
                return false;
            }
            if confirmed(g) {
                if !self.grants.iter().any(|item| item.client_id == g.client_id) {
                    self.grants.push(g.clone());
                }
                return false;
            }
            snapshot.pending.iter().any(|pair| {
                pair.request_id == g.request_id
                    && pair.host_id == *host
                    && pair.client_id == g.client_id
            })
        });
        before != (self.grants.len(), self.approvals.len())
    }
}

#[derive(Clone)]
pub(super) struct Store(PathBuf);
impl Store {
    pub fn new(directory: &Path) -> Self {
        Self(directory.join("remote-host.json"))
    }
    pub fn client(directory: &Path) -> Self {
        Self(directory.join("remote-client.json"))
    }
    pub fn read<T: serde::de::DeserializeOwned>(&self) -> Result<Option<T>, String> {
        let raw = match fs::read(&self.0) {
            Ok(raw) => raw,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            _ => return Err(FILE_ERROR.into()),
        };
        let profile: T = serde_json::from_slice(&raw)
            .map_err(|_| "Remote settings are unreadable. Sign out to reset this computer.")?;
        Ok(Some(profile))
    }
    pub fn load(&self) -> Result<Option<Profile>, String> {
        let Some(profile) = self.read::<Profile>()? else {
            return Ok(None);
        };
        if profile.version != 1
            || origin(&profile.origin)? != profile.origin
            || profile.host_id.parse::<iroh::EndpointId>().is_err()
        {
            return Err(
                "These Remote settings are incompatible. Sign out to reset this computer.".into(),
            );
        }
        Ok(Some(profile))
    }
    pub fn save(&self, profile: &impl Serialize) -> Result<(), String> {
        let write = || -> io::Result<()> {
            let path = self
                .0
                .parent()
                .ok_or_else(|| io::Error::other(FILE_ERROR))?;
            let mut temp = NamedTempFile::new_in(path)?;
            serde_json::to_writer(&mut temp, profile)?;
            temp.flush()?;
            temp.as_file().sync_all()?;
            temp.persist(&self.0)?;
            #[cfg(unix)]
            fs::File::open(path)?.sync_all()?;
            Ok(())
        };
        write().map_err(|_| FILE_ERROR.to_owned())
    }
    pub fn forget(&self) -> Result<(), String> {
        match fs::remove_file(&self.0) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            _ => Err(FILE_ERROR.into()),
        }
    }
}

const HOST_SERVICE: &str = "dev.bytebite.code.remote";
fn credential(service: &str, host_id: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(service, host_id).map_err(|_| CREDENTIAL_ERROR.into())
}

/// The Linux keyring backend labels every secret as text and KWallet rejects
/// bytes that are not UTF-8. Keep the original format on other platforms
/// so switching back to an older build preserves newly paired devices.
fn encode_key(key: &SecretKey) -> Zeroizing<Vec<u8>> {
    let raw = Zeroizing::new(key.to_bytes());
    if cfg!(target_os = "linux") {
        Zeroizing::new(hex::encode(raw.as_slice()).into_bytes())
    } else {
        Zeroizing::new(raw.to_vec())
    }
}

/// Existing keyring entries contain the original 32 bytes.
fn decode_key(stored: &[u8]) -> Option<SecretKey> {
    let mut raw = Zeroizing::new([0; 32]);
    if stored.len() == raw.len() {
        raw.copy_from_slice(stored);
    } else {
        hex::decode_to_slice(stored, raw.as_mut_slice()).ok()?;
    }
    Some(SecretKey::from_bytes(&raw))
}

pub async fn create_key() -> Result<SecretKey, String> {
    create_credential(HOST_SERVICE).await
}

pub(super) async fn create_credential(service: &'static str) -> Result<SecretKey, String> {
    tokio::task::spawn_blocking(move || {
        let key = SecretKey::generate();
        credential(service, &key.public().to_string())?
            .set_secret(&encode_key(&key))
            .map_err(|_| CREDENTIAL_ERROR)?;
        Ok(key)
    })
    .await
    .map_err(|_| CREDENTIAL_ERROR)?
}

pub async fn read_key(host_id: String) -> Result<SecretKey, String> {
    read_credential(HOST_SERVICE, host_id).await
}

pub(super) async fn read_credential(
    service: &'static str,
    host_id: String,
) -> Result<SecretKey, String> {
    tokio::task::spawn_blocking(move || {
        let data = Zeroizing::new(
            credential(service, &host_id)?
                .get_secret()
                .map_err(|_| CREDENTIAL_ERROR)?,
        );
        let key = decode_key(&data).ok_or(CREDENTIAL_ERROR)?;
        if key.public().to_string() != host_id {
            return Err(CREDENTIAL_ERROR.into());
        }
        Ok(key)
    })
    .await
    .map_err(|_| CREDENTIAL_ERROR)?
}

pub async fn erase_key(host_id: String) -> Result<(), String> {
    erase_credential(HOST_SERVICE, host_id).await
}

pub(super) async fn erase_credential(service: &'static str, host_id: String) -> Result<(), String> {
    tokio::task::spawn_blocking(
        move || match credential(service, &host_id)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            _ => Err(CREDENTIAL_ERROR.into()),
        },
    )
    .await
    .map_err(|_| CREDENTIAL_ERROR)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::{RemoteDirectoryBinding, RemoteScope};

    #[test]
    fn linux_writes_text_and_existing_keyring_entries_still_open() {
        // Not UTF-8 as raw bytes, which is what KWallet refused.
        let key = SecretKey::from_bytes(&[0xff; 32]);
        let stored = encode_key(&key);
        let text = "ff".repeat(32);
        if cfg!(target_os = "linux") {
            assert_eq!(stored.as_slice(), text.as_bytes());
        } else {
            assert_eq!(stored.as_slice(), key.to_bytes());
        }
        for saved in [text.as_bytes(), &key.to_bytes()] {
            assert_eq!(decode_key(saved).unwrap().public(), key.public());
        }
        assert!(decode_key(b"").is_none());
        assert!(decode_key(&text.as_bytes()[1..]).is_none());
        assert!(decode_key(&[b'g'; 64]).is_none());
    }

    #[test]
    fn pairing_receipt_is_recovered_after_restart_without_trusting_an_unconfirmed_key() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path());
        let mut host = Profile {
            version: 1,
            origin: "https://remote.example".into(),
            account_id: "account".into(),
            username: "test".into(),
            label: "host".into(),
            host_id: SecretKey::generate().public().to_string(),
            enabled: true,
            grants: Vec::new(),
            approvals: Vec::new(),
            revocations: Vec::new(),
        };
        let grant = RemoteGrant {
            client_id: "client".into(),
            label: "phone".into(),
            request_id: "fresh".into(),
            scopes: vec![RemoteScope::Read],
            session_controls: None,
        };
        host.grants.push(RemoteGrant {
            request_id: "old".into(),
            ..grant.clone()
        });
        host.stage(grant.clone());
        store.save(&host).unwrap();
        let actual = RemoteDirectoryBinding {
            host_id: host.host_id.clone(),
            client_id: "client".into(),
            request_id: "fresh".into(),
            scopes: grant.scopes.clone(),
            active: true,
        };
        let mut snapshot = RemoteDirectorySnapshot {
            account_id: "account".into(),
            username: "test".into(),
            devices: vec![],
            pending: vec![],
            bindings: vec![actual.clone()],
            version: 1,
            language: "en".into(),
            theme: "system".into(),
            lease_until_ms: 0,
        };
        let load = || store.load().unwrap().unwrap();
        let mut restored = load();
        assert_eq!(restored.grants[0].request_id, "old");
        let mut ended = vec![];
        assert!(restored.reconcile(&snapshot, |id| ended.push(id.to_string())));
        assert_eq!(ended, ["client"]);
        assert_eq!(restored.grants.len(), 1);
        assert_eq!(restored.grants[0].request_id, grant.request_id);
        assert_eq!(restored.grants[0].scopes, grant.scopes);
        assert!(restored.approvals.is_empty());
        assert!(!restored.reconcile(&snapshot, |_| panic!()));
        let mut denied = load();
        assert!(!denied.withdraw_approval("other", "fresh"));
        assert!(!denied.withdraw_approval("client", "other"));
        assert!(denied.withdraw_approval("client", "fresh"));
        assert_eq!(denied.grants[0].request_id, "old");
        let retry_dir = tempfile::tempdir().unwrap();
        let retry = Store::new(retry_dir.path());
        retry.save(&denied).unwrap();
        let mut denied = retry.load().unwrap().unwrap();
        denied.reconcile(&snapshot, |_| {});
        assert!(
            denied.grants.is_empty(),
            "a late approval must not restore consent"
        );
        let mut revoked = load();
        revoked.revocations.push("client".to_string());
        revoked.reconcile(&snapshot, |_| {});
        assert!(revoked.grants.is_empty());
        let mut unchanged = load();
        snapshot.bindings[0].request_id = "old".into();
        unchanged.reconcile(&snapshot, |_| panic!());
        assert_eq!(unchanged.grants[0].request_id, "old");
        let mut changed = load();
        snapshot.bindings = vec![actual];
        snapshot.bindings[0].scopes.push(RemoteScope::Terminal);
        changed.reconcile(&snapshot, |_| {});
        assert!(changed.grants.is_empty());
    }

    #[test]
    fn old_grants_keep_their_shape_and_never_gain_session_controls() {
        let grant = RemoteGrant {
            client_id: "client".into(),
            label: "phone".into(),
            request_id: "old".into(),
            scopes: vec![RemoteScope::Read, RemoteScope::Operate],
            session_controls: None,
        };
        let json = serde_json::to_value(&grant).unwrap();
        assert!(json.get("sessionControls").is_none());
        let old = r#"{"clientId":"client","label":"phone","requestId":"old","scopes":["read","operate"]}"#;
        let restored: RemoteGrant = serde_json::from_str(old).unwrap();
        assert_eq!(restored.session_controls, None);
    }

    #[test]
    fn explicit_session_controls_survive_confirmation_and_end_with_the_exact_grant() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path());
        let mut host = Profile {
            version: 1,
            origin: "https://remote.example".into(),
            account_id: "account".into(),
            username: "test".into(),
            label: "host".into(),
            host_id: SecretKey::generate().public().to_string(),
            enabled: true,
            grants: Vec::new(),
            approvals: Vec::new(),
            revocations: Vec::new(),
        };
        let grant = RemoteGrant {
            client_id: "client".into(),
            label: "phone".into(),
            request_id: "fresh".into(),
            scopes: vec![RemoteScope::Read, RemoteScope::Operate],
            session_controls: Some(true),
        };
        host.stage(grant.clone());
        store.save(&host).unwrap();
        let snapshot = RemoteDirectorySnapshot {
            account_id: "account".into(),
            username: "test".into(),
            devices: vec![],
            pending: vec![],
            bindings: vec![RemoteDirectoryBinding {
                host_id: host.host_id.clone(),
                client_id: "client".into(),
                request_id: "fresh".into(),
                scopes: grant.scopes.clone(),
                active: true,
            }],
            version: 1,
            language: "en".into(),
            theme: "system".into(),
            lease_until_ms: 0,
        };
        let mut restored = store.load().unwrap().unwrap();
        assert!(restored.reconcile(&snapshot, |_| {}));
        assert_eq!(restored.grants[0].session_controls, Some(true));
        assert!(restored.approvals.is_empty());
        // A new request for the same device starts without consent.
        let replacement = RemoteGrant {
            request_id: "replacement".into(),
            session_controls: None,
            ..grant.clone()
        };
        restored.grants.clear();
        restored.stage(replacement.clone());
        let mut snapshot = snapshot;
        snapshot.bindings[0].request_id = "replacement".into();
        restored.reconcile(&snapshot, |_| {});
        assert_eq!(restored.grants[0].request_id, "replacement");
        assert_eq!(restored.grants[0].session_controls, None);
        // Removing the grant also removes its local consent.
        snapshot.bindings.clear();
        restored.reconcile(&snapshot, |_| {});
        assert!(restored.grants.is_empty());
    }
}
