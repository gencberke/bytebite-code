//! The isolated desktop uses the normal worker without talking to the OS.
use super::{Notification, NotificationSink, Permission};
use async_channel::Sender;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

#[derive(Clone)]
pub(super) struct Center {
    pub record: Arc<Mutex<Record>>,
    #[cfg(test)]
    clicks: Sender<String>,
}

pub(super) struct Record {
    pub permission: Permission,
    pub deliveries: usize,
    pub shown: HashMap<String, (&'static str, String)>,
    pub badge: usize,
}

impl Center {
    pub fn new(_clicks: Sender<String>) -> Self {
        Self {
            record: Arc::new(Mutex::new(Record {
                permission: Permission::NotDetermined,
                deliveries: 0,
                shown: HashMap::new(),
                badge: 0,
            })),
            #[cfg(test)]
            clicks: _clicks,
        }
    }

    #[cfg(test)]
    pub fn click(&self, id: &str) -> bool {
        self.record.lock().unwrap().shown.contains_key(id)
            && self.clicks.try_send(id.to_owned()).is_ok()
    }
}

impl NotificationSink for Center {
    fn permission(&self) -> Permission {
        self.record.lock().unwrap().permission
    }

    fn request_permission(&self) -> Permission {
        self.record.lock().unwrap().permission = Permission::Authorized;
        Permission::Authorized
    }

    fn show(&self, notification: &Notification) -> Result<(), String> {
        let mut record = self.record.lock().unwrap();
        record.deliveries += 1;
        record.shown.insert(
            notification.session_id.clone(),
            (notification.title, notification.body.clone()),
        );
        Ok(())
    }

    fn remove(&self, session_ids: &[String]) {
        let mut record = self.record.lock().unwrap();
        for id in session_ids {
            record.shown.remove(id);
        }
    }

    fn remove_all(&self) {
        self.record.lock().unwrap().shown.clear();
    }

    fn set_badge(&self, count: usize) {
        self.record.lock().unwrap().badge = count;
    }
}
