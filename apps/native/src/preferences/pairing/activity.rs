//! A shell may detach and a transfer may advance while a click is pending.
use super::*;
use bytebite_code_contracts::RemoteIoActivity as Activity;

fn same_activity(shown: &Activity, current: &Activity) -> bool {
    shown.id == current.id
        && shown.device == current.device
        && shown.session_id == current.session_id
        && shown.kind == current.kind
        && shown.label == current.label
        && shown.size == current.size
}

fn detail(item: &Activity, device: &str) -> String {
    let kind = if item.kind == "terminal" {
        "Shell"
    } else {
        "File transfer"
    };
    let state = if item.size > 0 {
        format!(
            "{}%",
            u128::from(item.offset.min(item.size)) * 100 / u128::from(item.size)
        )
    } else if item.attached {
        "Attached".into()
    } else {
        "Detached".into()
    };
    format!("{device} · {kind} · {state}")
}

impl Preferences {
    pub(super) fn remote_activity(&self, page: Div, status: &Status, cx: &Context<Self>) -> Div {
        let host = &status.host;
        if host.activity.is_empty() {
            return page;
        }
        let mut card = self.card(cx);
        for item in &host.activity {
            let device = status
                .client
                .snapshot
                .iter()
                .flat_map(|snapshot| &snapshot.devices)
                .chain(&host.devices)
                .find(|key| key.endpoint_id == item.device)
                .map_or("Another device", |key| key.label.as_str());
            let action = if item.kind == "terminal" {
                "End shell"
            } else {
                "Cancel transfer"
            };
            let shown = item.clone();
            let host_id = host.host_id.clone();
            let origin = host.origin.clone();
            let stop = decision_button(format!("stop-{}", item.id), action, cx, move |this, cx| {
                if let Some(status) = this.pairing_status()
                    && host_id.is_some()
                    && status.host.host_id == host_id
                    && status.host.origin == origin
                    && status
                        .host
                        .activity
                        .iter()
                        .any(|item| same_activity(&shown, item))
                {
                    this.run_remote(
                        Request::Incoming(Host::StopActivity {
                            id: shown.id.clone(),
                        }),
                        cx,
                    );
                }
            })
            .accessibility_label(format!("{action} · {}", item.label))
            .disabled(host.host_id.is_none() || self.pairing_status().is_none());
            card = card.child(self.row(item.label.clone(), &detail(item, device), stop, cx));
        }
        page.child(self.section("In use from other devices", card, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn activity_tracks_progress_but_a_stop_cannot_follow_another_session_or_device() {
        let shown = Activity {
            device: "phone".into(),
            session_id: "one".into(),
            id: "transfer".into(),
            label: "data.csv".into(),
            kind: "download".into(),
            attached: true,
            offset: 1,
            size: 3,
        };
        assert_eq!(detail(&shown, "Phone"), "Phone · File transfer · 33%");
        let mut current = shown.clone();
        current.offset = 2;
        current.attached = false;
        assert!(same_activity(&shown, &current));
        current.device = "other".into();
        assert!(!same_activity(&shown, &current));
        current.device = shown.device.clone();
        current.session_id = "two".into();
        assert!(!same_activity(&shown, &current));
        current.kind = "terminal".into();
        current.size = 0;
        assert_eq!(detail(&current, "Phone"), "Phone · Shell · Detached");
    }
}
