//! Host-bound application preferences. No independent profile discovery or
//! provider calls. The local engine owns the saved values and diagnostics.
mod archive;
pub use archive::Stamp as ArchiveStamp;
pub use archive::archived_label;
mod releases;
mod retention;
mod saves;
pub(super) use saves::{Choice, Unattended};
mod titles;
mod usage;

use super::{
    controls::{actions, button, column},
    *,
};
use bytebite_code_contracts::{CommandReceipt, LocalErrorLogSnapshot};
use bytebite_code_engine::{Engine, ErrorLog};

pub(super) struct GeneralState {
    engine: Engine,
    usage: usage::Usage,
    imported_channel: Option<crate::app_updates::Channel>,
    errors: Option<ErrorLog>,
    generation: u64,
    log: Log,
    log_opener: FocusHandle,
    log_reader: FocusHandle,
    log_scroll: ScrollHandle,
    opening_folder: bool,
    archive: archive::Archive,
    retention: Option<retention::Proposal>,
    pending: Vec<(String, Change)>,
    saves: saves::Saves,
}

#[derive(Default)]
enum Log {
    #[default]
    Closed,
    Loading,
    Read(Result<LocalErrorLogSnapshot, String>),
}

enum Change {
    Setting(String, Option<Value>),
    // Only a list action owns a row error. The conversation and Undo
    // handle their own receipts but all four controls share pending state.
    Restore(String, Option<archive::Stamp>),
}

impl GeneralState {
    pub(super) fn new(host: &crate::host::Host, cx: &App) -> Self {
        Self {
            engine: host.engine.clone(),
            usage: Default::default(),
            imported_channel: host.imported_channel,
            errors: host.errors.clone(),
            generation: 0,
            log: Log::Closed,
            log_opener: cx.focus_handle().tab_stop(true),
            log_reader: cx.focus_handle().tab_stop(true),
            log_scroll: ScrollHandle::new(),
            opening_folder: false,
            archive: Default::default(),
            retention: None,
            pending: Vec::new(),
            saves: Default::default(),
        }
    }

    pub(super) fn dismiss(&mut self) {
        self.generation += 1;
        self.log = Log::Closed;
        self.opening_folder = false;
        self.archive.leave_settings();
        self.usage.leave();
        self.retention = None;
    }

    pub(super) fn forget(&mut self, token: &str) {
        self.pending.retain(|(id, _)| id != token);
    }

    pub(super) fn saving_settings(&self) -> bool {
        self.pending
            .iter()
            .any(|(_, change)| matches!(change, Change::Setting(..)))
    }

    fn saving(&self, key: &str) -> bool {
        self.pending
            .iter()
            .any(|(_, action)| matches!(action,Change::Setting(name, _) if name == key))
    }
}

fn read_errors(errors: Option<&ErrorLog>) -> Result<LocalErrorLogSnapshot, String> {
    errors.ok_or("The local error log is unavailable.")?.read()
}

impl Preferences {
    /// Merge consecutive field edits even if the engine event for the first
    /// edit hasn't reached the settings snapshot yet. Rendering stays controlled.
    pub(super) fn editing_value(&self, key: &str) -> &Value {
        if key == crate::activity::SIDEBAR_SETTING_KEY {
            return self.value(key);
        }
        self.general_state
            .pending
            .iter()
            .rev()
            .find_map(|(_, change)| match change {
                Change::Setting(name, Some(value)) if name == key => Some(value),
                _ => None,
            })
            .unwrap_or_else(|| self.value(key))
    }

    pub(super) fn dismiss_general(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let state = &mut self.general_state;
        if state.retention.take().is_some() || state.archive.cancel_restore() {
            return true;
        }
        if !matches!(state.log, Log::Closed) {
            state.generation += 1;
            state.log = Log::Closed;
            state.opening_folder = false;
            state.log_opener.focus(window, cx);
            return true;
        }
        false
    }

    pub(super) fn track_change(&mut self, command: &Command) -> Option<String> {
        if !self.onboarding
            && !matches!(
                self.page,
                Page::Sessions
                    | Page::Transcript
                    | Page::General
                    | Page::Archive
                    | Page::Sidebar
                    | Page::Appearance
                    | Page::Scene
            )
        {
            return None;
        }
        let change = match command {
            Command::SaveSetting { setting, .. } => Change::Setting(
                setting.key.clone(),
                setting.value.is_object().then(|| setting.value.clone()),
            ),
            Command::ClearSetting { key, .. } => Change::Setting(key.clone(), None),
            Command::SetInactivityArchive { .. } => Change::Setting(
                bytebite_code_contracts::INACTIVITY_ARCHIVE_SETTING_KEY.into(),
                None,
            ),
            Command::RestoreSession { session_id, .. } => Change::Restore(
                session_id.clone(),
                Some(self.general_state.archive.stamp(session_id)?),
            ),
            _ => return None,
        };
        let token = command.id().to_owned();
        self.general_state.pending.push((token.clone(), change));
        Some(token)
    }

