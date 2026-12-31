//! Optional same-user relay on a Linux gateway. Only the encrypted Iroh
//! transport may use this route; the directory always uses its HTTPS origin.
use iroh::RelayUrl;
use std::time::Duration;

pub(super) fn supported(origin: &str) -> bool {
    cfg!(target_os = "linux") && origin.starts_with("https://")
}

pub(super) async fn discover(origin: &str, account: &str) -> Option<RelayUrl> {
    #[cfg(target_os = "linux")]
    {
        if !supported(origin) {
            return None;
        }
        let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
        let origin = origin.to_owned();
        let account = account.to_owned();
        tokio::task::spawn_blocking(move || {
            linux::read(
                std::path::Path::new(&runtime),
                &origin,
                &account,
                rustix::process::geteuid().as_raw(),
            )
        })
        .await
        .ok()
        .flatten()
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (origin, account);
        None
    }
}

/// The file is atomically replaced on restart. Confirm disappearance on a
/// second poll, and give a registered relay several chances to reconnect.
#[derive(Default)]
pub(super) struct Monitor {
    missing: bool,
    offline: u8,
}

impl Monitor {
    /// The time to the next look at the registration. Nobody gains from a
    /// quicker route while no device is connected, but a loss that has begun
    /// is still confirmed at once.
    pub fn wait(&self, connected: bool) -> Duration {
        let settled = !self.missing && self.offline == 0;
        Duration::from_secs(if settled && !connected { 15 } else { 2 })
    }

