//! Start the packaged sibling without passing a host display, session bus,
//! home directory, workspace mount, network namespace or inherited environment.
use std::{
    fs, io,
    os::unix::fs::MetadataExt,
    path::Path,
    process::{Child, Command, Stdio},
};

pub fn spawn(helper: &Path) -> io::Result<Child> {
    let file = fs::symlink_metadata(helper)?;
    if !file.is_file()
        || file.mode() & 0o022 != 0
        || file.uid() != fs::metadata(std::env::current_exe()?)?.uid()
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Untrusted page renderer",
        ));
    }
    let mut command = Command::new("/usr/bin/bwrap");
    command.env_clear().args([
        "--die-with-parent",
        "--new-session",
        "--unshare-user",
        "--unshare-pid",
        "--unshare-net",
        "--unshare-ipc",
        "--unshare-uts",
        "--cap-drop",
        "ALL",
        "--dir",
        "/sys/block",
        "--dir",
        "/sys/bus",
        "--dir",
        "/sys/class",
        "--dir",
        "/sys/dev",
        "--dir",
        "/sys/devices",
        "--setenv",
        "GTK_IM_MODULE",
        "gtk-im-context-simple",
        "--proc",
        "/proc",
        "--dev",
        "/dev",
        "--size",
        "67108864",
        "--tmpfs",
        "/dev/shm",
        "--size",
        "67108864",
        "--tmpfs",
        "/tmp",
        "--dir",
        "/tmp/home",
        "--perms",
        "1777",
        "--dir",
        "/tmp/.X11-unix",
        "--perms",
        "0700",
        "--dir",
        "/run/private",
        "--setenv",
        "HOME",
        "/tmp/home",
        "--setenv",
        "XDG_RUNTIME_DIR",
        "/run/private",
        "--setenv",
        "PATH",
        "/usr/bin",
        "--setenv",
        "LANG",
        "C.UTF-8",
        "--setenv",
        "GDK_BACKEND",
        "x11",
        "--setenv",
        "DISPLAY",
        ":9",
        "--setenv",
        "NO_AT_BRIDGE",
        "1",
        "--setenv",
        "GSETTINGS_BACKEND",
        "memory",
        "--setenv",
        "WEBKIT_DISABLE_DMABUF_RENDERER",
        "1",
        "--setenv",
        "LIBGL_ALWAYS_SOFTWARE",
        "1",
    ]);
    for path in [
        "/usr/lib",
        "/usr/lib64",
        "/usr/libexec",
        "/lib",
        "/lib64",
        "/etc/ld.so.cache",
        "/etc/fonts",
        "/usr/share/fonts",
        "/usr/share/fontconfig",
        "/usr/share/X11",
        // Arch links X11/xkb to this sibling. Xvfb needs the keymaps even
        // on a private display. Keep the rest of /usr/share out of the mount.
        "/usr/share/xkeyboard-config-2",
        "/usr/share/locale",
        "/usr/share/glib-2.0",
        "/usr/share/glvnd/egl_vendor.d",
        "/usr/share/drirc.d",
        "/usr/share/mime",
        "/usr/share/gtk-3.0",
        "/usr/share/icons",
        "/usr/share/themes",
        "/bin/sh",
        "/usr/bin/bwrap",
        "/usr/bin/xdg-dbus-proxy",
        "/usr/bin/xkbcomp",
    ] {
        command.args(["--ro-bind-try", path, path]);
    }
    command
        .args(["--ro-bind", "/usr/bin/Xvfb", "/usr/bin/Xvfb", "--ro-bind"])
        .arg(helper)
        .args(["/page", "--chdir", "/tmp", "--", "/page"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(if cfg!(test) {
            Stdio::inherit()
        } else {
            Stdio::null()
        })
        .spawn()
}
