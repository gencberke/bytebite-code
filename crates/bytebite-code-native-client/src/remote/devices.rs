use super::Status;
use bytebite_code_contracts::{
    RemoteDirectoryBinding, RemoteDirectoryDevice, RemoteGrant, RemoteHostMode, RemoteRole,
    RemoteScope,
};
use std::collections::BTreeMap;

/// Direction matters. An incoming grant never implies permission to open
/// sessions in the other direction.
#[derive(Clone)]
pub struct Device {
    pub id: String,
    pub saved_only: bool,
    pub label: String,
    pub endpoint_id: String,
    // Removal covers every directory key of this device, including clients
    // whose approval has not yet appeared in the host's published grants.
    pub keys: BTreeMap<String, RemoteRole>,
    pub host_id: Option<String>,
    pub online: bool,
    pub signed_out: bool,
    pub accepting: bool,
    pub grant: Option<RemoteGrant>,
    pub binding: Option<RemoteDirectoryBinding>,
    pub connected: bool,
    pub peer: Option<Peer>,
}

/// A reader stays on the exact grant selected in the inventory. The transport
/// separately checks the live route before and after each exchange.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Peer {
    pub(super) origin: Option<String>,
    pub(super) account_id: String,
    pub(super) client_id: String,
    scopes: Vec<RemoteScope>,
    session_controls: bool,
    pub(super) catalog: bool,
    launch_providers: bool,
    pub(super) history_updates: bool,
    pub(super) host_id: String,
    pub(super) grant_id: String,
}

impl Peer {
    /// Device-local filter key only. Authorization always uses the complete Peer.
    pub fn activity_id(&self) -> &str {
        &self.grant_id
    }

    // A newly negotiated feature set changes what we can do. It is not
    // evidence that this computer's grant was revoked. Never use this
    // weaker comparison to authorize a read or send.
    pub(super) fn same_grant(&self, other: &Self) -> bool {
        self.origin == other.origin
            && self.account_id == other.account_id
            && self.client_id == other.client_id
            && self.host_id == other.host_id
            && self.grant_id == other.grant_id
            && self.scopes.len() == other.scopes.len()
            && self.scopes.iter().all(|scope| other.permits(*scope))
    }

    /// Compare parked work for conflict review only. Never authorize a read or
    /// restore from this comparison, which ignores negotiated capabilities.
    pub fn same_draft_owner(&self, other: &Self) -> bool {
        self.same_grant(other)
    }

    pub fn configure_models(&self) -> bool {
        self.manage() && self.catalog
    }

    pub fn profiles(&self) -> bool {
        self.manage() && self.launch_providers
    }
    pub fn manage(&self) -> bool {
        self.session_controls
            && self.permits(RemoteScope::Read)
            && self.permits(RemoteScope::Operate)
    }

    pub fn permits(&self, scope: RemoteScope) -> bool {
        self.scopes.contains(&scope)
    }
}

impl Status {
    /// The cursor advances independently of the grant. A new key, account,
    /// origin or set of permissions requires explicit selection again.
    pub fn cursor(&self, selected: &Peer) -> Option<String> {
        if !self
            .devices()
            .iter()
            .any(|d| d.peer.as_ref() == Some(selected))
        {
            return None;
        }
        self.client
            .connections
            .iter()
            .find(|c| {
                c.connected
                    && !c.ended
                    && c.host_id == selected.host_id
                    && c.grant_id == selected.grant_id
            })
            .map(|c| c.cursor.clone())
    }

