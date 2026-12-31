//! Outgoing access requests. The requester chooses a narrow local draft and
//! only an explicit Ask for access sends it to the selected computer.
use super::*;

const OFFERED: &[Scope] = &[
    Scope::Read,
    Scope::Operate,
    Scope::Respond,
    Scope::FileRead,
    Scope::FileWrite,
    Scope::Terminal,
    Scope::Import,
];

fn valid_choices(selected: &[Scope]) -> bool {
    Scope::valid_set(selected) && selected.iter().all(|scope| OFFERED.contains(scope))
}

fn awaiting_decision(device: &Device, status: &Status) -> bool {
    status.client.snapshot.as_ref().is_some_and(|snapshot| {
        snapshot.pending.iter().any(|request| {
            Some(&request.client_id) == status.client.client_id.as_ref()
                && Some(&request.host_id) == device.host_id.as_ref()
                && remaining(request) > 0
        })
    })
}

#[derive(Clone, PartialEq, Eq)]
struct Target {
    origin: Option<String>,
    account: String,
    client_id: String,
    device_id: String,
    endpoint_id: String,
    host_id: String,
    label: String,
    binding: Option<(String, Vec<Scope>)>,
}

impl Target {
    fn new(device: &Device, status: &Status) -> Option<Self> {
        let client = &status.client;
        let snapshot = client.snapshot.as_ref().filter(|_| client.available)?;
        let host_id = device.host_id.as_ref()?;
        let client_id = client.client_id.as_ref()?;
        if device.signed_out || !device.accepting || awaiting_decision(device, status) {
            return None;
        }
        let mut grants = snapshot
            .bindings
            .iter()
            .filter(|b| &b.client_id == client_id && &b.host_id == host_id);
        let binding = grants
            .next()
            .map(|b| (b.request_id.clone(), b.scopes.clone()));
        if grants.next().is_some()
            || binding
                .as_ref()
                .is_some_and(|(_, scopes)| !valid_choices(scopes))
        {
            return None;
        }
        Some(Self {
            binding,
            origin: client.origin.clone(),
            account: snapshot.account_id.clone(),
            client_id: client_id.clone(),
            device_id: device.id.clone(),
            endpoint_id: device.endpoint_id.clone(),
            host_id: host_id.clone(),
            label: device.label.clone(),
        })
    }

