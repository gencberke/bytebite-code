//! The OS owns the setting. Never register a development build or change
//! the startup entry for the separately installed beta.
use super::*;
use auto_launch::{AutoLaunch, AutoLaunchBuilder, MacOSLaunchMode, WindowsEnableMode};
use std::path::{Path, PathBuf};

const NAME: &str = "ByteBite Code Native";
const LABEL: &str = "Open ByteBite Code at sign-in";

#[derive(Default)]
pub(super) struct Login {
    enabled: Option<bool>,
    busy: bool,
    failed: bool,
}

fn release_path(path: &Path) -> bool {
    path.is_absolute()
        && !path
            .ancestors()
            .any(|parent| parent.file_name().is_some_and(|name| name == "target"))
}

fn entry() -> Option<AutoLaunch> {
    if cfg!(any(debug_assertions, feature = "acceptance", test)) {
        return None;
    }
    let executable = std::env::current_exe().ok()?;
    let path = launch_path(executable)?;
    if !release_path(&path) {
        return None;
    }
    AutoLaunchBuilder::new()
        .set_app_name(NAME)
        .set_app_path(path.to_str()?)
        .set_macos_launch_mode(MacOSLaunchMode::LaunchAgent)
        .set_windows_enable_mode(WindowsEnableMode::CurrentUser)
        .build()
        .ok()
}

fn launch_path(executable: PathBuf) -> Option<PathBuf> {
    // An AppImage mount vanishes on exit. Only use APPIMAGE for a process
    // actually running in the matching mount.
    #[cfg(target_os = "linux")]
    if let Some(root) = std::env::var_os("APPDIR").map(PathBuf::from)
        && executable.starts_with(root)
    {
        return std::env::var_os("APPIMAGE")
            .map(PathBuf::from)
            .filter(|path| path.is_file());
    }
    Some(executable)
}

impl Preferences {
    pub(super) fn refresh_login(&mut self, cx: &mut Context<Self>) {
        if self.visible
            && !self.onboarding
            && self.page == Page::Remote
            && !self.login.busy
            && !cfg!(any(debug_assertions, feature = "acceptance", test))
        {
            self.read_login(None, cx);
        }
    }

    fn read_login(&mut self, change: Option<bool>, cx: &mut Context<Self>) {
        self.login.busy = true;
        cx.notify();
        let read = tokio::task::spawn_blocking(move || {
            let entry = entry()?;
            if let Some(enable) = change {
                // Use an absolute setting. The system may have changed since
                // this switch was last displayed.
                let _ = if enable {
                    entry.enable()
                } else {
                    entry.disable()
                };
            }
            entry.is_enabled().ok()
        });
        cx.spawn(async move |this, cx| {
            let enabled = read.await.ok().flatten();
            let _ = this.update(cx, |this, cx| {
                this.login.busy = false;
                this.login.enabled = enabled;
                this.login.failed = change.is_some() && enabled != change;
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn login_control(&self, mut card: Div, cx: &Context<Self>) -> Div {
        if let Some(enabled) = self.login.enabled {
            let switch = self
                .switch("launch-at-login", LABEL, enabled)
                .small()
                .disabled(self.login.busy || self.pairing_status().is_none())
                .on_change(cx.listener(move |this, next: &bool, _, cx| {
                    if !this.login.busy
                        && this.login.enabled == Some(enabled)
                        && *next != enabled
                        && this.account_visible()
                        && !this.onboarding
                        && this
                            .pairing_status()
                            .is_some_and(crate::remote::Status::signed_in)
                    {
                        this.read_login(Some(*next), cx);
                    }
                }));
            card = card.child(self.row(
                LABEL,
                "Other devices can only connect while it is open.",
                switch,
                cx,
            ));
        }
        if self.login.failed {
            card = card.child(self.error("Could not confirm the sign-in setting. Check system settings before trying again.", cx).px_4().pb_2());
        }
        card
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn isolated_runs_and_checkout_binaries_cannot_register_at_login() {
        assert!(entry().is_none());
        let root = std::env::current_dir().unwrap();
        assert!(!release_path(
            &root.join("target/release/bytebite-code-native")
        ));
        assert!(!release_path(Path::new("relative-app")));
        assert!(release_path(&root.join("ByteBite Code Native")));
    }
}