    pub fn devices(&self) -> Vec<Device> {
        let directory = self.client.snapshot.as_ref();
        // A disconnected host can retain its last directory snapshot.
        // With no client listing only a live host supplies device rows.
        // Settings still exposes the local grants through access_devices.
        let devices: &[RemoteDirectoryDevice] = match directory {
            Some(snapshot) => &snapshot.devices,
            None if matches!(self.host.mode, RemoteHostMode::Online) => &self.host.devices,
            None => &[],
        };
        let current = if self.client.client_id.is_some() {
            self.client.available && directory.is_some()
        } else {
            matches!(self.host.mode, RemoteHostMode::Online)
        };

        // A desktop can have separate incoming and outgoing keys. Group first
        // so that *both* keys of this computer are excluded from the picker.
        let mut groups = BTreeMap::<&str, Vec<&RemoteDirectoryDevice>>::new();
        for device in devices {
            let id = device.device_id.as_deref().unwrap_or(&device.endpoint_id);
            groups.entry(id).or_default().push(device);
        }
        let mut result = Vec::new();
        for (id, keys) in groups {
            if keys.iter().any(|key| {
                Some(&key.endpoint_id) == self.host.host_id.as_ref()
                    || Some(&key.endpoint_id) == self.client.client_id.as_ref()
            }) {
                continue;
            }
            let target = keys
                .iter()
                .copied()
                .find(|key| key.role == RemoteRole::Host && !key.suspended);
            let first = target.unwrap_or(keys[0]);
            let online = current && keys.iter().any(|key| key.online && !key.suspended);
            let accepting = current && target.is_some_and(|host| host.online);
            let grant = self.host.grants.iter().find(|grant| {
                keys.iter()
                    .any(|key| key.role == RemoteRole::Client && key.endpoint_id == grant.client_id)
            });
            let binding = directory.and_then(|snapshot| {
                let host = target?;
                let client = self.client.client_id.as_ref()?;
                snapshot
                    .bindings
                    .iter()
                    .find(|b| b.host_id == host.endpoint_id && &b.client_id == client)
            });
            let peer = binding
                .filter(|b| accepting && b.active && RemoteScope::valid_set(&b.scopes))
                .and_then(|b| {
                    let c = self.client.connections.iter().find(|c| {
                        c.connected
                            && !c.ended
                            && c.host_id == b.host_id
                            && c.grant_id == b.request_id
                    })?;
                    let feature = |name: &str| {
                        c.features
                            .as_ref()
                            .is_some_and(|features| features.iter().any(|f| f == name))
                    };
                    Some(Peer {
                        origin: self.client.origin.clone(),
                        account_id: directory?.account_id.clone(),
                        client_id: b.client_id.clone(),
                        scopes: b.scopes.clone(),
                        host_id: b.host_id.clone(),
                        grant_id: b.request_id.clone(),
                        session_controls: feature("sessionControls"),
                        catalog: feature("catalog"),
                        launch_providers: feature("launchProviders"),
                        history_updates: feature("historyUpdates"),
                    })
                });
            let incoming = matches!(self.host.mode, RemoteHostMode::Online)
                && grant.is_some_and(|g| self.host.connected.contains(&g.client_id));
            result.push(Device {
                id: id.to_owned(),
                saved_only: false,
                label: first.label.clone(),
                endpoint_id: first.endpoint_id.clone(),
                keys: keys
                    .iter()
                    .map(|key| (key.endpoint_id.clone(), key.role))
                    .collect(),
                host_id: target.map(|host| host.endpoint_id.clone()),
                online,
                signed_out: keys.iter().all(|key| key.suspended),
                accepting,
                grant: grant.cloned(),
                binding: binding.cloned(),
                connected: incoming || peer.is_some(),
                peer,
            });
        }
        result.sort_by_key(|device| (device.signed_out, !device.online));
        result
    }