    fn current(&self, status: &Status) -> bool {
        status.devices().iter().any(|device| {
            self.device_id == device.id && Self::new(device, status).as_ref() == Some(self)
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Edit {
    target: Target,
    scopes: Vec<Scope>,
}

impl Edit {
    fn new(target: Target) -> Self {
        Self {
            scopes: target
                .binding
                .as_ref()
                .map(|(_, scopes)| scopes.clone())
                .unwrap_or_else(|| vec![Scope::Read]),
            target,
        }
    }

    fn valid(&self) -> bool {
        valid_choices(&self.scopes)
    }

    pub(super) fn current(&self, status: &Status) -> bool {
        self.valid() && self.target.current(status)
    }

    fn command(&self, status: &Status) -> Option<Client> {
        self.current(status).then(|| Client::Request {
            host_id: self.target.host_id.clone(),
            scopes: self.scopes.clone(),
        })
    }

    fn toggled(&self, scope: Scope, enabled: bool) -> Option<Self> {
        if !self.valid() || !OFFERED.contains(&scope) {
            return None;
        }
        let scopes = choose(self.scopes.clone(), scope, enabled)?;
        valid_choices(&scopes).then(|| Self {
            target: self.target.clone(),
            scopes,
        })
    }
}

fn displayed_status<'a>(this: &'a Preferences, edit: &Edit) -> Option<&'a Status> {
    if this.requesting_access() || this.account.pairing.outgoing.as_ref() != Some(edit) {
        return None;
    }
    this.pairing_status()
}

impl Preferences {
    pub(super) fn request_card(
        &self,
        mut card: Div,
        device: &Device,
        status: &Status,
        cx: &Context<Self>,
    ) -> Div {
        let Some(target) = Target::new(device, status) else {
            return if awaiting_decision(device, status) {
                card.child(
                    self.note("Waiting for the other computer to decide.", cx)
                        .px_4()
                        .pb_2(),
                )
            } else {
                card
            };
        };
        let active = self
            .account
            .pairing
            .outgoing
            .as_ref()
            .filter(|edit| edit.target == target)
            .cloned();
        let busy = self.pairing_status().is_none();

        if let Some(displayed) = active {
            let id = format!("request-choice-{}", device.id);
            let toggle_displayed = displayed.clone();
            card = self.scope_choices(
                card,
                &id,
                ScopeChoices {
                    offered: OFFERED,
                    selected: &displayed.scopes,
                    disabled: busy,
                },
                cx,
                move |this, scope, enabled, cx| {
                    if !displayed_status(this, &toggle_displayed)
                        .is_some_and(|status| toggle_displayed.current(status))
                    {
                        return;
                    }
                    let Some(next) = toggle_displayed.toggled(scope, enabled) else {
                        return;
                    };
                    this.account.pairing.outgoing = Some(next);
                    cx.notify();
                },
            );
            card = card.child(
                self.note(format!("You approve this on {}.", device.label), cx)
                    .px_4()
                    .pb_1(),
            );
            let ask = {
                let disabled = busy || !displayed.valid();
                let displayed = displayed.clone();
                decision_button(
                    format!("request-ask-{}", device.id),
                    "Ask for access",
                    cx,
                    move |this, cx| {
                        let Some(command) = displayed_status(this, &displayed)
                            .and_then(|status| displayed.command(status))
                        else {
                            return;
                        };
                        this.account.pairing.outgoing = None;
                        this.run_remote(Request::Outgoing(command), cx);
                    },
                )
                .primary()
                .disabled(disabled)
            };
            let cancel = {
                decision_button(
                    format!("request-cancel-{}", device.id),
                    "Cancel",
                    cx,
                    move |this, cx| {
                        if displayed_status(this, &displayed).is_none() {
                            return;
                        }
                        this.account.pairing.outgoing = None;
                        cx.notify();
                    },
                )
                .ghost()
                .disabled(busy)
            };
            return card.child(actions().px_4().pb_3().child(ask).child(cancel));
        }

        let open = {
            decision_button(
                format!("request-{}", device.id),
                if device.binding.is_some() {
                    "Change access…"
                } else {
                    "Choose access…"
                },
                cx,
                move |this, cx| {
                    let Some(status) = this.pairing_status() else {
                        return;
                    };
                    if this.requesting_access() || !target.current(status) {
                        return;
                    }
                    this.account.pairing.outgoing = Some(Edit::new(target.clone()));
                    cx.notify();
                },
            )
            .disabled(busy)
        };
        card.child(actions().px_4().pb_2().child(open))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::{
        RemoteClientStatus, RemoteDirectoryBinding, RemoteDirectoryDevice, RemoteDirectorySnapshot,
        RemoteHostStatus, RemoteRole,
    };

    fn key(endpoint: &str, device: &str, role: RemoteRole) -> RemoteDirectoryDevice {
        RemoteDirectoryDevice {
            endpoint_id: endpoint.into(),
            device_id: Some(device.into()),
            kind: None,
            role,
            label: device.into(),
            suspended: false,
            online: true,
            last_seen_ms: 0,
        }
    }

    fn status() -> Status {
        Status {
            host: RemoteHostStatus {
                mode: RemoteHostMode::Online,
                message: None,
                origin: Some("https://one.example".into()),
                label: Some("This computer".into()),
                username: Some("owner".into()),
                host_id: Some("this-host".into()),
                grants: vec![],
                connected: vec![],
                devices: vec![],
                pending: vec![],
                activity: vec![],
                pending_revocations: 0,
            },
            client: RemoteClientStatus {
                origin: Some("https://one.example".into()),
                username: Some("owner".into()),
                label: Some("This computer".into()),
                suggested_label: None,
                client_id: Some("this-client".into()),
                message: None,
                snapshot: Some(RemoteDirectorySnapshot {
                    account_id: "account-1".into(),
                    username: "owner".into(),
                    devices: vec![
                        key("this-client", "host-device", RemoteRole::Client),
                        key("this-host", "host-device", RemoteRole::Host),
                        key("laptop-client", "laptop", RemoteRole::Client),
                        key("laptop-host", "laptop", RemoteRole::Host),
                    ],
                    pending: vec![],
                    bindings: vec![],
                    version: 1,
                    language: "en".into(),
                    theme: "system".into(),
                    lease_until_ms: 0,
                }),
                available: true,
                connections: vec![],
            },
        }
    }

    fn open(current: &Status) -> (Device, Edit) {
        let device = current.devices().into_iter().next().unwrap();
        let target = Target::new(&device, current).unwrap();
        (device, Edit::new(target))
    }

    #[::core::prelude::v1::test]
    fn outgoing_request_starts_read_only_and_keeps_import_behind_operate() {
        let current = status();
        let (_, edit) = open(&current);
        assert_eq!(edit.scopes, vec![Scope::Read]);
        assert!(edit.current(&current));

        assert!(edit.toggled(Scope::Read, false).is_none());
        assert!(edit.toggled(Scope::Import, true).is_none());

        let operate = edit.toggled(Scope::Operate, true).unwrap();
        let import = operate.toggled(Scope::Import, true).unwrap();
        assert_eq!(
            import.scopes,
            vec![Scope::Read, Scope::Operate, Scope::Import]
        );
        let dropped = import.toggled(Scope::Operate, false).unwrap();
        assert_eq!(dropped.scopes, vec![Scope::Read]);

        let mut invalid = edit.clone();
        invalid.scopes = vec![Scope::Read, Scope::Import];
        assert!(!invalid.valid());
        assert!(!invalid.current(&current));
    }

    #[::core::prelude::v1::test]
    fn outgoing_edit_is_bound_to_the_current_account_device_and_grant() {
        let original = status();
        let (_, edit) = open(&original);
        assert!(edit.current(&original));

        let mut changed = original.clone();
        changed.client.client_id = Some("other-client".into());
        assert!(!edit.current(&changed));

        let mut changed = original.clone();
        changed.client.origin = Some("https://two.example".into());
        assert!(!edit.current(&changed));

        let mut changed = original.clone();
        changed.client.snapshot.as_mut().unwrap().account_id = "account-2".into();
        assert!(!edit.current(&changed));

        let mut changed = original.clone();
        changed.client.available = false;
        assert!(!edit.current(&changed));

        let mut changed = original.clone();
        changed.client.snapshot = None;
        assert!(!edit.current(&changed));

        let mut changed = original.clone();
        changed.client.snapshot.as_mut().unwrap().devices[3].label = "Other".into();
        assert!(!edit.current(&changed));

        let mut changed = original.clone();
        changed.client.snapshot.as_mut().unwrap().devices[2].device_id =
            Some("other-device".into());
        changed.client.snapshot.as_mut().unwrap().devices[3].device_id =
            Some("other-device".into());
        assert!(!edit.current(&changed));

        let mut changed = original.clone();
        changed.client.snapshot.as_mut().unwrap().devices[3].online = false;
        assert!(!edit.current(&changed));

        let mut changed = original.clone();
        changed
            .client
            .snapshot
            .as_mut()
            .unwrap()
            .bindings
            .push(RemoteDirectoryBinding {
                host_id: "laptop-host".into(),
                client_id: "this-client".into(),
                request_id: "binding".into(),
                scopes: vec![Scope::Read],
                active: true,
            });
        assert!(!edit.current(&changed));
        let (_, existing) = open(&changed);
        assert!(existing.current(&changed));
        assert_eq!(existing.scopes, vec![Scope::Read]);
        let wider = existing.toggled(Scope::Operate, true).unwrap();
        assert!(
            matches!(wider.command(&changed), Some(Client::Request { host_id, scopes })
            if host_id == "laptop-host" && scopes == [Scope::Read, Scope::Operate])
        );
        changed.client.snapshot.as_mut().unwrap().bindings[0].request_id = "new".into();
        assert!(wider.command(&changed).is_none());

        let mut changed = original.clone();
        changed
            .client
            .snapshot
            .as_mut()
            .unwrap()
            .pending
            .push(RemotePairRequest {
                request_id: "request".into(),
                host_id: "laptop-host".into(),
                client_id: "this-client".into(),
                label: "This computer".into(),
                digits: "12345678".into(),
                scopes: vec![Scope::Read],
                expires_at_ms: u64::MAX,
            });
        assert!(!edit.current(&changed));

        let mut unrelated = original.clone();
        unrelated
            .client
            .snapshot
            .as_mut()
            .unwrap()
            .pending
            .push(RemotePairRequest {
                request_id: "other-request".into(),
                host_id: "other-host".into(),
                client_id: "other-client".into(),
                label: "Other".into(),
                digits: "00000000".into(),
                scopes: vec![Scope::Read],
                expires_at_ms: u64::MAX,
            });
        assert!(edit.current(&unrelated));
    }
}
