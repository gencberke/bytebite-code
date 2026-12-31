//! Device names and removal belong to the current account directory.
use super::*;
use crate::preferences::account::{computer_name, name_change};
use bytebite_code_contracts::RemoteRole;
use gpui_component::input::InputEvent;
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Clone, PartialEq, Eq)]
struct Grant {
    client_id: String,
    request_id: String,
    label: String,
    scopes: Vec<Scope>,
    session_controls: Option<bool>,
}

// Presence may change during an edit. Neither side of the pairing may change.
#[derive(Clone, PartialEq, Eq)]
struct Target {
    origin: String,
    account_id: String,
    client_id: String,
    host_id: Option<String>,
    host_origin: Option<String>,
    host_username: Option<String>,
    device_id: String,
    endpoint_id: String,
    keys: BTreeMap<String, RemoteRole>,
    label: String,
    signed_out: bool,
    grant: Option<Grant>,
    binding_id: Option<String>,
}

impl Target {
    fn computer(status: &Status) -> Option<Self> {
        let client = &status.client;
        let snapshot = client.snapshot.as_ref().filter(|_| client.available)?;
        let id = client.client_id.as_ref()?;
        let key = snapshot.devices.iter().find(|key| {
            &key.endpoint_id == id && !key.suspended && key.role == RemoteRole::Client
        })?;
        Some(Self {
            origin: client.origin.clone()?,
            account_id: snapshot.account_id.clone(),
            client_id: id.clone(),
            host_id: status.host.host_id.clone(),
            host_origin: status.host.origin.clone(),
            host_username: status.host.username.clone(),
            device_id: key.device_id.clone().unwrap_or_else(|| id.clone()),
            endpoint_id: id.clone(),
            keys: BTreeMap::new(),
            label: computer_name(status).to_owned(),
            signed_out: false,
            grant: None,
            binding_id: None,
        })
    }

    fn new(device: &Device, status: &Status) -> Option<Self> {
        let client = &status.client;
        if device.saved_only || !client.available {
            return None;
        }
        Some(Self {
            origin: client.origin.clone()?,
            account_id: client.snapshot.as_ref()?.account_id.clone(),
            client_id: client.client_id.clone()?,
            host_id: status.host.host_id.clone(),
            host_origin: status.host.origin.clone(),
            host_username: status.host.username.clone(),
            device_id: device.id.clone(),
            endpoint_id: device.endpoint_id.clone(),
            keys: device.keys.clone(),
            label: device.label.clone(),
            signed_out: device.signed_out,
            grant: device.grant.as_ref().map(|g| Grant {
                client_id: g.client_id.clone(),
                request_id: g.request_id.clone(),
                label: g.label.clone(),
                scopes: g.scopes.clone(),
                session_controls: g.session_controls,
            }),
            binding_id: device.binding.as_ref().map(|b| b.request_id.clone()),
        })
    }

    fn current(&self, status: &Status) -> bool {
        if self.endpoint_id == self.client_id {
            return Self::computer(status).as_ref() == Some(self);
        }
        // Rebuild from the directory, which excludes both keys of this computer.
        status.devices().iter().any(|device| {
            device.id == self.device_id && Self::new(device, status).as_ref() == Some(self)
        })
    }

    fn rename(&self, status: &Status, input: &str) -> Option<Request> {
        if self.signed_out || !self.current(status) {
            return None;
        }
        let label = name_change(input, &self.label).ok()??;
        Some(Request::Outgoing(Client::Rename {
            endpoint_id: self.endpoint_id.clone(),
            label: label.to_owned(),
        }))
    }

    fn remove(&self, status: &Status) -> Option<Request> {
        (self.endpoint_id != self.client_id && self.current(status)).then(|| {
            Request::ForgetDevice {
                endpoint_id: self.endpoint_id.clone(),
                client_ids: self
                    .keys
                    .iter()
                    .filter(|(_, role)| self.host_id.is_some() && **role == RemoteRole::Client)
                    .map(|(id, _)| id.clone())
                    .collect(),
            }
        })
    }
}

pub(super) struct Edit {
    target: Target,
    name: Option<Entity<InputState>>,
}

impl Edit {
    pub(super) fn current(&self, status: &Status) -> bool {
        self.target.current(status)
    }

    fn displayed(&self, this: &Preferences) -> bool {
        this.account
            .pairing
            .identity
            .as_deref()
            .is_some_and(|edit| std::ptr::eq(self, edit))
    }
}

impl Preferences {
    pub(in crate::preferences) fn computer_identity(
        &self,
        card: Div,
        status: &Status,
        cx: &Context<Self>,
    ) -> Div {
        let Some(target) = Target::computer(status) else {
            return card;
        };
        self.identity_actions(card, target, cx)
    }

    pub(super) fn identity_card(
        &self,
        card: Div,
        device: &Device,
        status: &Status,
        cx: &Context<Self>,
    ) -> Div {
        let Some(target) = Target::new(device, status) else {
            return card;
        };
        self.identity_actions(card, target, cx)
    }

