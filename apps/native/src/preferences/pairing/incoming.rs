//! Incoming pairing consent. The owner starts read-only; every wider scope and
//! session management stays an explicit, live-request-bound choice.
use super::*;

const MANAGE_SESSIONS: &str = "Manage sessions on this computer";

#[derive(Clone)]
pub(super) struct Review {
    request: RemotePairRequest,
    scopes: Vec<Scope>,
    manage: bool,
}

impl Review {
    fn new(request: &RemotePairRequest) -> Self {
        Self {
            request: request.clone(),
            scopes: vec![Scope::Read],
            manage: false,
        }
    }

    fn matches(&self, request: &RemotePairRequest) -> bool {
        let before = &self.request;
        before.request_id == request.request_id
            && before.client_id == request.client_id
            && before.host_id == request.host_id
            && before.label == request.label
            && before.digits == request.digits
            && before.scopes == request.scopes
            && before.expires_at_ms == request.expires_at_ms
    }

    pub(super) fn current(&self, status: &Status) -> bool {
        pending(status).is_some_and(|request| self.matches(request))
    }

    fn displayed(&self, this: &Preferences) -> bool {
        if !this
            .pairing_status()
            .is_some_and(|status| self.current(status))
        {
            return false;
        }
        match this.account.pairing.incoming.as_ref() {
            None => self.scopes == [Scope::Read] && !self.manage,
            Some(edit) => {
                edit.matches(&self.request)
                    && edit.scopes == self.scopes
                    && edit.manage == self.manage
            }
        }
    }

    fn toggled(&self, scope: Scope, enabled: bool) -> Option<Self> {
        if !self.request.scopes.contains(&scope) {
            return None;
        }
        let scopes = choose(self.scopes.clone(), scope, enabled)?;
        Some(Self {
            manage: self.manage && scopes.contains(&Scope::Operate),
            scopes,
            request: self.request.clone(),
        })
    }

    fn managed(&self, enabled: bool) -> Option<Self> {
        self.scopes.contains(&Scope::Operate).then(|| Self {
            manage: enabled,
            ..self.clone()
        })
    }

    fn decision(&self, approve: bool) -> Option<Host> {
        if approve
            && (!Scope::valid_set(&self.scopes)
                || !self
                    .scopes
                    .iter()
                    .all(|scope| self.request.scopes.contains(scope))
                || self.manage && !self.scopes.contains(&Scope::Operate))
        {
            return None;
        }
        Some(Host::Decide {
            request_id: self.request.request_id.clone(),
            client_id: self.request.client_id.clone(),
            digits: self.request.digits.clone(),
            approve,
            scopes: if approve {
                self.scopes.clone()
            } else {
                Vec::new()
            },
            session_controls: (approve && self.manage).then_some(true),
        })
    }
}

