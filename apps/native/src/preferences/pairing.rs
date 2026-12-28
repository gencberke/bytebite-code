use super::{
    account::Request,
    controls::{actions, button},
    *,
};
use crate::remote::{Device, Status};
use bytebite_code_contracts::{
    RemoteClientAction as Client, RemoteHostAction as Host, RemoteHostMode, RemotePairRequest,
    RemoteScope as Scope,
};

fn label(scope: Scope) -> &'static str {
    match scope {
        Scope::Read => "Read projects, sessions, messages and changes",
        Scope::Operate => "Start new sessions, send messages and stop turns",
        Scope::Respond => "Answer questions and decide approvals",
        Scope::FileRead => "Browse and download workspace files",
        Scope::FileWrite => "Upload and replace workspace files",
        Scope::Terminal => "Use a terminal",
        Scope::Import => "Review and import provider sessions in existing projects",
    }
}

fn choose(mut scopes: Vec<Scope>, scope: Scope, enabled: bool) -> Vec<Scope> {
    if scope == Scope::Read || scope == Scope::Import && !scopes.contains(&Scope::Operate) {
        return scopes;
    }
    scopes.retain(|item| {
        *item != scope && !(scope == Scope::Operate && !enabled && *item == Scope::Import)
    });
    if enabled {
        scopes.push(scope);
    }
    scopes
}

pub(super) fn remaining(request: &RemotePairRequest) -> u64 {
    request
        .expires_at_ms
        .saturating_sub(chrono::Utc::now().timestamp_millis().max(0) as u64)
        .div_ceil(1000)
}

impl Preferences {
    fn approve_card(&self, request: &RemotePairRequest, cx: &Context<Self>) -> Div {
        let selected = self
            .account
            .permissions
            .as_ref()
            .filter(|(id, _)| id == &request.request_id)
            .map_or_else(|| vec![Scope::Read], |(_, rights)| rights.clone());
        let seconds = remaining(request);
        let busy = self.account.busy() || seconds == 0;
        let mut card = self
            .card()
            .gap_2()
            .p_4()
            .child(format!("{} wants to use this computer", request.label))
            .child(self.note(
                "Allow it only if you just asked from that device and it shows the same number.",
            ))
            .child(
                div()
                    .bg(self.palette.code)
                    .p_3()
                    .rounded_md()
                    .text_center()
                    .text_size(px(22.))
                    .child(request.digits.clone()),
            )
            .child(self.note(label(Scope::Read)));
        for &scope in request.scopes.iter().filter(|item| **item != Scope::Read) {
            let request_id = request.request_id.clone();
            let prior = selected.clone();
            let toggle = self
                .switch(
                    format!("permission-{scope:?}"),
                    label(scope),
                    prior.contains(&scope),
                )
                .small()
                .disabled(busy || scope == Scope::Import && !prior.contains(&Scope::Operate))
                .on_change(cx.listener(move |this, on: &bool, _, cx| {
                    this.account.permissions =
                        Some((request_id.clone(), choose(prior.clone(), scope, *on)));
                    cx.notify();
                }));
            card = card.child(self.row(label(scope), "", toggle));
        }
        if selected.contains(&Scope::Terminal) {
            card = card.child(
                self.note("A terminal can run any command and reach files outside your projects.")
                    .text_color(self.palette.warning),
            );
        } else if selected.contains(&Scope::FileWrite) {
            card = card.child(
                self.note("Uploads can replace files in your projects.")
                    .text_color(self.palette.warning),
            );
        }
        let mut buttons = actions().child(self.note(format!("Expires in {seconds}s")));
        for (approve, label) in [(false, "Deny"), (true, "Numbers match, allow")] {
            let request = request.clone();
            let scopes = if approve { selected.clone() } else { vec![] };
            buttons = buttons.child(
                button(label, label, cx, move |this, _, cx| {
                    if remaining(&request) == 0 {
                        this.refresh_account_if_visible(cx);
                        return;
                    }
                    this.run_remote(
                        Request::Incoming(Host::Decide {
                            request_id: request.request_id.clone(),
                            client_id: request.client_id.clone(),
                            digits: request.digits.clone(),
                            approve,
                            scopes: scopes.clone(),
                            session_controls: None,
                        }),
                        cx,
                    );
                })
                .disabled(busy)
                .when(approve, |button| button.primary()),
            );
        }
        card.child(buttons)
    }

