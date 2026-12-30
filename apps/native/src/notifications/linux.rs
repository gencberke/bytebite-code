//! Freedesktop desktop notifications. The service has no permission or badge
//! API. It can accept a notification even when desktop policy silences it.
use super::{Notification, NotificationSink, Permission};
use async_channel::{Receiver, Sender};
use gio::prelude::*;
use glib::{ToVariant, Variant};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};
// GPUI does not run a GTK event loop. Keep GIO callbacks and calls on
// this private context. Do not connect to the bus until a permission
// read or an eligible delivery actually requires it.
pub(super) fn run(clicks: Sender<String>, jobs: Receiver<super::Work>) {
    let context = glib::MainContext::new();
    context.block_on(async move {
        let mut center = None;
        let mut shown = super::Shown::default();
        while let Ok(job) = jobs.recv().await {
            if center.is_none()
                && matches!(job, super::Work::Permission { .. } | super::Work::Show(..))
            {
                center = Center::start(&clicks);
            }
            if let Some(center) = &center {
                shown.process(center, job);
            }
        }
    });
}

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const FAILED: &str = "The desktop notification service did not accept the notification.";

#[derive(Default)]
struct Active {
    // A service restart can reuse an ID for an unrelated notification.
    owner: String,
    ids: BTreeMap<String, u32>,
}

impl Active {
    fn session(&mut self, sender: &str, signal: &str, args: &Variant) -> Option<String> {
        if sender != self.owner {
            return None;
        }
        match signal {
            "ActionInvoked" => {
                let (id, action) = args.get::<(u32, String)>()?;
                self.ids.iter().find_map(|(session, &shown)| {
                    (id == shown && action == "default").then(|| session.clone())
                })
            }
            "NotificationClosed" => {
                let (id, _) = args.get::<(u32, u32)>()?;
                self.ids.retain(|_, shown| *shown != id);
                None
            }
            _ => None,
        }
    }
}

pub(super) struct Center {
    proxy: gio::DBusProxy,
    subscription: Option<gio::SignalSubscriptionId>,
    active: Arc<Mutex<Active>>,
    // Serialize replacements without making a GTK signal wait for D-Bus.
    delivery: Mutex<()>,
}

impl Drop for Center {
    fn drop(&mut self) {
        if let Some(subscription) = self.subscription.take() {
            self.proxy.connection().signal_unsubscribe(subscription);
        }
    }
}

impl Center {
    pub(super) fn start(app: &Sender<String>) -> Option<Self> {
        let proxy = gio::DBusProxy::for_bus_sync(
            gio::BusType::Session,
            gio::DBusProxyFlags::DO_NOT_LOAD_PROPERTIES
                | gio::DBusProxyFlags::DO_NOT_AUTO_START_AT_CONSTRUCTION,
            None,
            SERVICE,
            PATH,
            SERVICE,
            gio::Cancellable::NONE,
        )
        .ok()?;
        let active = Arc::new(Mutex::new(Active::default()));
        let tracked = active.clone();
        let app = app.clone();
        let subscription = proxy.connection().signal_subscribe(
            Some(SERVICE),
            Some(SERVICE),
            None,
            Some(PATH),
            None,
            gio::DBusSignalFlags::NONE,
            move |_, sender, _, _, signal, args| {
                let session = tracked
                    .lock()
                    .ok()
                    .and_then(|mut active| active.session(sender, signal, args));
                if let Some(session) = session {
                    let _ = app.try_send(session);
                }
            },
        );
        Some(Self {
            proxy,
            subscription: Some(subscription),
            active,
            delivery: Mutex::default(),
        })
    }