    pub fn rebind(
        &mut self,
        observed: &Option<RelayUrl>,
        latest: &Option<RelayUrl>,
        local: bool,
        online: bool,
    ) -> bool {
        if observed != latest && (latest.is_some() || self.missing) {
            return true;
        }
        self.missing = observed != latest;
        self.offline = if local && !online {
            self.offline + 1
        } else {
            0
        };
        self.offline >= 3
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use rustix::fs::{
        AtFlags, CWD, FileType, Mode, OFlags, ResolveFlags, fstat, openat, openat2, statat,
    };
    use serde::Deserialize;
    use std::{fs::File, io::Read, path::Path};

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Registration {
        origin: String,
        port: u16,
        capability: String,
    }

    fn valid_id(s: &str) -> bool {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }

    pub(super) fn read(runtime: &Path, origin: &str, account: &str, uid: u32) -> Option<RelayUrl> {
        if !runtime.is_absolute()
            || runtime.canonicalize().ok()?.as_os_str() != runtime.as_os_str()
            || !valid_id(account)
            || !origin.starts_with("https://")
            || crate::directory::origin(origin).ok()? != origin
        {
            return None;
        }
        // Pin the two directories before inspecting either leaf. Unsupported
        // openat2 or any permission/configuration error selects the public relay.
        let flags = OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
        let dir = flags | OFlags::DIRECTORY | OFlags::RDONLY;
        let root = openat2(CWD, runtime, dir, Mode::empty(), ResolveFlags::NO_SYMLINKS).ok()?;
        let private = |s: &rustix::fs::Stat, mode| s.st_uid == uid && s.st_mode & 0o7777 == mode;
        if !private(&fstat(&root).ok()?, 0o700) {
            return None;
        }
        let gateway = openat(&root, "bytebite-gateway", dir, Mode::empty()).ok()?;
        if !private(&fstat(&gateway).ok()?, 0o700) {
            return None;
        }
        let socket = statat(&gateway, "entry.sock", AtFlags::SYMLINK_NOFOLLOW).ok()?;
        if !private(&socket, 0o600) || FileType::from_raw_mode(socket.st_mode) != FileType::Socket {
            return None;
        }
        let file = openat(
            &gateway,
            "route.json",
            flags | OFlags::RDONLY,
            Mode::empty(),
        )
        .ok()?;
        let stat = fstat(&file).ok()?;
        if !private(&stat, 0o600)
            || FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile
            || !(1..=1024).contains(&stat.st_size)
        {
            return None;
        }
        let mut data = Vec::new();
        File::from(file).take(1025).read_to_end(&mut data).ok()?;
        if data.len() > 1024 {
            return None;
        }
        let route: Registration = serde_json::from_slice(&data).ok()?;
        if route.origin != origin || route.port < 1024 || !valid_id(&route.capability) {
            return None;
        }
        format!(
            "http://127.0.0.1:{}/{}/r/{account}/",
            route.port, route.capability
        )
        .parse()
        .ok()
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::{
            fs::{PermissionsExt, symlink},
            net::UnixListener,
        },
    };

    #[test]
    fn only_private_matching_registrations_are_eligible() {
        let temp = tempfile::tempdir().unwrap();
        let runtime = temp.path().canonicalize().unwrap();
        let gateway = runtime.join("bytebite-gateway");
        let file = gateway.join("route.json");
        let socket = gateway.join("entry.sock");
        fs::create_dir(&gateway).unwrap();
        let _listener = UnixListener::bind(&socket).unwrap();
        let origin = "https://gateway.example.org";
        let account = "a".repeat(64);
        let capability = "f".repeat(64);
        let uid = rustix::process::geteuid().as_raw();
        let valid = serde_json::json!({"origin": origin, "port": 12345, "capability":capability});
        fs::write(&file, valid.to_string()).unwrap();
        let paths = [
            (&runtime, 0o700),
            (&gateway, 0o700),
            (&socket, 0o600),
            (&file, 0o600),
        ];
        for (path, mode) in paths {
            fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
        }
        let read = || linux::read(&runtime, origin, &account, uid);
        assert_eq!(
            read().unwrap().as_str(),
            format!("http://127.0.0.1:12345/{capability}/r/{account}/")
        );
        assert!(linux::read(&runtime, origin, &account, uid.wrapping_add(1)).is_none());
        assert!(linux::read(&runtime, "https://other.example.org", &account, uid).is_none());
        assert!(linux::read(&runtime, origin, "bad", uid).is_none());
        for (path, mode) in paths {
            fs::set_permissions(path, fs::Permissions::from_mode(mode | 0o040)).unwrap();
            assert!(read().is_none());
            fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
        }
        for (key, value) in [
            ("port", serde_json::json!(0)),
            ("port", serde_json::json!(80)),
            ("capability", serde_json::json!("A".repeat(64))),
            ("other", serde_json::json!(true)),
        ] {
            let mut bad = valid.clone();
            bad[key] = value;
            fs::write(&file, bad.to_string()).unwrap();
            assert!(read().is_none());
        }
        fs::write(&file, format!("{valid}{}", " ".repeat(1024))).unwrap();
        assert!(read().is_none());
        fs::write(&file, valid.to_string()).unwrap();
        for path in [&file, &socket, &gateway] {
            let backup = path.with_extension("original");
            fs::rename(path, &backup).unwrap();
            symlink(&backup, path).unwrap();
            assert!(read().is_none());
            fs::remove_file(path).unwrap();
            fs::rename(&backup, path).unwrap();
        }
    }

    #[test]
    fn rotate_on_new_route_or_sustained_loss_without_flapping() {
        let mut monitor = Monitor::default();
        let old = Some("http://127.0.0.1:12345/".parse().unwrap());
        let new = Some("http://127.0.0.1:23456/".parse().unwrap());
        assert!(monitor.rebind(&None, &old, false, true));
        assert!(monitor.rebind(&old, &new, true, true));
        assert_eq!(monitor.wait(true), Duration::from_secs(2));
        assert_eq!(monitor.wait(false), Duration::from_secs(15));
        assert!(!monitor.rebind(&old, &None, true, false));
        assert_eq!(monitor.wait(false), Duration::from_secs(2));
        assert!(!monitor.rebind(&old, &old, true, true));
        assert!(!monitor.rebind(&old, &None, true, true));
        assert!(monitor.rebind(&old, &None, true, true));
        assert!(!monitor.rebind(&old, &old, true, false));
        assert!(!monitor.rebind(&old, &old, true, false));
        assert!(monitor.rebind(&old, &old, true, false));
        assert!(!monitor.rebind(&old, &old, false, true));
    }
}