    fn device_card(&self, device: Device, cx: &Context<Self>) -> Div {
        let busy = self.account.busy();
        let presence = if device.signed_out {
            "Signed out"
        } else if device.connected {
            "Connected"
        } else if device.online {
            "Online"
        } else {
            "Offline"
        };
        let mut controls = actions();
        if let Some(host_id) = device.host_id
            && device.accepting
        {
            if let Some(grant) = device.binding.as_ref().filter(|b| b.active) {
                if let Some(peer) = device.peer {
                    let label = device.label.clone();
                    controls = controls.child(
                        button(
                            format!("open-{}", device.id),
                            "Open",
                            cx,
                            move |this, _, cx| {
                                if this.can_close() {
                                    cx.emit(PreferencesEvent::OpenPeer(
                                        peer.clone(),
                                        label.clone(),
                                    ));
                                }
                            },
                        )
                        .disabled(busy)
                        .primary(),
                    );
                } else {
                    let grant_id = grant.request_id.clone();
                    controls = controls.child(
                        button(
                            format!("connect-{}", device.id),
                            "Connect",
                            cx,
                            move |this, _, cx| {
                                this.run_remote(
                                    Request::Outgoing(Client::Connect {
                                        host_id: host_id.clone(),
                                        grant_id: grant_id.clone(),
                                    }),
                                    cx,
                                );
                            },
                        )
                        .disabled(busy),
                    );
                }
            } else if self.account.outgoing.is_none() {
                for (label, scopes) in [
                    ("Request read access", vec![Scope::Read]),
                    (
                        "Request control",
                        vec![Scope::Read, Scope::Operate, Scope::Respond],
                    ),
                ] {
                    let host_id = host_id.clone();
                    controls = controls.child(
                        button(
                            format!("request-{}-{label}", device.id),
                            label,
                            cx,
                            move |this, _, cx| {
                                this.run_remote(
                                    Request::Outgoing(Client::Request {
                                        host_id: host_id.clone(),
                                        scopes: scopes.clone(),
                                    }),
                                    cx,
                                );
                            },
                        )
                        .disabled(busy),
                    );
                }
            }
        }
        let mut card = self.card();
        if let Some(grant) = device.grant {
            let client = grant.client_id.clone();
            controls = controls.child(
                button(
                    format!("revoke-{}", device.id),
                    "Stop access",
                    cx,
                    move |this, _, cx| {
                        this.run_remote(
                            Request::Incoming(Host::Revoke {
                                client_id: client.clone(),
                            }),
                            cx,
                        )
                    },
                )
                .disabled(busy),
            );
            if grant.scopes.contains(&Scope::Operate) {
                let toggle = self
                    .switch(
                        format!("manage-{}", device.id),
                        "Manage sessions on this computer",
                        grant.session_controls == Some(true),
                    )
                    .small()
                    .disabled(busy)
                    .on_change(cx.listener(move |this, allow: &bool, _, cx| {
                        this.run_remote(
                            Request::Incoming(Host::SetSessionControls {
                                client_id: grant.client_id.clone(),
                                request_id: grant.request_id.clone(),
                                allow: *allow,
                            }),
                            cx,
                        );
                    }));
                card = card.child(self.row(device.label, presence, controls)).child(self.row(
                    "Manage sessions on this computer",
                    "Can change sessions and models, attach files, edit queues, resume work and archive sessions.", toggle));
            } else {
                card = card.child(self.row(device.label, presence, controls));
            }
            for scope in grant.scopes {
                card = card.child(self.note(label(scope)).px_4().pb_1());
            }
            return card;
        }
        card.child(self.row(device.label, presence, controls))
    }

    pub(super) fn devices(&self, mut page: Div, status: &Status, cx: &Context<Self>) -> Div {
        if matches!(status.host.mode, RemoteHostMode::Online)
            && let Some(request) = status.host.pending.iter().find(|request| {
                Some(&request.host_id) == status.host.host_id.as_ref() && remaining(request) > 0
            })
        {
            page = page.child(self.approve_card(request, cx));
        }
        if let Some(request) = self.account.outgoing.as_ref().filter(|r| remaining(r) > 0) {
            page = page.child(
                self.card()
                    .p_4()
                    .gap_2()
                    .child("Compare this number on the other computer.")
                    .child(div().text_size(px(22.)).child(request.digits.clone()))
                    .child(self.note(format!("Expires in {}s", remaining(request)))),
            );
        }
        if status.client.client_id.is_none() {
            page = page.child(
                actions().child(
                    button(
                        "join-account",
                        "Use this account to open other computers",
                        cx,
                        |this, _, cx| this.run_remote(Request::Outgoing(Client::Join), cx),
                    )
                    .disabled(self.account.busy()),
                ),
            );
        }
        let mut list = div().flex().flex_col().gap_2();
        let devices = status.devices();
        if devices.is_empty() {
            list = list.child(self.note(if status.client.available {
                "No other devices."
            } else {
                "Device list unavailable."
            }));
        }
        for device in devices {
            list = list.child(self.device_card(device, cx));
        }
        for activity in &status.host.activity {
            let activity_id = activity.id.clone();
            list = list.child(
                self.row(
                    activity.label.clone(),
                    "Remote activity",
                    button(
                        format!("stop-{activity_id}"),
                        "Stop",
                        cx,
                        move |this, _, cx| {
                            this.run_remote(
                                Request::Incoming(Host::StopActivity {
                                    id: activity_id.clone(),
                                }),
                                cx,
                            )
                        },
                    )
                    .disabled(self.account.busy()),
                ),
            );
        }
        page.child(self.section("Your devices", list))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn import_requires_operate_and_read_cannot_be_removed() {
        let read = vec![Scope::Read];
        assert_eq!(choose(read.clone(), Scope::Read, false), read);
        assert_eq!(choose(read.clone(), Scope::Import, true), read);
        let operate = choose(read.clone(), Scope::Operate, true);
        let import = choose(operate, Scope::Import, true);
        assert!(Scope::valid_set(&import) && import.contains(&Scope::Import));
        assert_eq!(choose(import, Scope::Operate, false), read);
    }
}