    /// Settings must allow local withdrawal even when there is no device
    /// inventory. A stored grant alone never supplies a route to a computer.
    pub fn access_devices(&self) -> Vec<Device> {
        let mut devices = self.devices();
        for grant in &self.host.grants {
            if devices.iter().any(|device| {
                device
                    .grant
                    .as_ref()
                    .is_some_and(|known| known.client_id == grant.client_id)
            }) {
                continue;
            }
            devices.push(Device {
                id: format!("saved-{}", grant.client_id),
                saved_only: true,
                label: grant.label.clone(),
                endpoint_id: grant.client_id.clone(),
                keys: BTreeMap::new(),
                host_id: None,
                online: false,
                signed_out: false,
                accepting: false,
                grant: Some(grant.clone()),
                binding: None,
                connected: false,
                peer: None,
            });
        }
        devices
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::{
        RemoteClientConnection, RemoteClientStatus, RemoteDirectorySnapshot, RemoteHostStatus,
    };

    fn key(id: &str, device: &str, role: RemoteRole) -> RemoteDirectoryDevice {
        RemoteDirectoryDevice {
            endpoint_id: id.into(),
            device_id: Some(device.into()),
            role,
            label: device.into(),
            kind: None,
            suspended: false,
            online: true,
            last_seen_ms: 0,
        }
    }

    fn linked() -> Status {
        Status {
            host: RemoteHostStatus {
                mode: RemoteHostMode::Online,
                message: None,
                origin: None,
                username: None,
                label: None,
                host_id: Some("here".into()),
                grants: vec![RemoteGrant {
                    client_id: "incoming".into(),
                    label: "Laptop".into(),
                    request_id: "incoming-grant".into(),
                    scopes: vec![RemoteScope::Read],
                    session_controls: None,
                }],
                connected: vec!["incoming".into()],
                devices: vec![],
                pending: vec![],
                activity: vec![],
                pending_revocations: 0,
            },
            client: RemoteClientStatus {
                client_id: Some("local".into()),
                available: true,
                connections: vec![RemoteClientConnection {
                    host_id: "there".into(),
                    grant_id: "outgoing-grant".into(),
                    connected: true,
                    cursor: String::new(),
                    ended: false,
                    message: None,
                    features: None,
                }],
                snapshot: Some(RemoteDirectorySnapshot {
                    account_id: "account".into(),
                    username: "user".into(),
                    devices: vec![
                        key("here", "Desktop", RemoteRole::Host),
                        key("local", "Desktop", RemoteRole::Client),
                        key("incoming", "Laptop", RemoteRole::Client),
                        key("there", "Laptop", RemoteRole::Host),
                    ],
                    pending: vec![],
                    bindings: vec![RemoteDirectoryBinding {
                        host_id: "there".into(),
                        client_id: "local".into(),
                        request_id: "outgoing-grant".into(),
                        scopes: vec![RemoteScope::Read],
                        active: true,
                    }],
                    version: 1,
                    language: "en".into(),
                    theme: "system".into(),
                    lease_until_ms: u64::MAX,
                }),
                ..Default::default()
            },
        }
    }

    #[test]
    fn two_keys_form_one_other_computer_with_independent_access_in_each_direction() {
        let mut state = linked();
        let devices = state.devices();
        assert_eq!(devices.len(), 1);
        let laptop = &devices[0];
        assert_eq!(laptop.label, "Laptop");
        assert_eq!(laptop.grant.as_ref().unwrap().client_id, "incoming");
        assert!(laptop.connected && laptop.peer.is_some());

        state.client.connections[0].grant_id = "previous-grant".into();
        let laptop = state.devices().pop().unwrap();
        assert!(laptop.connected && laptop.peer.is_none());
        state.host.connected.clear();
        assert!(!state.devices()[0].connected);
    }

    #[test]
    fn stale_or_ended_routes_and_grants_to_another_key_cannot_open_sessions() {
        let mut state = linked();
        state.client.available = false;
        assert!(state.devices()[0].peer.is_none());
        state.client.available = true;
        state.client.connections[0].ended = true;
        assert!(state.devices()[0].peer.is_none());
        state.client.connections[0].ended = false;
        state.client.snapshot.as_mut().unwrap().bindings[0].client_id = "other".into();
        assert!(state.devices()[0].peer.is_none());
    }

    #[test]
    fn open_reader_cannot_follow_a_replacement_account_or_changed_permissions() {
        let mut state = linked();
        let peer = state.devices().pop().unwrap().peer.unwrap();
        state.client.connections[0].cursor = "next".into();
        assert_eq!(state.cursor(&peer).as_deref(), Some("next"));
        state.client.snapshot.as_mut().unwrap().account_id = "another".into();
        assert!(state.cursor(&peer).is_none());
        state.client.snapshot.as_mut().unwrap().account_id = "account".into();
        state.client.snapshot.as_mut().unwrap().bindings[0]
            .scopes
            .push(RemoteScope::Operate);
        assert!(state.cursor(&peer).is_none());
        assert!(!peer.permits(RemoteScope::Operate));
    }

    #[test]
    fn activity_rows_require_the_live_outgoing_grant_and_original_account() {
        use super::super::Directory;
        let mut state = linked();
        state.client.origin = Some("server".into());
        let peer = state.devices().pop().unwrap().peer.unwrap();
        let before = Directory::read(&state.client, None).unwrap();
        assert!(before.lists(&peer));
        let visible =
            |s: &Status| Directory::read(&s.client, Some(&before)).is_some_and(|d| d.lists(&peer));
        state.client.connections[0].connected = false;
        assert!(!visible(&state));
        state.client.connections[0].connected = true;
        state.client.snapshot.as_mut().unwrap().account_id = "other".into();
        assert!(!visible(&state));
        state.client.snapshot.as_mut().unwrap().account_id = "account".into();
        state.client.snapshot.as_mut().unwrap().bindings[0]
            .scopes
            .push(RemoteScope::Operate);
        assert!(!visible(&state));
        state.client.snapshot.as_mut().unwrap().bindings.clear();
        assert!(!visible(&state));
    }

    #[test]
    fn launch_profiles_require_both_negotiation_and_session_management() {
        let mut state = linked();
        let selected = |s: &Status| s.devices().pop().unwrap().peer.unwrap();
        state.client.connections[0].features =
            Some(vec!["catalog".into(), "launchProviders".into()]);
        state.client.snapshot.as_mut().unwrap().bindings[0]
            .scopes
            .push(RemoteScope::Operate);
        let old = selected(&state);
        assert!(!old.profiles());
        assert!(!old.configure_models());
        state.client.connections[0]
            .features
            .as_mut()
            .unwrap()
            .push("sessionControls".into());
        let allowed = selected(&state);
        assert!(allowed.profiles());
        state.client.connections[0].features =
            Some(vec!["sessionControls".into(), "catalog".into()]);
        assert!(!selected(&state).profiles());
        assert!(selected(&state).configure_models());
        assert!(state.cursor(&allowed).is_none());
    }

    #[test]
    fn operate_and_management_feature_are_both_required_for_steering() {
        let mut state = linked();
        let selected = |s: &Status| s.devices().pop().unwrap().peer.unwrap();
        state.client.connections[0].features = Some(vec!["sessionControls".into()]);
        assert!(!selected(&state).manage());
        state.client.snapshot.as_mut().unwrap().bindings[0]
            .scopes
            .push(RemoteScope::Operate);
        let peer = selected(&state);
        assert!(peer.manage());
        assert!(!peer.configure_models());
        state.client.connections[0].features = None;
        assert!(!selected(&state).manage());
        assert!(state.cursor(&peer).is_none());
        // The old action must not be retried using the new route. A restored
        // feature set can reopen its local draft only under the same grant.
        use super::super::AccessChange;
        assert_eq!(state.reader_route(&peer), Err(AccessChange::Features));
        state.client.connections[0].features = Some(vec!["sessionControls".into()]);
        assert!(matches!(state.reader_route(&peer), Ok(Some(_))));
        state.client.snapshot.as_mut().unwrap().bindings[0]
            .scopes
            .pop();
        assert_eq!(state.reader_route(&peer), Err(AccessChange::Grant));
        state.client.snapshot.as_mut().unwrap().bindings[0]
            .scopes
            .push(RemoteScope::Operate);
        state.client.connections[0].ended = true;
        assert_eq!(state.reader_route(&peer), Err(AccessChange::Grant));
    }
}

#[cfg(any(test, feature = "test-support"))]
pub(super) fn test_peer() -> Peer {
    Peer {
        origin: None,
        account_id: "account".into(),
        client_id: "client".into(),
        scopes: vec![RemoteScope::Read, RemoteScope::Operate],
        session_controls: false,
        catalog: false,
        launch_providers: false,
        history_updates: false,
        host_id: "host".into(),
        grant_id: "grant".into(),
    }
}
