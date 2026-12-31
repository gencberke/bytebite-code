use super::{
    account::Request,
    controls::{actions, button},
    *,
};
use crate::remote::{Device, Status};
use bytebite_code_contracts::{
    RemoteClientAction as Client, RemoteGrant, RemoteHostAction as Host, RemoteHostMode,
    RemotePairRequest, RemoteScope as Scope,
};

mod activity;
mod identity;
mod incoming;
mod management;
mod prompt;
pub(super) use prompt::Incoming;
mod request;

const MANAGE_DESCRIPTION: &str = "Rename, pin, mark unread, fork, archive and restore sessions, choose harnesses for new sessions and select models, attach files to messages, edit or remove queued messages, resume or steer work, and stop subagents when archiving.";

// Keep each unsubmitted choice local to the exact request or grant shown.
// Losing the account projection cannot transfer a choice to a later device.
#[derive(Default)]
pub(super) struct Pairing {
    pub(super) refreshing: bool,
    adding: Option<Server>,
    identity: Option<std::rc::Rc<identity::Edit>>,
    manage: Option<management::Edit>,
    outgoing: Option<request::Edit>,
}

struct ScopeChoices<'a> {
    offered: &'a [Scope],
    selected: &'a [Scope],
    disabled: bool,
}

impl Pairing {
    pub(super) fn cancel_identity(&mut self) {
        self.identity = None;
    }

    pub(super) fn waiting(refreshing: bool) -> Self {
        Self {
            refreshing,
            ..Default::default()
        }
    }

