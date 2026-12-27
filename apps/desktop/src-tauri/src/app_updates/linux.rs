//! Install only bytes verified by the updater after idle shutdown.
//! A user install owns one dedicated tree. System installs stay with their owning package manager.
use rustix::fs::{CWD, RenameFlags, renameat_with};
use std::{
    fs, io,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub(super) enum Destination {
    Debian,
    Arch,
    User(PathBuf),
}

impl Destination {
    pub(super) fn asset(&self) -> &'static str {
        match self {
            Self::Arch => "ByteBite-Code-linux-x64.pkg.tar.zst",
            Self::Debian | Self::User(_) => "ByteBite-Code-linux-x64.deb",
        }
    }
}

fn owns_binary(manager: &str, args: &[&str], expected: &[u8]) -> bool {
    Command::new(manager)
        .args(args)
        .arg("/usr/bin/bytebite-code")
        .output()
        .is_ok_and(|out| out.status.success() && out.stdout == expected)
}

const HOST: &str = "usr/bin/bytebite-code";
const LAUNCHER: &str = "usr/bin/bytebite-code-launcher";
const MARKER: &str = ".bytebite-managed";

pub(super) fn destination() -> io::Result<Destination> {
    let binary = std::env::current_exe()?;
    if binary == Path::new("/usr/bin/bytebite-code") {
        if Path::new("/usr/bin/pkexec").is_file() {
            if Path::new("/usr/bin/bsdtar").is_file()
                && Path::new("/usr/bin/vercmp").is_file()
                && owns_binary("/usr/bin/pacman", &["-Qoq", "--"], b"bytebite-code\n")
            {
                return Ok(Destination::Arch);
            }
            if Path::new("/usr/bin/apt-get").is_file()
                && owns_binary(
                    "/usr/bin/dpkg-query",
                    &["-S", "--"],
                    b"bytebite-code: /usr/bin/bytebite-code\n",
                )
            {
                return Ok(Destination::Debian);
            }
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
const DEBIAN_INSTALL: &str = r#"
    umask 077
    dir=$(/usr/bin/mktemp -d /var/tmp/bytebite-update.XXXXXXXX)
    trap '/usr/bin/rm -f -- "$dir/update.deb"; /usr/bin/rmdir -- "$dir"' EXIT
    /usr/bin/cat > "$dir/update.deb"
    umask 022
    /usr/bin/apt-get install -y --no-remove --no-install-recommends "$dir/update.deb" </dev/null
"#;

const ARCH_INSTALL: &str = include_str!("arch-install.sh");

fn verify_arch(metadata: &str, version: &str) -> io::Result<()> {
    let version = format!("{}-1", version.replace("-beta.", "beta"));
    for (field, expected) in [
        ("pkgname", "bytebite-code"),
        ("arch", "x86_64"),
        ("pkgver", version.as_str()),
    ] {
        let mut values = metadata.lines().filter_map(|line| {
            let (name, value) = line.split_once('=')?;
            (name.trim() == field).then(|| value.trim())
        });
        if values.next() != Some(expected) || values.next().is_some() {
            return Err(io::Error::other("Unexpected Arch package metadata"));
        }
    }
    Ok(())
}

fn install_system(command: &str, bytes: &[u8]) -> io::Result<()> {
    // Never give root a user-writable package path. Pipe the authenticated
    // bytes directly into a private root-owned directory after approval.
    // Disable terminal authentication because stdin carries the payload.
    let mut child = Command::new("/usr/bin/pkexec")
        .args(["--disable-internal-agent", "/bin/sh", "-eu", "-c", command])
        .stdin(Stdio::piped())
        .spawn()?;
    let write = child.stdin.take().unwrap().write_all(bytes);
    let status = child.wait()?;
    write?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other("System update failed"))
    }
}

pub(super) fn install(destination: Destination, bytes: &[u8], version: &str) -> io::Result<()> {
    let stage = match &destination {
        Destination::User(root) => tempfile::tempdir_in(root.parent().unwrap())?,
        Destination::Debian | Destination::Arch => tempfile::tempdir()?,
    };
    if matches!(destination, Destination::Arch) {
        let package = stage.path().join("update.pkg.tar.zst");
        fs::write(&package, bytes)?;
        let metadata = Command::new("/usr/bin/bsdtar")
            .arg("-xOf")
            .arg(package)
            .arg(".PKGINFO")
            .output()?;
        if !metadata.status.success() {
            return Err(io::Error::other("Unreadable Arch package"));
        }
        verify_arch(
            std::str::from_utf8(&metadata.stdout).map_err(io::Error::other)?,
            version,
        )?;
        return install_system(ARCH_INSTALL, bytes);
    }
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
        return install_system(DEBIAN_INSTALL, bytes);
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
    fn arch_accepts_only_the_matching_channel_version_and_single_package_identity() {
        let preview = "arch = x86_64\npkgname = bytebite-code\npkgver = 0.4.0beta12-1\n";
        verify_arch(preview, "0.4.0-beta.12").unwrap();
        assert!(verify_arch(preview, "0.4.0").is_err());
        let stable = preview.replace("beta12", "");
        verify_arch(&stable, "0.4.0").unwrap();
        for bad in [
            stable.replace("x86_64", "any"),
            stable.replace("bytebite-code", "other"),
            format!("{stable}pkgver = 0.3.0-1\n"),
            stable.replace("-1", "-2"),
        ] {
            assert!(verify_arch(&bad, "0.4.0").is_err());
        }
    }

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