    pub fn general_receipt(
        &mut self,
        command_id: &str,
        result: &Result<CommandReceipt, String>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.preference_receipt(command_id, result, cx) {
            return true;
        }
        if self.profile_receipt(command_id, result, cx) {
            return true;
        }
        let Some(index) = self
            .general_state
            .pending
            .iter()
            .position(|(token, _)| token == command_id)
        else {
            return false;
        };
        let (_, action) = self.general_state.pending.remove(index);
        if matches!(action, Change::Restore(_, None)) {
            cx.notify();
            return false;
        }
        let restore = matches!(action, Change::Restore(..));
        if !self.visible && !(restore && self.archive_watched()) {
            return false;
        }
        let error = match result {
            Ok(r) if r.command_id == command_id && r.accepted => None,
            Ok(r) if r.command_id == command_id => Some(format!(
                "{} {}",
                r.error.as_deref().unwrap_or("The change was declined."),
                if restore {
                    "The session could not be restored."
                } else {
                    "Your last saved settings are still in use."
                }
            )),
            _ => Some(
                "Could not confirm the change. Check the saved value before trying again.".into(),
            ),
        };
        if let Change::Restore(session, Some(stamp)) = action
            && self.archive_watched()
        {
            let shown =
                self.general_state
                    .archive
                    .restore_result(&session, &stamp, error.as_deref());
            if !shown && error.is_some() {
                // A replaced or paged-out row cannot carry this refusal.
                // Let the desktop display it when only the tray is open.
                if !self.visible {
                    cx.notify();
                    return false;
                }
                self.notice = error;
            }
        } else if error.is_some() {
            self.notice = error;
        }
        cx.notify();
        true
    }

    pub(super) fn release_notes(&self, cx: &Context<Self>) -> Div {
        // Read the local release history without invoking any updater.
        let channel = "bytebite.appUpdateChannel";
        let saved = self.settings.settings.iter().find(|s| s.key == channel);
        let beta = saved.map_or_else(
            || self.general_state.imported_channel == Some(crate::app_updates::Channel::Beta),
            |s| s.value == "beta",
        );
        let channel_value = if beta { "beta" } else { "stable" };
        let card = self
            .card()
            .child(self.choices(
                "Update channel",
                "Beta includes early versions. Updates are disabled in this build.",
                channel_value,
                &[("stable", "Stable"), ("beta", "Beta")],
                cx,
                move |this, next, cx| this.save(channel, next.into(), cx),
            ))
            .child(self.row(
                "Release notes",
                &format!("Installed version {}", env!("CARGO_PKG_VERSION")),
                button("release-notes", "View changelog", cx, |this, window, cx| {
                    Self::open_release_notes(this.palette, window, cx);
                }),
            ));
        self.section("App updates", card)
    }

