//! Install only bytes verified by the updater after idle shutdown.
//! A user install owns one dedicated tree. System installs stay under APT.
use rustix::fs::{CWD, RenameFlags, renameat_with};
use std::{
    fs, io,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub(super) enum Destination {
    System,
    User(PathBuf),
}

const HOST: &str = "usr/bin/bytebite-code";
const LAUNCHER: &str = "usr/bin/bytebite-code-launcher";
const MARKER: &str = ".bytebite-managed";

pub(super) fn destination() -> io::Result<Destination> {
    let binary = std::env::current_exe()?;
    if binary == Path::new("/usr/bin/bytebite-code") {
        if Path::new("/usr/bin/pkexec").is_file() && Path::new("/usr/bin/apt-get").is_file() {
            return Ok(Destination::System);
        }
        return Err(io::Error::other("System updater unavailable"));
    }
    let root = std::env::home_dir()
        .ok_or_else(|| io::Error::other("No home directory"))?
        .join(".local/lib")
        .canonicalize()?
        .join("bytebite-code");
    if binary == root.join(HOST)
        && root.symlink_metadata()?.is_dir()
        && root.join(MARKER).symlink_metadata()?.is_file()
    {
        return Ok(Destination::User(root));
    }
    Err(io::Error::other("Unknown Linux installation"))
}

fn run(command: &mut Command) -> io::Result<()> {
    if command.status()?.success() {
        Ok(())
    } else {
        Err(io::Error::other("Debian package installation failed"))
    }
}

// APT checks dependencies before unpacking and rejects downgrades with -y.
// No command or path comes from the release, the renderer or the calling user.
const SYSTEM_INSTALL: &str = r#"
    umask 077
    dir=$(/usr/bin/mktemp -d /var/tmp/bytebite-update.XXXXXXXX)
    trap '/usr/bin/rm -f -- "$dir/update.deb"; /usr/bin/rmdir -- "$dir"' EXIT
    /usr/bin/cat > "$dir/update.deb"
    umask 022
    /usr/bin/apt-get install -y --no-remove --no-install-recommends "$dir/update.deb" </dev/null
"#;

pub(super) fn install(destination: Destination, bytes: &[u8], version: &str) -> io::Result<()> {
    let stage = match &destination {
        Destination::User(root) => tempfile::tempdir_in(root.parent().unwrap())?,
        Destination::System => tempfile::tempdir()?,
    };
    let deb = stage.path().join("update.deb");
    fs::write(&deb, bytes)?;
    for (field, expected) in [
        ("Package", "bytebite-code"),
        ("Architecture", "amd64"),
        ("Version", &version.replace('-', "~")),
    ] {
        let result = Command::new("/usr/bin/dpkg-deb")
            .arg("--field")
            .arg(&deb)
            .arg(field)
            .output()?;
        if !result.status.success() || result.stdout != format!("{expected}\n").as_bytes() {
            return Err(io::Error::other("Unexpected Debian package metadata"));
        }
    }
    let Destination::User(root) = destination else {
        // Never give root a user-writable package path. Pipe the authenticated
        // bytes directly into a private root-owned directory after approval.
        // Disable terminal authentication because stdin carries the payload.
        let mut child = Command::new("/usr/bin/pkexec")
            .args([
                "--disable-internal-agent",
                "/bin/sh",
                "-eu",
                "-c",
                SYSTEM_INSTALL,
            ])
            .stdin(Stdio::piped())
            .spawn()?;
        let write = child.stdin.take().unwrap().write_all(bytes);
        let status = child.wait()?;
        write?;
        return if status.success() {
            Ok(())
        } else {
            Err(io::Error::other("System update failed"))
        };
    };
    let next = stage.path().join("next");
    run(Command::new("/usr/bin/dpkg-deb")
        .arg("--extract")
        .arg(deb)
        .arg(&next))?;
    for name in [HOST, LAUNCHER] {
        let metadata = next.join(name).symlink_metadata()?;
        if !metadata.is_file() || metadata.permissions().mode() & 0o111 == 0 {
            return Err(io::Error::other("Missing executable"));
        }
    }
    fs::write(next.join(MARKER), b"")?;
    // Both executables change in a single rename. On failure the old tree
    // remains at its original path. No user data lives in this directory.
    renameat_with(CWD, &next, CWD, root, RenameFlags::EXCHANGE)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_upgrade_rejects_incomplete_or_wrong_versions_then_switches_both_binaries() {
        if !Path::new("/usr/bin/dpkg-deb").exists() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("old");
        let package = dir.path().join("package");
        let deb = dir.path().join("app.deb");
        for root in [&old, &package] {
            fs::create_dir_all(root.join("usr/bin")).unwrap();
        }
        fs::create_dir(package.join("DEBIAN")).unwrap();
        fs::write(package.join("DEBIAN/control"), "Package: bytebite-code\nVersion: 1.0.0~beta.1\nArchitecture: amd64\nMaintainer: Test <test@example.org>\nDescription: Test\n").unwrap();
        let build = || {
            run(Command::new("/usr/bin/dpkg-deb")
                .arg("--build")
                .arg(&package)
                .arg(&deb))
            .unwrap();
            fs::read(&deb).unwrap()
        };
        let upgrade =
            |bytes: &[u8], version| install(Destination::User(old.clone()), bytes, version);
        let version = "1.0.0-beta.1";
        for name in [HOST, LAUNCHER] {
            fs::write(old.join(name), b"old").unwrap();
            fs::write(package.join(name), name).unwrap();
            fs::set_permissions(package.join(name), fs::Permissions::from_mode(0o755)).unwrap();
            if name == HOST {
                assert!(upgrade(&build(), version).is_err());
                assert_eq!(fs::read(old.join(HOST)).unwrap(), b"old");
            }
        }
        let bytes = build();
        assert!(upgrade(&bytes, "1.0.0").is_err());
        assert_eq!(fs::read(old.join(LAUNCHER)).unwrap(), b"old");
        upgrade(&bytes, version).unwrap();
        assert!(old.join(MARKER).is_file());
        for name in [HOST, LAUNCHER] {
            assert_eq!(fs::read_to_string(old.join(name)).unwrap(), name);
        }
    }
}