    fn identity_actions(&self, card: Div, target: Target, cx: &Context<Self>) -> Div {
        let busy = self.pairing_status().is_none();
        let mut controls = actions().px_4().pb_2();
        let Some(edit) = self
            .account
            .pairing
            .identity
            .as_ref()
            .filter(|e| e.target == target)
        else {
            if !target.signed_out {
                let rename = target.clone();
                controls = controls.child(
                    button(
                        format!("rename-device-{}", target.device_id),
                        "Rename",
                        cx,
                        move |this, window, cx| {
                            if !this.pairing_status().is_some_and(|s| rename.current(s)) {
                                return;
                            }
                            let input = cx.new(|cx| {
                                InputState::new(window, cx)
                                    .placeholder("Device name")
                                    .default_value(rename.label.clone())
                            });
                            cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
                                if matches!(event, InputEvent::Change) {
                                    cx.notify();
                                }
                            })
                            .detach();
                            input.update(cx, |field, cx| {
                                field.focus(window, cx);
                                field.select_all(window, cx);
                            });
                            this.account.pairing.identity = Some(Rc::new(Edit {
                                target: rename.clone(),
                                name: Some(input),
                            }));
                            cx.notify();
                        },
                    )
                    .disabled(busy),
                );
            }
            if target.endpoint_id == target.client_id {
                return card.child(controls);
            }
            return card.child(
                controls.child(
                    decision_button(
                        format!("remove-device-{}", target.device_id),
                        "Remove device…",
                        cx,
                        move |this, cx| {
                            if this.pairing_status().is_some_and(|s| target.current(s)) {
                                this.account.pairing.identity = Some(Rc::new(Edit {
                                    target: target.clone(),
                                    name: None,
                                }));
                                cx.notify();
                            }
                        },
                    )
                    .disabled(busy)
                    .ghost(),
                ),
            );
        };

        let mut card = card;
        let mut disabled = busy;
        let label = if let Some(input) = &edit.name {
            controls = controls.child(
                div()
                    .min_w_0()
                    .flex_grow(1.)
                    .flex_basis(px(176.))
                    .child(Input::new(input).disabled(busy)),
            );
            match name_change(&input.read(cx).value(), &target.label) {
                Ok(Some(_)) => {}
                Ok(None) => disabled = true,
                Err(message) => {
                    disabled = true;
                    card = card.child(self.error(message, cx).px_4().pb_2());
                }
            }
            "Save"
        } else {
            card = card.child(self.note(format!(
                "Remove {}? This signs the device out everywhere. To reconnect, it must sign in and be approved again.",
                target.label
            ), cx).px_4().pb_2());
            "Remove device"
        };
        let cancel = edit.clone();
        let cancel = decision_button(
            format!("device-cancel-{}", target.device_id),
            "Cancel",
            cx,
            move |this, cx| {
                if cancel.displayed(this) {
                    this.account.pairing.identity = None;
                    cx.notify();
                }
            },
        )
        .ghost();
        let confirm = edit.clone();
        let save = decision_button(
            format!("device-confirm-{}", target.device_id),
            label,
            cx,
            move |this, cx| {
                let Some(status) = this.pairing_status().filter(|_| confirm.displayed(this)) else {
                    return;
                };
                let request = match &confirm.name {
                    Some(input) => confirm.target.rename(status, &input.read(cx).value()),
                    None => confirm.target.remove(status),
                };
                if let Some(request) = request {
                    this.run_remote(request, cx);
                }
            },
        )
        .disabled(disabled);
        let save = if edit.name.is_some() {
            save.primary()
        } else {
            save.danger()
        };
        card.child(controls.child(cancel).child(save))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::{
        RemoteClientStatus, RemoteDirectoryDevice, RemoteDirectorySnapshot, RemoteHostStatus,
    };

    fn status() -> Status {
        let key = |id: &str, role| RemoteDirectoryDevice {
            endpoint_id: id.into(),
            device_id: Some("laptop".into()),
            label: "Laptop".into(),
            kind: None,
            role,
            online: true,
            suspended: false,
            last_seen_ms: 0,
        };
        Status {
            client: RemoteClientStatus {
                available: true,
                origin: Some("https://one.example".into()),
                client_id: Some("this-client".into()),
                snapshot: Some(RemoteDirectorySnapshot {
                    account_id: "owner".into(),
                    username: "owner".into(),
                    devices: vec![
                        key("client", RemoteRole::Client),
                        key("host", RemoteRole::Host),
                    ],
                    pending: vec![],
                    bindings: vec![],
                    version: 1,
                    language: "en".into(),
                    theme: "system".into(),
                    lease_until_ms: 0,
                }),
                ..Default::default()
            },
            host: RemoteHostStatus {
                mode: RemoteHostMode::Online,
                message: None,
                origin: Some("https://one.example".into()),
                username: Some("owner".into()),
                label: None,
                host_id: Some("this-host".into()),
                grants: vec![RemoteGrant {
                    client_id: "client".into(),
                    label: "Laptop".into(),
                    request_id: "grant".into(),
                    scopes: vec![Scope::Read],
                    session_controls: None,
                }],
                connected: vec![],
                devices: vec![],
                pending: vec![],
                activity: vec![],
                pending_revocations: 0,
            },
        }
    }

    #[::core::prelude::v1::test]
    fn this_computer_can_only_rename_the_current_signed_in_key() {
        let mut current = status();
        current.client.client_id = Some("client".into());
        let target = Target::computer(&current).unwrap();
        assert!(matches!(target.rename(&current, " Desk "),
            Some(Request::Outgoing(Client::Rename { endpoint_id, label }))
            if endpoint_id == "client" && label == "Desk"));
        assert!(target.remove(&current).is_none());
        let mut changed = current.clone();
        changed.client.snapshot.as_mut().unwrap().account_id = "other".into();
        assert!(target.rename(&changed, "Desk").is_none());
        let mut changed = current.clone();
        changed.client.origin = Some("https://two.example".into());
        assert!(target.rename(&changed, "Desk").is_none());
        let snapshot = current.client.snapshot.as_mut().unwrap();
        snapshot.devices[0].endpoint_id = "replacement".into();
        current.client.client_id = Some("replacement".into());
        assert!(target.rename(&current, "Desk").is_none());
    }

    #[::core::prelude::v1::test]
    fn directory_actions_use_the_host_key_but_revoke_the_paired_client() {
        let mut current = status();
        let target = Target::new(&current.devices()[0], &current).unwrap();
        current.client.snapshot.as_mut().unwrap().devices[1].online = false;
        assert!(matches!(target.rename(&current, " New name "),
            Some(Request::Outgoing(Client::Rename { endpoint_id, label }))
            if endpoint_id == "host" && label == "New name"));
        assert!(target.rename(&current, " Laptop ").is_none());
        assert!(matches!(target.remove(&current),
            Some(Request::ForgetDevice { endpoint_id, client_ids })
            if endpoint_id == "host" && client_ids == ["client"]));
        current.host.grants[0].request_id = "replacement".into();
        assert!(target.remove(&current).is_none());
        assert!(target.rename(&current, "Other").is_none());
        current.host.grants.clear();
        for key in &mut current.client.snapshot.as_mut().unwrap().devices {
            key.suspended = true;
        }
        let signed_out = Target::new(&current.devices()[0], &current).unwrap();
        assert!(signed_out.rename(&current, "Other").is_none());
        assert!(matches!(
            signed_out.remove(&current),
            Some(Request::ForgetDevice { client_ids, .. }) if client_ids == ["client"]
        ));
    }

    #[::core::prelude::v1::test]
    fn removal_binds_all_directory_keys_even_without_visible_grants() {
        let mut current = status();
        current.host.grants.clear();
        let original = Target::new(&current.devices()[0], &current).unwrap();
        let keys = &mut current.client.snapshot.as_mut().unwrap().devices;
        let mut second = keys[0].clone();
        second.endpoint_id = "second".into();
        keys.push(second);
        assert!(original.remove(&current).is_none());
        let target = Target::new(&current.devices()[0], &current).unwrap();
        assert!(matches!(target.remove(&current),
            Some(Request::ForgetDevice { endpoint_id, client_ids })
            if endpoint_id == "host" && client_ids == ["client", "second"]));
        current.client.snapshot.as_mut().unwrap().devices[2].role = RemoteRole::Host;
        assert!(target.remove(&current).is_none());
        current.host.host_id = None;
        let outgoing_only = Target::new(&current.devices()[0], &current).unwrap();
        assert!(matches!(outgoing_only.remove(&current),
            Some(Request::ForgetDevice { client_ids, .. }) if client_ids.is_empty()));
    }

    #[::core::prelude::v1::test]
    fn confirmation_cannot_follow_a_changed_or_unavailable_directory() {
        let original = status();
        let target = Target::new(&original.devices()[0], &original).unwrap();
        let mut pairing = Pairing {
            identity: Some(Rc::new(Edit {
                target: target.clone(),
                name: None,
            })),
            ..Default::default()
        };
        pairing.reconcile(Some(&original));
        assert!(pairing.identity.is_some());
        let mut changed = original.clone();
        changed.client.snapshot.as_mut().unwrap().account_id = "other".into();
        pairing.reconcile(Some(&changed));
        assert!(pairing.identity.is_none());
        assert!(target.remove(&changed).is_none());
        let mut changed = original.clone();
        changed.client.origin = Some("https://two.example".into());
        assert!(target.remove(&changed).is_none());
        let mut changed = original.clone();
        changed.client.snapshot.as_mut().unwrap().devices[1].endpoint_id = "new".into();
        assert!(target.remove(&changed).is_none());
        let mut changed = original.clone();
        changed.client.client_id = Some("client".into());
        assert!(target.remove(&changed).is_none());
        let mut changed = original;
        changed.client.available = false;
        assert!(target.remove(&changed).is_none());
        changed.client = Default::default();
        let saved = &changed.access_devices()[0];
        assert!(saved.saved_only && Target::new(saved, &changed).is_none());
    }
}
