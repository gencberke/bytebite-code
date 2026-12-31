//! Session management consent belongs to one exact incoming grant.
//! Opening the review never changes access; only Save on an explicit change does.
use super::*;

use crate::preferences::account::computer_name;

#[derive(Clone, PartialEq, Eq)]
struct Target {
    device_id: String,
    listed: bool,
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
            listed: !device.saved_only
                && !device.signed_out
                && matches!(status.host.mode, RemoteHostMode::Online)
                && status.host.devices.iter().any(|key| {
                    key.endpoint_id == grant.client_id
                        && key.role == bytebite_code_contracts::RemoteRole::Client
                        && !key.suspended
                }),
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
        status.access_devices().iter().any(|device| {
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
        self.target.listed
            && self.target.host_id.is_some()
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
    #[cfg(feature = "driver")]
    pub fn access_evidence(&self) -> Value {
        let Some(status) = self.pairing_status() else {
            return Value::Null;
        };
        let review = self.account.pairing.manage.as_ref().map(|edit| {
            if edit.revoking {
                "stop"
            } else if edit.consent {
                "on"
            } else {
                "off"
            }
        });
        json!({
            "off": matches!(status.host.mode, RemoteHostMode::Off),
            "grants": status.host.grants.len(),
            "managed": status.host.grants.iter().filter(|g| g.session_controls == Some(true)).count(),
            "pending": status.host.pending_revocations,
            "unsaved": self.account.unsaved_access,
            "review": review,
        })
    }

    pub(super) fn manage_card(
        &self,
        card: Div,
        device: &Device,
        grant: &RemoteGrant,
        status: &Status,
        cx: &Context<Self>,
    ) -> Div {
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
                "Stop access for {} on this computer? You will need to approve it again to reconnect.", device.label
            ), cx).px_4().py_2())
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
            let row = self.row(label, MANAGE_DESCRIPTION, switch, cx);
            #[cfg(feature = "driver")]
            let row = row.key_context("DriverAccessToggle");
            card.child(row)
        };
        let confirm = edit.clone();
        let save = decision_button(
            format!("access-confirm-{}", device.id),
            if edit.revoking { "Stop access" } else { "Save" },
            cx,
            move |this, cx| {
                if this.account.pairing.manage.as_ref() == Some(&confirm)
                    && let Some(status) = this.pairing_status()
                    && let Some(action) = confirm.decision(status)
                {
                    this.run_remote(Request::Incoming(action), cx);
                }
            },
        )
        .disabled(!edit.saveable());
        #[cfg(feature = "driver")]
        let save = save.key_context("DriverAccessConfirm");
        let save = if edit.revoking {
            save.danger()
        } else {
            save.primary()
        };
        let cancel = edit.clone();
        let cancel = decision_button(
            format!("access-cancel-{}", device.id),
            "Cancel",
            cx,
            move |this, cx| {
                if cancel.displayed(this) {
                    this.account.pairing.manage = None;
                    cx.notify();
                }
            },
        )
        .ghost();
        #[cfg(feature = "driver")]
        let cancel = cancel.key_context("DriverAccessCancel");
        card.child(actions().px_4().pb_3().child(save).child(cancel))
    }

    fn review_access(&self, edit: Edit, label: &'static str, cx: &Context<Self>) -> Button {
        #[cfg(feature = "driver")]
        let context = if edit.revoking {
            "DriverAccessRevoke"
        } else {
            "DriverAccessManage"
        };
        let button = decision_button(
            format!("review-access-{}-{}", edit.target.device_id, edit.revoking),
            label,
            cx,
            move |this, cx| {
                if this
                    .pairing_status()
                    .is_some_and(|status| edit.current(status))
                {
                    this.account.pairing.manage = Some(edit.clone());
                    cx.notify();
                }
            },
        )
        .disabled(self.pairing_status().is_none());
        #[cfg(feature = "driver")]
        let button = button.key_context(context);
        button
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
        let mut status = Status {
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
        };
        status.host.devices = status.client.snapshot.as_ref().unwrap().devices.clone();
        status
    }

    fn open(current: &Status) -> (Device, RemoteGrant, Edit) {
        let device = current.access_devices().into_iter().next().unwrap();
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
    fn an_unlisted_grant_only_allows_withdrawal_and_cannot_follow_a_replacement() {
        let mut offline = status(vec![Scope::Read, Scope::Operate], Some(true));
        assert_eq!(offline.access_devices().len(), 1);
        let online = offline.clone();
        offline.host.mode = RemoteHostMode::Off;
        offline.client = Default::default();
        assert!(offline.devices().is_empty());
        let (saved, _, mut edit) = open(&offline);
        assert!(saved.saved_only && !saved.accepting && saved.peer.is_none());
        assert!(!edit.can_grant());
        assert!(edit.toggle(false));
        assert!(!edit.toggle(true));
        assert!(matches!(
            edit.decision(&offline),
            Some(Host::SetSessionControls { allow: false, .. })
        ));
        assert!(edit.decision(&online).is_none());
        let stop = Edit {
            revoking: true,
            ..edit
        };
        assert!(
            matches!(stop.decision(&offline), Some(Host::Revoke { client_id }) if client_id == "phone")
        );
        offline.host.grants[0].request_id = "replacement".into();
        assert!(stop.decision(&offline).is_none());
    }

    #[::core::prelude::v1::test]
    fn a_client_listing_or_stale_host_cannot_authorize_management() {
        let online = status(vec![Scope::Read, Scope::Operate], None);
        let (_, _, mut shown) = open(&online);
        assert!(shown.toggle(true));
        for mode in [
            RemoteHostMode::Off,
            RemoteHostMode::Unavailable,
            RemoteHostMode::Connecting,
        ] {
            let mut stale = online.clone();
            stale.host.mode = mode;
            assert!(shown.decision(&stale).is_none());
            let (_, _, mut edited) = open(&stale);
            assert!(!edited.toggle(true));
        }
        let mut suspended = online;
        suspended.host.devices[1].suspended = true;
        assert!(shown.decision(&suspended).is_none());
        let (_, _, mut edited) = open(&suspended);
        assert!(!edited.toggle(true));
        suspended.host.devices.clear();
        assert!(!open(&suspended).2.can_grant());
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
