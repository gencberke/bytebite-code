//! Host-bound application preferences. No independent profile discovery or
//! provider calls. The local engine owns the saved values and diagnostics.
mod archive;
use bytebite_code_desktop_platform::folder_window;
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
use bytebite_code_native_client::{host::Diagnostics, workspace_access::LocalWorkspace};

pub(super) struct GeneralState {
    engine: LocalWorkspace,
    usage: usage::Usage,
    imported_channel: Option<crate::app_updates::Channel>,
    diagnostics: Diagnostics,
    generation: u64,
    log: Log,
    log_opener: FocusHandle,
    log_reader: FocusHandle,
    /// The log arrived and its text has not been focused yet.
    log_ready: bool,
    log_scroll: ScrollHandle,
    log_generation: u64,
    folder: Folder,
    restore_focus: Option<archive::RestoreFocus>,
    retention: Option<retention::Proposal>,
    periods: retention::Periods,
    pending_epoch: String,
    pending: Vec<(String, Change)>,
    saves: saves::Saves,
}

enum Folder {
    Idle,
    Opening,
    Failed,
}

#[derive(Default)]
enum Log {
    #[default]
    Closed,
    Loading,
    Read(Result<LocalErrorLogSnapshot, String>),
}

struct Change {
    key: String,
    value: Option<Value>,
    // An accepted object remains the base for edits until the stream catches up.
    through: Option<u32>,
}

impl GeneralState {
    pub(super) fn new(host: &crate::host::Host, cx: &App) -> Self {
        Self {
            engine: host.workspace.clone(),
            usage: Default::default(),
            imported_channel: host.imported_channel,
            diagnostics: host.diagnostics.clone(),
            generation: 0,
            log: Log::Closed,
            log_opener: cx.focus_handle().tab_stop(true),
            log_reader: cx.focus_handle().tab_stop(true),
            log_ready: false,
            log_scroll: ScrollHandle::new(),
            log_generation: 0,
            folder: Folder::Idle,
            restore_focus: None,
            retention: None,
            periods: Default::default(),
            pending_epoch: String::new(),
            pending: Vec::new(),
            saves: Default::default(),
        }
    }

    pub(super) fn log_open(&self) -> bool {
        !matches!(self.log, Log::Closed)
    }

    pub(super) fn dismiss(&mut self) {
        self.generation += 1;
        self.log = Log::Closed;
        self.log_generation += 1;
        self.folder = Folder::Idle;
        self.restore_focus = None;
        self.usage.leave();
        self.retention = None;
    }

    pub(super) fn forget(&mut self, token: &str) {
        self.pending.retain(|(id, _)| id != token);
    }

    pub(super) fn observe_changes(&mut self, model: &Model) -> bool {
        let sequence = model.snapshot.sequence.max(model.settings.sequence);
        let reset = self.pending_epoch != model.snapshot.epoch;
        if reset {
            self.pending_epoch.clone_from(&model.snapshot.epoch);
        }
        let before = self.pending.len();
        self.pending
            .retain(|(_, change)| !reset && change.through.is_none_or(|end| sequence < end));
        self.pending.len() != before
    }

    pub(super) fn saving_settings(&self) -> bool {
        !self.pending.is_empty()
    }

    fn saving(&self, key: &str) -> bool {
        self.pending.iter().any(|(_, action)| action.key == key)
    }
}

impl Preferences {
    /// Merge consecutive field edits even if the engine event for the first
    /// edit hasn't reached the settings snapshot yet. Rendering stays controlled.
    pub(super) fn editing_value(&self, key: &str) -> &Value {
        if key == crate::activity::SIDEBAR_SETTING_KEY {
            return self.value(key);
        }
        self.pending_value(key).unwrap_or_else(|| self.value(key))
    }

    pub(super) fn pending_value(&self, key: &str) -> Option<&Value> {
        self.general_state
            .pending
            .iter()
            .rev()
            .filter(|(_, change)| change.key == key)
            .find_map(|(_, change)| change.value.as_ref())
    }

    pub(super) fn dismiss_general(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let state = &mut self.general_state;
        if state.retention.take().is_some() {
            return true;
        }
        if !matches!(state.log, Log::Closed) {
            state.log_generation += 1;
            state.log = Log::Closed;
            state.log_opener.focus(window, cx);
            return true;
        }
        false
    }

    pub(super) fn track_change(&mut self, command: &Command) -> Option<String> {
        let (key, value) = match command {
            Command::SaveSetting { setting, .. }
                if setting.key != crate::connection::NOTIFICATION_SETTING_KEY =>
            {
                (
                    setting.key.clone(),
                    (self.onboarding || setting.value.is_object()).then(|| setting.value.clone()),
                )
            }
            Command::ClearSetting { key, .. } => (key.clone(), None),
            Command::SetInactivityArchive { .. } => (
                bytebite_code_contracts::INACTIVITY_ARCHIVE_SETTING_KEY.into(),
                None,
            ),
            _ => return None,
        };
        let token = command.id().to_owned();
        self.general_state.pending.push((
            token.clone(),
            Change {
                key,
                value,
                through: None,
            },
        ));
        Some(token)
    }

