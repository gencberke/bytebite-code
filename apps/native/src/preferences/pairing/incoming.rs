//! Incoming pairing consent. The owner starts read-only; every wider scope and
//! session management stays an explicit, live-request-bound choice.
use super::*;

const MANAGE_SESSIONS: &str = "Manage sessions on this computer";

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Review {
    pub(super) request: RemotePairRequest,
    scopes: Vec<Scope>,
    manage: bool,
}

impl Review {
    pub(super) fn new(request: &RemotePairRequest) -> Self {
        Self {
            request: request.clone(),
            scopes: vec![Scope::Read],
            manage: false,
        }
    }

    pub(super) fn current(&self, pending: &[RemotePairRequest]) -> bool {
        remaining(&self.request) > 0 && pending.contains(&self.request)
    }

    fn displayed(&self, this: &Preferences) -> bool {
        this.can_review_request()
            && this.incoming.review.as_ref() == Some(self)
            && self.current(&this.incoming.requests.borrow())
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
    pub(super) fn approve_card(&self, displayed: &Review, ready: bool, cx: &Context<Self>) -> Div {
        let request = &displayed.request;
        let seconds = remaining(request);
        let busy = !ready || !self.can_review_request() || seconds == 0;
        let mut card = self
            .card(cx)
            .gap_2()
            .p_4()
            .child(format!("{} wants to use this computer", request.label))
            .child(self.note(
                "Allow it only if you just asked from that device and it shows the same number.",
                cx,
            ))
            .child(
                div()
                    .bg(Palette::current(cx).code)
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
            ScopeChoices {
                offered: &request.scopes,
                selected: &displayed.scopes,
                disabled: busy,
            },
            cx,
            move |this, scope, enabled, cx| {
                if toggle_displayed.displayed(this)
                    && let Some(next) = toggle_displayed.toggled(scope, enabled)
                {
                    this.incoming.review = Some(next);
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
                    if !busy
                        && manage_displayed.displayed(this)
                        && let Some(next) = manage_displayed.managed(*on)
                    {
                        this.incoming.review = Some(next);
                        cx.notify();
                    }
                }));
            card = card.child(self.row(MANAGE_SESSIONS, MANAGE_DESCRIPTION, toggle, cx));
            card = card.child(self.note(
                "It sees your messages and changes, and agents it starts run commands here.",
                cx,
            ));
        }
        let mut buttons = actions().child(self.note(format!("Expires in {seconds}s"), cx));
        for (approve, label) in [(false, "Deny"), (true, "Numbers match, allow")] {
            let displayed = displayed.clone();
            buttons = buttons.child(
                button(
                    format!("{id}-{approve}"),
                    label,
                    cx,
                    move |this, window, cx| {
                        if !busy
                            && displayed.displayed(this)
                            && let Some(action) = displayed.decision(approve)
                        {
                            this.dismiss_incoming(window, cx);
                            this.run_remote(
                                Request::Decision(displayed.request.clone(), action),
                                cx,
                            );
                        }
                    },
                )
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
        assert!(review.current(std::slice::from_ref(&live)));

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
            assert!(!review.current(&[changed]));
        }

        assert!(!review.current(&[]));
    }
}