impl Preferences {
    pub(super) fn approve_card(&self, request: &RemotePairRequest, cx: &Context<Self>) -> Div {
        let displayed = self
            .account
            .pairing
            .incoming
            .as_ref()
            .filter(|review| review.matches(request))
            .cloned()
            .unwrap_or_else(|| Review::new(request));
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
            );
        let id = format!("incoming-{}", request.request_id);
        let toggle_displayed = displayed.clone();
        card = self.scope_choices(
            card,
            &id,
            &request.scopes,
            &displayed.scopes,
            cx,
            move |this, scope, enabled, cx| {
                if toggle_displayed.displayed(this)
                    && let Some(next) = toggle_displayed.toggled(scope, enabled)
                {
                    this.account.pairing.incoming = Some(next);
                    cx.notify();
                }
            },
        );
        if displayed.scopes.contains(&Scope::Operate) {
            let manage_displayed = displayed.clone();
            let toggle = self
                .switch(format!("{id}-manage"), MANAGE_SESSIONS, displayed.manage)
                .small()
                .disabled(busy)
                .on_change(cx.listener(move |this, on: &bool, _, cx| {
                    if manage_displayed.displayed(this)
                        && let Some(next) = manage_displayed.managed(*on)
                    {
                        this.account.pairing.incoming = Some(next);
                        cx.notify();
                    }
                }));
            card = card.child(self.row(MANAGE_SESSIONS, MANAGE_DESCRIPTION, toggle));
            card = card.child(self.note(
                "It sees your messages and changes, and agents it starts run commands here.",
            ));
        }
        let mut buttons = actions().child(self.note(format!("Expires in {seconds}s")));
        for (approve, label) in [(false, "Deny"), (true, "Numbers match, allow")] {
            let displayed = displayed.clone();
            buttons = buttons.child(
                decision_button(format!("{id}-{approve}"), label, cx, move |this, cx| {
                    if displayed.displayed(this)
                        && let Some(action) = displayed.decision(approve)
                    {
                        this.run_remote(Request::Incoming(action), cx);
                    } else {
                        this.refresh_account_if_visible(cx);
                    }
                })
                .disabled(busy)
                .when(approve, |button| button.primary()),
            );
        }
        card.child(buttons)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> RemotePairRequest {
        RemotePairRequest {
            request_id: "request".into(),
            host_id: "host".into(),
            client_id: "client".into(),
            label: "Phone".into(),
            digits: "12345678".into(),
            scopes: vec![Scope::Read, Scope::Operate, Scope::Import],
            expires_at_ms: u64::MAX,
        }
    }

    fn status(request: RemotePairRequest) -> Status {
        Status {
            client: Default::default(),
            host: bytebite_code_contracts::RemoteHostStatus {
                mode: RemoteHostMode::Online,
                message: None,
                origin: None,
                label: None,
                username: None,
                host_id: Some(request.host_id.clone()),
                grants: vec![],
                connected: vec![],
                devices: vec![],
                pending: vec![request],
                activity: vec![],
                pending_revocations: 0,
            },
        }
    }

    #[::core::prelude::v1::test]
    fn incoming_review_starts_read_only_and_drops_import_and_management_with_operate() {
        let request = request();
        let review = Review::new(&request);
        assert_eq!(review.scopes, vec![Scope::Read]);
        assert!(!review.manage);
        assert!(review.managed(true).is_none());

        let operate = review.toggled(Scope::Operate, true).expect("operate");
        let import = operate.toggled(Scope::Import, true).expect("import");
        let managed = import.managed(true).expect("management");
        assert_eq!(
            managed.scopes,
            vec![Scope::Read, Scope::Operate, Scope::Import]
        );
        assert!(matches!(
            managed.decision(true),
            Some(Host::Decide {
                session_controls: Some(true),
                approve: true,
                ..
            })
        ));
        assert!(
            matches!(managed.decision(false), Some(Host::Decide { scopes, session_controls: None, approve: false, .. }) if scopes.is_empty())
        );

        let dropped = managed.toggled(Scope::Operate, false).expect("drop");
        assert_eq!(dropped.scopes, vec![Scope::Read]);
        let restored = dropped.toggled(Scope::Operate, true).unwrap();
        assert!(matches!(
            restored.decision(true),
            Some(Host::Decide {
                session_controls: None,
                ..
            })
        ));
    }

    #[::core::prelude::v1::test]
    fn incoming_review_binds_the_exact_live_request() {
        let live = request();
        let review = Review::new(&live);
        assert!(review.current(&status(live.clone())));

        let mutations: [fn(&mut RemotePairRequest); 7] = [
            |request| request.request_id = "other".into(),
            |request| request.client_id = "other".into(),
            |request| request.host_id = "other".into(),
            |request| request.label = "Other".into(),
            |request| request.digits = "00000000".into(),
            |request| request.scopes = vec![Scope::Read, Scope::Operate],
            |request| request.expires_at_ms = u64::MAX - 1,
        ];
        for mutate in mutations {
            let mut changed = live.clone();
            mutate(&mut changed);
            assert!(!review.current(&status(changed)));
        }

        let mut offline = status(live);
        offline.host.mode = RemoteHostMode::Off;
        assert!(!review.current(&offline));
    }
}