    pub(super) fn reconcile(&mut self, status: Option<&Status>) {
        let Some(status) = status else {
            *self = Self::default();
            return;
        };
        self.refreshing = false;
        self.adding = self
            .adding
            .take()
            .filter(|shown| Server::current(status).as_ref() == Some(shown));
        self.identity = self.identity.take().filter(|edit| edit.current(status));
        self.manage = self.manage.take().filter(|edit| edit.current(status));
        self.outgoing = self.outgoing.take().filter(|edit| edit.current(status));
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Server {
    origin: String,
    endpoint: String,
}

impl Server {
    fn current(status: &Status) -> Option<Self> {
        let client = &status.client;
        let host = &status.host;
        Some(Self {
            origin: client.origin.as_ref().or(host.origin.as_ref())?.clone(),
            endpoint: client.client_id.as_ref().or(host.host_id.as_ref())?.clone(),
        })
    }
}

// These buttons replace their own card. Keep keyboard navigation on a
// rendered Settings element when the focused button disappears.
pub(super) fn decision_button(
    key: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &Context<Preferences>,
    action: impl Fn(&mut Preferences, &mut Context<Preferences>) + 'static,
) -> Button {
    button(key, label, cx, move |this, window, cx| {
        window.focus(&this.focus, cx);
        action(this, cx);
    })
}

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

fn choose(mut scopes: Vec<Scope>, scope: Scope, enabled: bool) -> Option<Vec<Scope>> {
    if scope == Scope::Read || scope == Scope::Import && !scopes.contains(&Scope::Operate) {
        return None;
    }
    scopes.retain(|item| {
        *item != scope && !(scope == Scope::Operate && !enabled && *item == Scope::Import)
    });
    if enabled {
        scopes.push(scope);
    }
    Some(scopes)
}

pub(super) fn remaining(request: &RemotePairRequest) -> u64 {
    request
        .expires_at_ms
        .saturating_sub(chrono::Utc::now().timestamp_millis().max(0) as u64)
        .div_ceil(1000)
}

impl Preferences {
    fn scope_choices(
        &self,
        mut card: Div,
        id: &str,
        choices: ScopeChoices<'_>,
        cx: &Context<Self>,
        change: impl Fn(&mut Preferences, Scope, bool, &mut Context<Preferences>) + 'static,
    ) -> Div {
        let ScopeChoices {
            offered,
            selected,
            disabled,
        } = choices;
        let change = std::rc::Rc::new(change);
        card = card.child(self.note(label(Scope::Read), cx).px_4());
        for &scope in offered.iter().filter(|item| **item != Scope::Read) {
            let change = change.clone();
            let disabled =
                disabled || scope == Scope::Import && !selected.contains(&Scope::Operate);
            let toggle = self
                .switch(
                    format!("{id}-{scope:?}"),
                    label(scope),
                    selected.contains(&scope),
                )
                .small()
                .disabled(disabled)
                .on_change(cx.listener(move |this, on: &bool, _, cx| {
                    if !disabled {
                        change(this, scope, *on, cx);
                    }
                }));
            card = card.child(self.row(label(scope), "", toggle, cx));
        }
        if selected.contains(&Scope::Terminal) {
            card = card.child(
                self.note(
                    "A terminal can run any command and reach files outside your projects.",
                    cx,
                )
                .px_4()
                .text_color(Palette::current(cx).warning),
            );
        } else if selected.contains(&Scope::FileWrite) {
            card = card.child(
                self.note("Uploads can replace files in your projects.", cx)
                    .px_4()
                    .text_color(Palette::current(cx).warning),
            );
        }
        card
    }

    fn device_card(&self, device: Device, status: &Status, cx: &Context<Self>) -> Div {
        let busy = self.account.busy();
        let presence = if device.saved_only {
            "Saved access · Status unknown"
        } else if device.signed_out {
            "Signed out"
        } else if device.connected {
            "Connected"
        } else if device.online {
            "Online"
        } else {
            "Offline"
        };
        let mut controls = actions();
        if let Some(host_id) = device.host_id.clone()
            && device.accepting
        {
            if let Some(grant) = device.binding.as_ref().filter(|b| b.active) {
                if let Some(peer) = device.peer.clone() {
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
            }
        }
        let mut card = self.card(cx);
        card = card.child(self.row(device.label.clone(), presence, controls, cx));
        card = self.identity_card(card, &device, status, cx);
        if let Some(grant) = &device.grant {
            card = self.manage_card(card, &device, grant, status, cx);
            for &scope in &grant.scopes {
                card = card.child(self.note(label(scope), cx).px_4().pb_1());
            }
        }
        if device.accepting && status.client.client_id.is_some() && !self.requesting_access() {
            card = self.request_card(card, &device, status, cx);
        }
        card
    }

    pub(super) fn devices(
        &self,
        mut page: Div,
        status: &Status,
        show_add: bool,
        cx: &Context<Self>,
    ) -> Div {
        if self.account.pairing.refreshing {
            return page.child(self.note("Checking your devices…", cx));
        }
        page = self.deferred_requests(page, status, cx);
        if let Some(request) =
            self.account.outgoing.as_ref().filter(|r| {
                status.client.client_id.as_ref() == Some(&r.client_id) && remaining(r) > 0
            })
        {
            let id = request.request_id.clone();
            let client = request.client_id.clone();
            let host = request.host_id.clone();
            page = page.child(
                self.card(cx)
                    .p_4()
                    .gap_2()
                    .child("Compare this number on the other computer.")
                    .child(div().text_size(px(22.)).child(request.digits.clone()))
                    .child(self.note(format!("Expires in {}s", remaining(request)), cx))
                    .child(self.note("Stopping here only hides this number. The other computer can still decide the request.", cx))
                    .child(actions().child(decision_button("stop-waiting", "Stop waiting", cx, move |this, cx| {
                        if this.pairing_status().is_some()
                            && this.account.outgoing.as_ref().is_some_and(|current| {
                                current.request_id == id && current.client_id == client && current.host_id == host
                            })
                        {
                            this.account.outgoing = None;
                            cx.notify();
                        }
                    }).disabled(self.account.busy()))),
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
        if show_add && let Some(server) = Server::current(status) {
            let adding = self.account.pairing.adding.as_ref() == Some(&server);
            list = list.child(
                actions().px_4().child(
                    button(
                        "add-device",
                        if adding { "Hide" } else { "Add device" },
                        cx,
                        move |this, _, cx| {
                            if this.pairing_status().and_then(Server::current).as_ref()
                                == Some(&server)
                            {
                                this.account.pairing.adding = (!adding).then(|| server.clone());
                                cx.notify();
                            }
                        },
                    )
                    .disabled(self.pairing_status().is_none()),
                ),
            );
            if adding {
                list = list.child(
                    self.card(cx)
                        .p_4()
                        .child(self.server_instructions(status, cx)),
                );
            }
        }
        if status.host.pending_revocations > 0 && !self.account.unsaved_access {
            list = list.child(self.note(
                "Access stopped on this computer. The server will receive the change when this computer reconnects.",
             cx));
        }
        let devices = status.access_devices();
        if devices.is_empty() && self.account.pairing.adding.is_none() {
            list = list.child(self.note(
                if status.client.available {
                    "No other devices."
                } else {
                    "Device list unavailable."
                },
                cx,
            ));
        }
        for device in devices {
            list = list.child(self.device_card(device, status, cx));
        }
        self.remote_activity(
            page.child(self.section("Your devices", list, cx)),
            status,
            cx,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn import_requires_operate_and_read_cannot_be_removed() {
        let read = vec![Scope::Read];
        assert!(choose(read.clone(), Scope::Read, false).is_none());
        assert!(choose(read.clone(), Scope::Import, true).is_none());
        let operate = choose(read.clone(), Scope::Operate, true).unwrap();
        let import = choose(operate, Scope::Import, true).unwrap();
        assert!(Scope::valid_set(&import) && import.contains(&Scope::Import));
        assert_eq!(choose(import, Scope::Operate, false).unwrap(), read);
    }
}
