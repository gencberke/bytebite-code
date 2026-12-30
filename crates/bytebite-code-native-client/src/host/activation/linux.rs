//! GApplication routes activation over the desktop session bus. Keep its
//! callbacks on a private GLib context, independent of the GPUI backend.
use async_channel::Sender;
use gio::prelude::*;
use glib::ToVariant;
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

fn register(name: &str) -> Option<gio::Application> {
    let app = gio::Application::new(Some(name), gio::ApplicationFlags::FLAGS_NONE);
    app.register(None::<&gio::Cancellable>).ok()?;
    app.dbus_connection()?;
    Some(app)
}

pub(super) fn listen(name: String, send: Sender<()>) -> bool {
    std::thread::Builder::new()
        .name("Window activation".into())
        .spawn(move || {
            let context = glib::MainContext::new();
            let _ = context.with_thread_default(|| {
                let Some(app) = register(&name).filter(|app| !app.is_remote()) else {
                    return;
                };
                let requests = send.clone();
                app.connect_activate(move |_| {
                    let _ = requests.try_send(());
                });
                context.block_on(send.closed());
            });
        })
        .is_ok()
}

pub(super) fn request(name: &str) -> bool {
    // A contender must never register the name, even in the interval
    // between the owner taking the profile lock and starting its listener.
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return false;
    };
    let deadline = Instant::now() + Duration::from_secs(1);
    let owner = (name,).to_variant();
    loop {
        let Ok(reply) = bus.call_sync(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "NameHasOwner",
            Some(&owner),
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            250,
            gio::Cancellable::NONE,
        ) else {
            return false;
        };
        match reply.get::<(bool,)>() {
            Some((true,)) => break,
            Some((false,)) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(40))
            }
            _ => return false,
        }
    }
    let path = format!("/{}", name.replace('.', "/"));
    let platform = HashMap::<String, glib::Variant>::new();
    bus.call_sync(
        Some(name),
        &path,
        "org.freedesktop.Application",
        "Activate",
        Some(&(platform,).to_variant()),
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        1000,
        gio::Cancellable::NONE,
    )
    .is_ok()
}