    pub fn receipt_observed(&self, sequence: u32) -> bool {
        self.provider_receipt_observed(sequence)
            || self
                .general_state
                .pending
                .iter()
                .any(|(_, change)| change.through.is_some_and(|end| sequence >= end))
    }

    pub(super) fn general_receipt(
        &mut self,
        command_id: &str,
        result: &Result<CommandReceipt, String>,
        waiting: Option<u32>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.preference_receipt(command_id, result, cx) {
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
        if let Some(end) = waiting
            && matches!(result, Ok(r) if r.command_id == command_id && r.accepted)
        {
            // Full setting writes share one FIFO. During a stream outage
            // keep only the newest accepted value per key, plus unacknowledged edits.
            let pending = &mut self.general_state.pending;
            let key = pending[index].1.key.clone();
            pending[index].1.through = Some(end);
            pending
                .retain(|(id, edit)| id == command_id || edit.key != key || edit.through.is_none());
            return true;
        }
        let (_, action) = self.general_state.pending.remove(index);
        self.settle_draft(cx);
        if matches!(
            action.key.as_str(),
            retention::OUTPUT | bytebite_code_contracts::ARCHIVE_RETENTION_SETTING_KEY
        ) {
            self.refresh_deletion_periods(cx);
        }
        if !self.visible {
            return false;
        }
        let error = match result {
            Ok(r) if r.command_id == command_id && r.accepted => None,
            Ok(r) if r.command_id == command_id => Some(format!(
                "{} Your last saved settings are still in use.",
                r.error.as_deref().unwrap_or("The change was declined."),
            )),
            _ => Some(
                "Could not confirm the change. Check the saved value before trying again.".into(),
            ),
        };
        if error.is_some() {
            self.notice = error;
        }
        cx.notify();
        true
    }

    pub fn saving_channel(&self) -> bool {
        self.general_state.saving(crate::app_updates::CHANNEL)
    }

    pub(super) fn release_notes(&self, cx: &Context<Self>) -> Div {
        // Read the local release history without invoking any updater.
        use crate::app_updates::{CHANNEL, Channel};
        let channel_value = Channel::saved(Some(self.value(CHANNEL)))
            .or(self.general_state.imported_channel)
            .unwrap_or(Channel::Stable)
            .key();
        let card = self
            .card(cx)
            .child(self.choices(
                "Update channel",
                "Beta includes early versions. Updates are disabled in this build.",
                channel_value,
                &[("stable", "Stable"), ("beta", "Beta")],
                cx,
                move |this, next, cx| this.save(CHANNEL, next.into(), cx),
            ))
            .child(self.row(
                "Release notes",
                &format!("Installed version {}", env!("CARGO_PKG_VERSION")),
                button("release-notes", "View changelog", cx, |_, window, cx| {
                    Self::open_release_notes(Palette::current(cx), window, cx);
                }),
                cx,
            ));
        self.section("App updates", card, cx)
    }

    fn read_log(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.general_state;
        if matches!(state.log, Log::Loading) {
            return;
        }
        state.log = Log::Loading;
        state.log_scroll.set_offset(point(px(0.), px(0.)));
        let generation = state.log_generation;
        let diagnostics = state.diagnostics.clone();
        let read = tokio::task::spawn_blocking(move || diagnostics.read());
        cx.spawn(async move |this, cx| {
            let result = read
                .await
                .unwrap_or_else(|_| Err("Could not read the local error log.".into()));
            let _ = this.update(cx, |this, cx| {
                if this.general_state.log_generation == generation
                    && matches!(this.general_state.log, Log::Loading)
                {
                    this.general_state.log_ready = result.is_ok();
                    this.general_state.log = Log::Read(result);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn open_logs(&mut self, cx: &mut Context<Self>) {
        if !self.visible || self.onboarding || self.page != Page::General {
            return;
        }
        let state = &mut self.general_state;
        if matches!(state.folder, Folder::Opening) {
            return;
        }
        state.folder = Folder::Opening;
        let generation = state.generation;
        let engine = state.engine.clone();
        let read = tokio::task::spawn_blocking(move || engine.provider_log_directory());
        cx.spawn(async move |this, cx| {
            let opened = match read.await {
                Ok(Ok(path)) => {
                    if !this
                        .update(cx, |this, _| this.general_state.generation == generation)
                        .unwrap_or(false)
                    {
                        return;
                    }
                    matches!(tokio::spawn(folder_window::open(path)).await, Ok(Ok(())))
                }
                _ => false,
            };
            let _ = this.update(cx, |this, cx| {
                if this.general_state.generation == generation {
                    this.general_state.folder = if opened { Folder::Idle } else { Folder::Failed };
                    cx.notify();
                }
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

    /// The text of the log, once when it arrives.
    pub(super) fn arrived_log(&mut self) -> Option<FocusHandle> {
        std::mem::take(&mut self.general_state.log_ready)
            .then(|| self.general_state.log_reader.clone())
    }

    /// The error log in its dialog.
    pub(super) fn log_body(&self, cx: &Context<Self>) -> Option<Div> {
        let p = Palette::current(cx);
        let state = &self.general_state;
        let path = match &state.log {
            Log::Closed => return None,
            Log::Read(Ok(snapshot)) => snapshot.path.clone(),
            _ => String::new(),
        };
        let body = column()
            .gap_4()
            .child(
                self.dialog_head("Local error log", "", cx)
                    .children((!path.is_empty()).then(|| {
                        self.note(path, cx)
                            .font_family(crate::scene::mono_font_family(cx))
                    })),
            );
        let focus = p.focus_ring();
        let reader = div()
            .id("local-error-log")
            .role(Role::Region)
            .aria_label("Error log contents")
            .track_focus(&state.log_reader)
            .track_scroll(&state.log_scroll)
            .max_h(px(320.))
            .overflow_y_scroll()
            .p_3()
            .rounded(px(12.))
            .bg(p.code)
            .font_family(crate::scene::mono_font_family(cx))
            .text_size(px((p.ui_size - 2.).max(10.)))
            .line_height(px(p.ui_size + 2.))
            .focus_visible(move |style| style.shadow(focus.clone()))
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
        Some(match &state.log {
            Log::Closed => return None,
            Log::Loading => body.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_color(p.muted)
                    .child(super::dialog::glyph("clock").size(px(16.)))
                    .child("Reading log…"),
            ),
            Log::Read(Err(message)) => body
                .child(div().text_color(p.danger).child(message.clone()))
                .child(
                    actions().child(
                        button("retry-error-log", "Retry reading log", cx, |this, _, cx| {
                            this.read_log(cx)
                        })
                        .outline(),
                    ),
                ),
            Log::Read(Ok(snapshot)) => {
                let content = if !snapshot.content.is_empty() {
                    snapshot.content.clone()
                } else if snapshot.warning.is_some() {
                    "No readable errors.".into()
                } else {
                    "No errors recorded.".into()
                };
                body.when_some(snapshot.warning.clone(), |body, warning| {
                    body.child(
                        div()
                            .flex()
                            .gap_2()
                            .text_color(p.warning)
                            .child(
                                super::dialog::glyph("exclamation-mark-circle")
                                    .size(px(14.))
                                    .flex_shrink_0(),
                            )
                            .child(warning),
                    )
                })
                .child(
                    div()
                        .relative()
                        .child(reader.child(content))
                        .vertical_scrollbar(&state.log_scroll),
                )
            }
        })
    }

    pub(super) fn diagnostics(&self, cx: &Context<Self>) -> Div {
        let state = &self.general_state;
        let open = button("open-error-log", "Open log", cx, |this, _, cx| {
            this.read_log(cx)
        })
        .track_focus(&state.log_opener);
        #[cfg(feature = "driver")]
        let open = open.key_context("DriverOpenLog");
        let card = self.card(cx).child(self.row(
            "Local error log",
            "Application errors stored on this computer.",
            open,
            cx,
        ));
        self.section(
            "Diagnostics",
            card.child(
                self.row_with_detail(
                    "Provider communication logs",
                    Some(
                        column()
                            .gap_1()
                            .child(self.note(
                                "Connection events and failures, without message content.",
                                cx,
                            ))
                            .when(matches!(state.folder, Folder::Failed), |detail| {
                                detail.child(
                                    self.error(
                                        "Could not open the folder. Check access and try again.",
                                        cx,
                                    )
                                    .id("provider-folder-error")
                                    .role(Role::Alert),
                                )
                            }),
                    ),
                    button(
                        "show-provider-logs",
                        match state.folder {
                            Folder::Idle => "Open folder",
                            Folder::Opening => "Opening…",
                            Folder::Failed => "Try again",
                        },
                        cx,
                        |this, _, cx| this.open_logs(cx),
                    )
                    .accessibility_label(if matches!(state.folder, Folder::Failed) {
                        "Try again to open provider communication logs"
                    } else {
                        "Open folder for provider communication logs"
                    })
                    .disabled(matches!(state.folder, Folder::Opening)),
                ),
            ),
            cx,
        )
    }
}
