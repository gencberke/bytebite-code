//! Session management consent belongs to one exact incoming grant.
//! Opening the review never changes access; only Save on an explicit change does.
use super::*;

use crate::preferences::account::computer_name;

#[derive(Clone, PartialEq, Eq)]
struct Target {
    device_id: String,
    client_id: String,
    host_id: Option<String>,
    account_id: Option<String>,
    host_origin: Option<String>,
    host_username: Option<String>,
    label: String,
    grant_label: String,
    request_id: String,
    scopes: Vec<Scope>,
    previous: bool,
    host_name: String,
}

impl Target {
    fn new(device: &Device, grant: &RemoteGrant, status: &Status) -> Self {
        Self {
            device_id: device.id.clone(),
            client_id: grant.client_id.clone(),
            host_id: status.host.host_id.clone(),
            account_id: status
                .client
                .snapshot
                .as_ref()
                .map(|snapshot| snapshot.account_id.clone()),
            host_origin: status.host.origin.clone(),
            host_username: status.host.username.clone(),
            label: device.label.clone(),
            grant_label: grant.label.clone(),
            request_id: grant.request_id.clone(),
            scopes: grant.scopes.clone(),
            previous: grant.session_controls == Some(true),
            host_name: computer_name(status).to_owned(),
        }
    }