    fn close(&self, selected: impl Fn(&String) -> bool) {
        let Ok(mut active) = self.active.lock() else {
            return;
        };
        let Active { owner, ids } = &mut *active;
        ids.retain(|session, id| {
            if !selected(session) {
                return true;
            }
            // Queue all closes without waiting for a timeout per Session at Quit.
            let call = gio::DBusMessage::new_method_call(
                Some(owner),
                PATH,
                Some(SERVICE),
                "CloseNotification",
            );
            call.set_flags(gio::DBusMessageFlags::NO_REPLY_EXPECTED);
            call.set_body(&(*id,).to_variant());
            let _ = self
                .proxy
                .connection()
                .send_message(&call, gio::DBusSendMessageFlags::NONE);
            false
        });
    }
}

fn parameters(notification: &Notification, replaces: u32) -> Variant {
    let hints = BTreeMap::from([("transient", true.to_variant())]);
    // The body can contain desktop markup. Session titles are always text.
    let body = glib::markup_escape_text(&notification.body.replace('\0', "�"));
    (
        "ByteBite Code Native",
        replaces,
        "",
        notification.title.replace('\0', "�"),
        body.as_str(),
        vec!["default", "Open Session"],
        hints,
        -1i32,
    )
        .to_variant()
}

impl NotificationSink for Center {
    fn permission(&self) -> Permission {
        if self
            .proxy
            .call_sync(
                "GetCapabilities",
                None,
                gio::DBusCallFlags::NONE,
                1500,
                gio::Cancellable::NONE,
            )
            .is_ok()
        {
            Permission::Authorized
        } else {
            Permission::Unavailable
        }
    }

    fn request_permission(&self) -> Permission {
        self.permission()
    }

    fn show(&self, notification: &Notification) -> Result<(), String> {
        let _guard = self.delivery.lock().map_err(|_| FAILED)?;
        let owner = self.proxy.name_owner().ok_or(FAILED)?;
        let replaces = {
            let mut active = self.active.lock().map_err(|_| FAILED)?;
            if active.owner != owner.as_str() {
                active.ids.clear();
                active.owner = owner.to_string();
            }
            active
                .ids
                .get(&notification.session_id)
                .copied()
                .unwrap_or_default()
        };
        let reply = self
            .proxy
            .connection()
            .call_sync(
                Some(&owner),
                PATH,
                SERVICE,
                "Notify",
                Some(&parameters(notification, replaces)),
                None,
                gio::DBusCallFlags::NONE,
                2000,
                gio::Cancellable::NONE,
            )
            .map_err(|_| FAILED)?;
        let (id,) = reply
            .get::<(u32,)>()
            .filter(|(id,)| *id != 0)
            .ok_or(FAILED)?;
        self.active
            .lock()
            .map_err(|_| FAILED)?
            .ids
            .insert(notification.session_id.clone(), id);
        Ok(())
    }

    fn remove(&self, sessions: &[String]) {
        self.close(|id| sessions.contains(id));
    }
    fn remove_all(&self) {
        self.close(|_| true);
    }
    fn set_badge(&self, _: usize) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_current_desktop_action_can_open_a_session() {
        let mut active = Active {
            owner: ":1.4".into(),
            ids: BTreeMap::from([("s".to_owned(), 9)]),
        };
        let click = (9u32, "default").to_variant();
        assert_eq!(active.session(":1.3", "ActionInvoked", &click), None);
        assert_eq!(
            active.session(":1.4", "ActionInvoked", &click).as_deref(),
            Some("s")
        );
        active.session(":1.4", "NotificationClosed", &(9u32, 1u32).to_variant());
        assert_eq!(active.session(":1.4", "ActionInvoked", &click), None);
    }

    #[test]
    fn desktop_receives_plain_session_titles_with_a_replacement_id() {
        let args = parameters(
            &Notification {
                session_id: "s".into(),
                source: "s".into(),
                kind: super::super::Kind::Completion,
                title: "Session completed",
                body: "<b>x</b> & y".into(),
            },
            19,
        );
        assert_eq!(args.type_().as_str(), "(susssasa{sv}i)");
        assert_eq!(args.child_get::<u32>(1), 19);
        assert_eq!(args.child_get::<String>(4), "&lt;b&gt;x&lt;/b&gt; &amp; y");
    }
}