    fn read_log(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.general_state;
        if matches!(state.log, Log::Loading) {
            return;
        }
        state.log = Log::Loading;
        state.log_scroll.set_offset(point(px(0.), px(0.)));
        state.log_reader.focus(window, cx);
        let generation = state.generation;
        let errors = state.errors.clone();
        let read = tokio::task::spawn_blocking(move || read_errors(errors.as_ref()));
        cx.spawn(async move |this, cx| {
            let result = read
                .await
                .unwrap_or_else(|_| Err("Could not read the local error log.".into()));
            let _ = this.update(cx, |this, cx| {
                if this.general_state.generation == generation
                    && matches!(this.general_state.log, Log::Loading)
                {
                    this.general_state.log = Log::Read(result);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn open_logs(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.general_state;
        if state.opening_folder {
            return;
        }
        state.opening_folder = true;
        let generation = state.generation;
        let engine = state.engine.clone();
        let read = tokio::task::spawn_blocking(move || engine.provider_log_directory());
        cx.spawn(async move |this, cx| {
            let result = read.await;
            let _ =
                this.update(cx, |this, cx| {
                    if this.general_state.generation != generation {
                        return;
                    }
                    this.general_state.opening_folder = false;
                    match result {
                        Ok(Ok(path)) => cx.open_with_system(&path),
                        _ => this.notice = Some(
                            "Could not open the provider log folder. Check access and try again."
                                .into(),
                        ),
                    }
                    cx.notify();
                });
        })
        .detach();
        cx.notify();
    }

    #[cfg(feature = "driver")]
    pub fn log_evidence(&self, window: &Window) -> Value {
        let state = &self.general_state;
        json!({
            "open": !matches!(state.log, Log::Closed),
            "loaded": matches!(state.log, Log::Read(_)),
            "reading": state.log_reader.is_focused(window),
            "opener": state.log_opener.is_focused(window)
        })
    }

    pub(super) fn diagnostics(&self, cx: &Context<Self>) -> Div {
        let state = &self.general_state;
        let log = &state.log;
        let mut commands = actions();
        if !matches!(log, Log::Loading) {
            let label = match log {
                Log::Read(Err(_)) => "Retry reading log",
                Log::Read(Ok(_)) => "Refresh",
                _ => "Open log",
            };
            let open = button("open-error-log", label, cx, |this, window, cx| {
                this.read_log(window, cx)
            })
            .track_focus(&state.log_opener);
            #[cfg(feature = "driver")]
            let open = open.key_context("DriverOpenLog");
            commands = commands.child(open);
        }
        if !matches!(log, Log::Closed) {
            let close = button("close-error-log", "Close log", cx, |this, window, cx| {
                this.dismiss_general(window, cx);
                cx.notify();
            })
            .ghost();
            #[cfg(feature = "driver")]
            let close = close.key_context("DriverCloseLog");
            commands = commands.child(close);
        }
        let mut card = self.card().child(self.row(
            "Local error log",
            "Application errors stored on this computer.",
            commands,
        ));
        let accent = self.palette.accent;
        let reader = div()
            .id("local-error-log")
            .role(Role::Region)
            .aria_label("Local error log")
            .track_focus(&state.log_reader)
            .track_scroll(&state.log_scroll)
            .max_h(px(320.))
            .overflow_y_scroll()
            .mx_4()
            .mb_2()
            .p_3()
            .rounded_md()
            .focus_visible(move |style| style.border_1().border_color(accent))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let state = &this.general_state;
                if !state.log_reader.is_focused(window) || event.keystroke.modifiers.modified() {
                    return;
                }
                let scroll = &state.log_scroll;
                let next = crate::reading::scroll_target(
                    &event.keystroke.key,
                    scroll.offset(),
                    scroll.max_offset(),
                    scroll.bounds().size.height,
                );
                if next != scroll.offset() {
                    scroll.set_offset(next);
                    cx.stop_propagation();
                    cx.notify();
                }
            }));
        card = match log {
            Log::Closed => card,
            Log::Loading => card.child(reader.child(self.note("Reading log…"))),
            Log::Read(Err(message)) => card.child(reader.child(self.error(message.clone()))),
            Log::Read(Ok(snapshot)) => {
                let content = if !snapshot.content.is_empty() {
                    snapshot.content.clone()
                } else if snapshot.warning.is_some() {
                    "No readable errors.".into()
                } else {
                    "No errors recorded.".into()
                };
                card.child(self.note(snapshot.path.clone()).px_4().pb_2())
                    .when_some(snapshot.warning.clone(), |card, warning| {
                        card.child(self.note(warning).px_4().pb_2())
                    })
                    .child(reader.bg(self.palette.code).text_sm().child(content))
            }
        };
        self.section(
            "Diagnostics",
            card.child(
                self.row(
                    "Provider communication logs",
                    "Connection events and failures, without message content.",
                    button(
                        "show-provider-logs",
                        if state.opening_folder {
                            "Opening…"
                        } else {
                            "Open folder"
                        },
                        cx,
                        |this, _, cx| this.open_logs(cx),
                    )
                    .disabled(state.opening_folder),
                ),
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn diagnostic_reader_is_bound_to_the_supplied_profile_and_has_no_fallback() {
        let one = tempfile::tempdir().unwrap();
        let two = tempfile::tempdir().unwrap();
        let first = ErrorLog::start(one.path()).unwrap();
        let second = ErrorLog::start(two.path()).unwrap();
        first.record(bytebite_code_engine::LocalError::HostOperation);
        let snapshot = read_errors(Some(&first)).unwrap();
        assert!(snapshot.content.contains("[host.operation]"));
        assert!(std::path::Path::new(&snapshot.path).starts_with(one.path()));
        assert!(read_errors(Some(&second)).unwrap().content.is_empty());
        assert!(read_errors(None).is_err());
    }
}