    fn current(&self, status: &Status) -> bool {
        status.devices().iter().any(|device| {
            self.device_id == device.id
                && device
                    .grant
                    .as_ref()
                    .is_some_and(|grant| self == &Self::new(device, grant, status))
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Edit {
    target: Target,
    consent: bool,
    revoking: bool,
}

impl Edit {
    fn open(device: &Device, grant: &RemoteGrant, status: &Status) -> Self {
        let target = Target::new(device, grant, status);
        let consent = target.previous;
        Self {
            target,
            consent,
            revoking: false,
        }
    }

    pub(super) fn current(&self, status: &Status) -> bool {
        self.target.current(status)
    }

    fn can_grant(&self) -> bool {
        self.target.host_id.is_some()
            && Scope::valid_set(&self.target.scopes)
            && self.target.scopes.contains(&Scope::Operate)
    }

    fn saveable(&self) -> bool {
        self.revoking || self.consent != self.target.previous && (!self.consent || self.can_grant())
    }

    fn toggle(&mut self, on: bool) -> bool {
        if self.revoking || (on && !self.can_grant()) {
            return false;
        }
        self.consent = on;
        true
    }
    fn displayed(&self, this: &Preferences) -> bool {
        this.account.pairing.manage.as_ref() == Some(self)
            && this
                .pairing_status()
                .is_some_and(|status| self.current(status))
    }

    fn decision(&self, status: &Status) -> Option<Host> {
        if !self.current(status) || !self.saveable() {
            return None;
        }
        let client_id = self.target.client_id.clone();
        Some(if self.revoking {
            Host::Revoke { client_id }
        } else {
            Host::SetSessionControls {
                client_id,
                request_id: self.target.request_id.clone(),
                allow: self.consent,
            }
        })
    }
}

impl Preferences {
    pub(super) fn manage_card(
        &self,
        card: Div,
        device: &Device,
        grant: &RemoteGrant,
        cx: &Context<Self>,
    ) -> Div {
        let Some(status) = self.pairing_status() else {
            return card;
        };
        let shown = Edit::open(device, grant, status);
        let Some(edit) = self
            .account
            .pairing
            .manage
            .as_ref()
            .filter(|edit| edit.target == shown.target)
        else {
            let mut controls = actions().px_4().pb_2();
            if shown.can_grant() || shown.target.previous {
                let label = if shown.target.previous {
                    "Stop managing sessions…"
                } else {
                    "Allow managing sessions…"
                };
                controls = controls.child(self.review_access(shown.clone(), label, cx));
            }
            let stop = Edit {
                revoking: true,
                ..shown
            };
            return card.child(controls.child(self.review_access(
                stop,
                "Stop its access to this computer…",
                cx,
            )));
        };

        let card = if edit.revoking {
            card.child(self.note(format!(
                "{} disconnects now. You have to approve it again before it can use this computer.", device.label
            )).px_4().py_2())
        } else {
            let label = format!(
                "Allow {} to manage sessions on {}",
                device.label, edit.target.host_name
            );
            let toggled = edit.clone();
            let switch = self
                .switch(
                    format!("manage-choice-{}", device.id),
                    label.clone(),
                    edit.consent,
                )
                .small()
                .disabled(!edit.consent && !edit.can_grant())
                .on_change(cx.listener(move |this, on: &bool, _, cx| {
                    if toggled.displayed(this)
                        && let Some(edit) = this.account.pairing.manage.as_mut()
                        && edit.toggle(*on)
                    {
                        cx.notify();
                    }
                }));
            card.child(self.row(label, MANAGE_DESCRIPTION, switch))
        };
        let confirm = edit.clone();
        let save = button(
            format!("access-confirm-{}", device.id),
            if edit.revoking { "Stop access" } else { "Save" },
            cx,
            move |this, _, cx| {
                if this.account.pairing.manage.as_ref() == Some(&confirm)
                    && let Some(status) = this.pairing_status()
                    && let Some(action) = confirm.decision(status)
                {
                    this.run_remote(Request::Incoming(action), cx);
                }
            },
        )
        .disabled(!edit.saveable());
        let save = if edit.revoking {
            save.danger()
        } else {
            save.primary()
        };
        let cancel = edit.clone();
        let cancel = button(
            format!("access-cancel-{}", device.id),
            "Cancel",
            cx,
            move |this, _, cx| {
                if cancel.displayed(this) {
                    this.account.pairing.manage = None;
                    cx.notify();
                }
            },
        )
        .ghost();
        card.child(actions().px_4().pb_3().child(save).child(cancel))
    }

    fn review_access(&self, edit: Edit, label: &'static str, cx: &Context<Self>) -> Button {
        button(
            format!("review-access-{}-{}", edit.target.device_id, edit.revoking),
            label,
            cx,
            move |this, _, cx| {
                if this
                    .pairing_status()
                    .is_some_and(|status| edit.current(status))
                {
                    this.account.pairing.manage = Some(edit.clone());
                    cx.notify();
                }
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::{
        RemoteClientStatus, RemoteDirectoryDevice, RemoteDirectorySnapshot, RemoteHostStatus,
        RemoteRole,
    };

    fn status(scopes: Vec<Scope>, controls: Option<bool>) -> Status {
        Status {
            host: RemoteHostStatus {
                mode: RemoteHostMode::Online,
                message: None,
                origin: Some("https://one.example".into()),
                label: Some("Host".into()),
                username: Some("owner".into()),
                host_id: Some("this-host".into()),
                grants: vec![RemoteGrant {
                    client_id: "phone".into(),
                    label: "Phone".into(),
                    request_id: "pair-1".into(),
                    scopes,
                    session_controls: controls,
                }],
                connected: vec![],
                devices: vec![],
                pending: vec![],
                activity: vec![],
                pending_revocations: 0,
            },
            client: RemoteClientStatus {
                origin: Some("https://one.example".into()),
                username: Some("owner".into()),
                label: Some("Host".into()),
                suggested_label: None,
                client_id: Some("this-client".into()),
                message: None,
                snapshot: Some(RemoteDirectorySnapshot {
                    account_id: "account-1".into(),
                    username: "owner".into(),
                    devices: vec![
                        RemoteDirectoryDevice {
                            endpoint_id: "this-client".into(),
                            device_id: Some("host-device".into()),
                            kind: None,
                            role: RemoteRole::Client,
                            label: "Host".into(),
                            suspended: false,
                            online: true,
                            last_seen_ms: 0,
                        },
                        RemoteDirectoryDevice {
                            endpoint_id: "phone".into(),
                            device_id: Some("phone-device".into()),
                            kind: None,
                            role: RemoteRole::Client,
                            label: "Phone".into(),
                            suspended: false,
                            online: true,
                            last_seen_ms: 0,
                        },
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

    fn open(current: &Status) -> (Device, RemoteGrant, Edit) {
        let device = current.devices().into_iter().next().unwrap();
        let grant = device.grant.clone().unwrap();
        let edit = Edit::open(&device, &grant, current);
        (device, grant, edit)
    }

    #[::core::prelude::v1::test]
    fn edit_is_bound_to_the_exact_target_and_previous_consent() {
        let original = status(vec![Scope::Read, Scope::Operate], None);
        let (_, _, edit) = open(&original);
        assert!(edit.current(&original));

        let mut changed = original.clone();
        changed.host.grants[0].request_id = "replacement".into();
        assert!(!edit.current(&changed));
        let stop = Edit {
            revoking: true,
            ..edit.clone()
        };
        assert!(matches!(
            stop.decision(&original),
            Some(Host::Revoke { .. })
        ));
        assert!(stop.decision(&changed).is_none());

        let mut changed = original.clone();
        changed.host.grants[0].client_id = "other".into();
        assert!(!edit.current(&changed));

        let mut changed = original.clone();
        changed.host.grants[0].scopes = vec![Scope::Read];
        assert!(!edit.current(&changed));

        let mut changed = original.clone();
        changed.host.grants[0].label = "Other".into();
        assert!(!edit.current(&changed));

        let mut changed = original.clone();
        changed.host.grants[0].session_controls = Some(true);
        assert!(!edit.current(&changed));

        let mut changed = original.clone();
        changed.host.host_id = Some("other-host".into());
        assert!(!edit.current(&changed));

        let mut changed = original.clone();
        changed.client.snapshot.as_mut().unwrap().account_id = "account-2".into();
        assert!(!edit.current(&changed));

        let mut changed = original.clone();
        changed.client.snapshot.as_mut().unwrap().devices[1].device_id =
            Some("other-device".into());
        assert!(!edit.current(&changed));

        let mut changed = original.clone();
        changed.client.snapshot.as_mut().unwrap().devices[1].label = "Other".into();
        assert!(!edit.current(&changed));
    }

    #[::core::prelude::v1::test]
    fn explicit_allow_needs_operate_and_withdrawal_still_works() {
        let operable = status(vec![Scope::Read, Scope::Operate], None);
        let (_, _, mut edit) = open(&operable);
        assert!(!edit.saveable());
        assert!(edit.toggle(true));
        assert!(edit.saveable());
        assert!(matches!(
            edit.decision(&operable),
            Some(Host::SetSessionControls { allow: true, .. })
        ));
        assert!(edit.toggle(false));
        assert!(!edit.saveable());

        let stale = status(vec![Scope::Read], Some(true));
        let (_, _, mut edit) = open(&stale);
        assert!(edit.current(&stale));
        assert!(!edit.can_grant());
        assert!(!edit.saveable());
        assert!(!edit.toggle(true));
        assert!(edit.toggle(false));
        assert!(matches!(
            edit.decision(&stale),
            Some(Host::SetSessionControls { allow: false, .. })
        ));

        let read_only = status(vec![Scope::Read], None);
        let (_, _, mut edit) = open(&read_only);
        assert!(!edit.toggle(true));
        assert!(!edit.consent);
        assert!(!edit.saveable());
    }
}
