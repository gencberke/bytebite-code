//! First run and Settings share one set of controlled inputs. LocalWorkspace events
//! provide the saved values, including after a refused write or a reconnect.
mod account;
mod appearance;
mod controls;
mod dialog;
mod general;
mod launch_at_login;
mod notifications;
mod onboarding;
mod pairing;
mod providers;
mod switch;
pub(crate) use switch::SettingsSwitch;
mod work;

use crate::archive::LocalArchive;
use crate::dispatch::{Purpose, StatusRequests};
use crate::submissions::Submissions;
use crate::{
    connection::Model,
    remote::Remote,
    scene::Scene,
    theme::{Palette, appearance_from_settings},
};
use bytebite_code_contracts::{
    AppearancePreferences, Command, ProviderCheck, ProviderProfile, ProviderUpdates,
    ProviderUsageLimits, RemovedProvider, Setting, SettingsSnapshot,
};
use gpui::{prelude::*, *};
use gpui_component::{
    Disableable, Selectable, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputState},
    scroll::ScrollableElement,
};
use serde_json::{Value, json};
use uuid::Uuid;

/// The driver measures real archive buttons without introducing a dependency
/// from Settings on the application's window or dispatch types.
#[cfg(feature = "driver")]
pub struct ArchiveProbe {
    pub open: fn(&App) -> Option<AnyElement>,
    pub restore: fn(&App) -> Option<AnyElement>,
}

#[cfg(feature = "driver")]
impl Global for ArchiveProbe {}

pub enum PreferencesEvent {
    ReviewRemoval(providers::RemovalRequest),
    SidebarSubmitted { token: String, value: Value },
    SigningOut,
    AppearancePreviewed,
    Close,
    OpenArchive(bytebite_code_native_client::workspace_access::LocalArchiveEntry),
    OpenPeer(crate::remote::Peer, String),
}

impl EventEmitter<PreferencesEvent> for Preferences {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    General,
    Appearance,
    Sidebar,
    Scene,
    Notifications,
    Remote,
    Sessions,
    Transcript,
    Archive,
    Providers,
    Usage,
}

impl Page {
    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Sidebar => "Sidebar",
            Self::Scene => "Scene",
            Self::Notifications => "Notifications",
            Self::Remote => "Remote access",
            Self::Sessions => "Sessions",
            Self::Transcript => "Transcript",
            Self::Archive => "Archive",
            Self::Providers => "Providers",
            Self::Usage => "Usage",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::General => "settings-slider",
            Self::Appearance => "color-theme",
            Self::Sidebar => "sidebar-floating-left",
            Self::Scene => "image-square",
            Self::Notifications => "bell",
            Self::Remote => "globe",
            Self::Sessions => "chats",
            Self::Transcript => "eye",
            Self::Archive => "archive",
            Self::Providers => "plugin",
            Self::Usage => "bar-chart",
        }
    }
}

const NAVIGATION: &[(&str, &[Page])] = &[
    (
        "App",
        &[
            Page::General,
            Page::Appearance,
            Page::Sidebar,
            Page::Scene,
            Page::Notifications,
            Page::Remote,
        ],
    ),
    ("Work", &[Page::Sessions, Page::Transcript, Page::Archive]),
    ("Agents", &[Page::Providers, Page::Usage]),
];

pub struct SharedViews {
    pub archive: Entity<LocalArchive>,
    pub status_requests: Entity<StatusRequests>,
    pub scene: Entity<Scene>,
}

pub struct Preferences {
    archive: Entity<LocalArchive>,
    panel_width: f32,
    look: appearance::Look,
    submissions: Entity<Submissions>,
    status_requests: Entity<StatusRequests>,
    scene: Entity<Scene>,
    focus: FocusHandle,
    step_focus: [FocusHandle; 4],
    epoch: String,
    settings: SettingsSnapshot,
    sidebar_choice: Option<Value>,
    appearance: AppearancePreferences,
    checks: Vec<ProviderCheck>,
    profiles: Vec<ProviderProfile>,
    removed: Vec<RemovedProvider>,
    updates: Option<ProviderUpdates>,
    usage: Vec<ProviderUsageLimits>,
    general_state: general::GeneralState,
    login: launch_at_login::Login,
    notification_state: notifications::State,
    account: account::Account,
    incoming: pairing::Incoming,
    profile_form: Option<providers::ProfileForm>,
    /// The provider whose models are open on the Providers page.
    models: Option<providers::models::ModelsPage>,
    dialog: dialog::Open,
    /// Counts the Sessions of an account while its form is open.
    model: WeakEntity<Model>,
    _typing: Option<Subscription>,
    /// The lines of this page that were opened, by their key.
    disclosed: std::collections::HashSet<String>,
    page: Page,
    step: onboarding::Step,
    visible: bool,
    onboarding: bool,
    setup_read_only: bool,
    setup_attempts: std::collections::HashMap<String, providers::SetupAttempt>,
    notice: Option<String>,
}

fn id() -> String {
    Uuid::new_v4().to_string()
}

impl Preferences {
    pub fn active_page(&self) -> Page {
        self.page
    }
    pub fn new(
        host: &crate::host::Host,
        remote: Remote,
        submissions: Entity<Submissions>,
        views: SharedViews,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let SharedViews {
            archive,
            status_requests,
            scene,
        } = views;
        cx.observe(&archive, |this, _, cx| {
            if this.visible && !this.onboarding && this.page == Page::Archive {
                cx.notify();
            }
        })
        .detach();
        cx.observe(&status_requests, |this, _, cx| {
            if this.visible && this.page == Page::Providers {
                cx.notify();
            }
        })
        .detach();
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.refresh_login(cx);
                this.enter_scene(cx);
            } else {
                this.finish_color_drag(cx);
            }
        })
        .detach();
        cx.subscribe(
            &scene,
            |this, _, _: &crate::scene::SceneCatalogChanged, cx| {
                if this.visible && this.page == Page::Scene {
                    this.look.invalidate_stills();
                    cx.notify();
                }
            },
        )
        .detach();
        Self {
            archive,
            panel_width: 1000.,
            look: Default::default(),
            general_state: general::GeneralState::new(host, cx),
            login: Default::default(),
            notification_state: Default::default(),
            submissions,
            status_requests,
            scene,
            focus: cx.focus_handle(),
            step_focus: std::array::from_fn(|_| cx.focus_handle()),

            sidebar_choice: None,
            epoch: String::new(),
            settings: SettingsSnapshot {
                sequence: 0,
                settings: Vec::new(),
            },
            appearance: AppearancePreferences::default(),
            checks: Vec::new(),
            profiles: Vec::new(),
            removed: Vec::new(),
            updates: None,
            usage: Vec::new(),
            incoming: pairing::Incoming::watch(remote.pairing_requests(), window, cx),
            account: account::Account::new(remote, window, cx),
            profile_form: None,
            models: None,
            dialog: None,
            model: WeakEntity::new_invalid(),
            _typing: None,
            disclosed: Default::default(),
            page: Page::General,
            step: onboarding::Step::Welcome,
            visible: false,
            onboarding: false,
            setup_read_only: false,
            setup_attempts: Default::default(),
            notice: None,
        }
    }

    pub fn sync(
        &mut self,
        source: &Entity<Model>,
        dark_changed: bool,
        onboarding: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.model = source.downgrade();
        let model = source.read(cx);
        let opening = !self.visible || self.onboarding != onboarding;
        let changed = self.settings != model.settings;

        self.visible = true;
        self.onboarding = onboarding;
        if changed {
            self.sync_saves(&model.settings);
            self.settings.clone_from(&model.settings);
            self.appearance = self
                .appearance_preview()
                .cloned()
                .unwrap_or_else(|| appearance_from_settings(&self.settings));
        }
        let snapshot = &model.snapshot;
        let reset = self.epoch != snapshot.epoch;
        if reset {
            self.epoch.clone_from(&snapshot.epoch);
        }
        self.sync_periods(reset, &model.settings);
        let read_only = onboarding && snapshot.storage.as_ref().is_some_and(|s| s.error.is_some());
        let mut redraw =
            opening || reset || changed || dark_changed || self.setup_read_only != read_only;
        redraw |= self.general_state.observe_changes(model);
        // Settling can change the color again, which the next sync shows.
        let drafted = self.look.take_drafted();
        redraw |= drafted;
        self.settle_draft(cx);
        let model = source.read(cx);
        let snapshot = &model.snapshot;
        self.setup_read_only = read_only;
        // Once a job starts, the engine takes over. Never attach an old
        // refusal to a replaced profile or to a later provider check.
        let attempts = self.setup_attempts.len();
        self.setup_attempts.retain(|instance, attempt| {
            if reset
                || self
                    .profiles
                    .iter()
                    .find(|p| &p.provider_instance == instance)
                    != snapshot
                        .provider_profiles
                        .iter()
                        .find(|p| &p.provider_instance == instance)
            {
                return false;
            }
            let Some(current) = snapshot
                .provider_checks
                .iter()
                .find(|c| &c.provider_instance == instance)
            else {
                return false;
            };
            match attempt {
                providers::SetupAttempt::Pending(_, through) => {
                    through.is_none_or(|n| snapshot.sequence < n)
                        && !current.sign_in.as_ref().is_some_and(|s| s.running)
                        && !current.install.as_ref().is_some_and(|i| i.running)
                }
                providers::SetupAttempt::Refused(_) => self.checks.contains(current),
            }
        });
        redraw |= self.setup_attempts.len() != attempts;
        if self.checks != snapshot.provider_checks {
            self.checks.clone_from(&snapshot.provider_checks);
            let checks = &self.checks;
            self.models = self
                .models
                .take()
                .filter(|page| checks.iter().any(|check| page.is_for(check)));
            redraw = true;
        }
        if self.profiles != snapshot.provider_profiles || self.removed != snapshot.removed_providers
        {
            // Refresh invalidates an unsubmitted confirmation. A change event
            // may precede its receipt, so keep ownership of in-flight writes.
            if !matches!(
                self.profile_form,
                Some(
                    providers::ProfileForm::Configure { .. }
                        | providers::ProfileForm::Restoring { .. }
                        | providers::ProfileForm::Setup(_)
                        | providers::ProfileForm::Remove {
                            saving: Some(_),
                            ..
                        }
                )
            ) {
                self.profile_form = None;
            }
            self.profiles.clone_from(&snapshot.provider_profiles);
            self.removed.clone_from(&snapshot.removed_providers);
            redraw = true;
        }
        redraw |= self.sync_setup(snapshot.sequence, reset, cx);
        self.recheck_removal(source, cx);
        let snapshot = &source.read(cx).snapshot;
        if self.updates.as_ref() != Some(&snapshot.provider_updates) {
            self.updates = Some(snapshot.provider_updates.clone());
            redraw = true;
        }
        if self.usage != snapshot.usage_limits {
            self.usage.clone_from(&snapshot.usage_limits);
            redraw = true;
        }
        if opening {
            self.enter_scene(cx);
            if onboarding {
                window.focus(&self.step_focus[self.step as usize], cx);
            } else {
                window.focus(&self.focus, cx);
            }
            self.account.register = onboarding;
            self.refresh_account_if_visible(cx);
            self.refresh_login(cx);
            self.refresh_notifications(cx);
        }
        if opening || changed || dark_changed || drafted {
            self.configure_scene(cx);
        }
        self.sync_archive(cx);
        redraw |= self.choices_moved(cx);
        if redraw {
            self.sync_limits(source.read(cx));
            cx.notify();
        }
    }

    fn configure_scene(&self, cx: &mut Context<Self>) {
        let preview = !self.onboarding && self.page == Page::Scene;
        let visible = self.onboarding
            || self.page == Page::Appearance
            || (preview && (!self.look.session || self.appearance.scene_in_sessions));
        self.scene.update(cx, |scene, cx| {
            scene.configure(
                &self.shown_settings(),
                Palette::current(cx).dark,
                visible,
                cx,
            );
            if preview && visible {
                scene.set_preview(
                    self.look.session,
                    crate::theme::conversation_column(self.appearance.conversation_width),
                    cx,
                );
            }
        });
    }

    pub fn can_close(&self) -> bool {
        !self.account.locked()
            && !self
                .profile_form
                .as_ref()
                .is_some_and(providers::ProfileForm::saving)
    }

    pub fn hide(&mut self, cx: &mut Context<Self>) {
        if !self.visible {
            return;
        }
        self.finish_color_drag(cx);
        self.leave_notifications(cx);
        self.visible = false;
        self.sync_archive(cx);
        self.account.pause();
        self.general_state.dismiss();
        // Nothing here follows the saves of a closed page.
        if self.look.leave().is_some() {
            cx.emit(PreferencesEvent::AppearancePreviewed);
        }
        self.profile_form = None;
        self.models = None;
        self.notice = None;
        cx.notify();
    }

    pub fn open_remote(&mut self, cx: &mut Context<Self>) {
        self.select(Page::Remote, cx);
    }

    pub fn open_providers(&mut self, cx: &mut Context<Self>) {
        self.select(Page::Providers, cx);
    }

    pub fn select(&mut self, page: Page, cx: &mut Context<Self>) {
        if !self.can_close() || self.page == page {
            return;
        }
        self.finish_color_drag(cx);
        self.leave_notifications(cx);
        self.account.pause();
        self.general_state.dismiss();
        // A color that is being saved stays on show.
        self.look.draft = self.look.leave();
        self.profile_form = None;
        self.models = None;
        self.notice = None;
        self.page = page;
        self.disclosed.clear();
        if self.visible {
            self.enter_scene(cx);
            self.configure_scene(cx);
            self.refresh_account_if_visible(cx);
            self.refresh_login(cx);
            self.refresh_notifications(cx);
            self.sync_archive(cx);
        }
        cx.notify();
    }

    pub fn show_archive_error(&mut self, error: String, cx: &mut Context<Self>) {
        self.notice = Some(error);
        cx.notify();
    }

    pub fn receipt(
        &mut self,
        token: &str,
        result: &Result<bytebite_code_contracts::CommandReceipt, String>,
        waiting: Option<u32>,
        settings_sequence: u32,
        cx: &mut Context<Self>,
    ) -> bool {
        // A reconnect can read settings after the Session snapshot.
        let settings_wait = waiting.filter(|n| *n > settings_sequence);
        self.notification_receipt(token, result, settings_wait, cx)
            || self.setup_receipt(token, result, waiting, cx)
            || self.profile_receipt(token, result, waiting, cx)
            || self.general_receipt(token, result, settings_wait, cx)
    }

    fn send(&mut self, command: Command, cx: &mut Context<Self>) {
        self.send_to(command, None, cx);
    }

    fn send_to(
        &mut self,
        command: Command,
        target: Option<bytebite_code_native_client::workspace_access::LocalTarget>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.onboarding && self.setup_read_only {
            return false;
        }
        let tracked = self.track_change(&command);
        let sidebar = match &command {
            Command::SaveSetting {
                command_id,
                setting,
            } if setting.key == crate::activity::SIDEBAR_SETTING_KEY => {
                Some(PreferencesEvent::SidebarSubmitted {
                    token: command_id.clone(),
                    value: setting.value.clone(),
                })
            }
            _ => None,
        };
        let purpose = if sidebar.is_some() {
            Purpose::SidebarSetting { preferences: true }
        } else {
            Purpose::Preferences
        };
        let submitted = self.submissions.read(cx).local(purpose, command, target);
        self.notice = if submitted {
            if let Some(event) = sidebar {
                cx.emit(event);
            }
            None
        } else {
            if let Some(token) = tracked {
                self.general_state.forget(&token);
            }
            Some("The application is busy. Your change was not sent. Try again.".into())
        };
        cx.notify();
        submitted
    }

    fn save(&mut self, key: &'static str, value: Value, cx: &mut Context<Self>) {
        self.send(
            Command::SaveSetting {
                command_id: id(),
                setting: Setting {
                    key: key.into(),
                    value,
                },
            },
            cx,
        );
    }

    pub fn pending_sidebar(&mut self, value: Option<&Value>, cx: &mut Context<Self>) {
        self.sidebar_choice = value.cloned();
        if self.visible {
            cx.notify();
        }
    }

    fn value(&self, key: &str) -> &Value {
        if key == crate::activity::SIDEBAR_SETTING_KEY
            && let Some(choice) = &self.sidebar_choice
        {
            return choice;
        }
        self.settings
            .settings
            .iter()
            .find(|item| item.key == key)
            .map(|item| &item.value)
            .unwrap_or(&Value::Null)
    }

    fn navigation(&self, cx: &Context<Self>) -> AnyElement {
        let p = Palette::current(cx);
        let mut nav = div()
            .id("preferences-navigation")
            .flex()
            .flex_col()
            .w(px(208.))
            .flex_shrink_0()
            .h_full()
            .px_2()
            .pt_8()
            .pb_12()
            .gap_4();
        for &(group, pages) in NAVIGATION {
            let mut section = div().flex().flex_col().flex_shrink_0().gap_0p5().child(
                self.note(group, cx)
                    .text_color(p.sidebar_secondary)
                    .px_2()
                    .pb_1()
                    .font_weight(FontWeight::MEDIUM),
            );
            for &page in pages {
                let button = Button::new(page.label());
                #[cfg(feature = "driver")]
                let button = button.when(page == Page::Sessions, |b| {
                    b.key_context("DriverSessionsPage")
                });
                section = section.child(
                    button
                        .ghost()
                        .small()
                        .w_full()
                        .h(px(32.))
                        .px_2()
                        .rounded(px(8.))
                        .accessibility_label(page.label())
                        .selected(self.page == page)
                        .when(self.page == page, |button| button.bg(p.selected))
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .items_center()
                                .gap_2()
                                .font_weight(FontWeight::NORMAL)
                                .text_size(px(p.ui_size))
                                .line_height(px(p.ui_size + 6.))
                                .text_color(p.foreground)
                                .child(
                                    dialog::glyph(page.icon())
                                        .size(px(16.))
                                        .text_color(p.sidebar_secondary),
                                )
                                .child(page.label()),
                        )
                        .disabled(!self.can_close())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            window.focus(&this.focus, cx);
                            this.select(page, cx);
                        })),
                );
            }
            nav = nav.child(section);
        }
        nav.overflow_y_scrollbar().into_any_element()
    }

    fn settings_page(&self, cx: &Context<Self>) -> Div {
        let content = match self.page {
            Page::General => self.general(cx),
            Page::Appearance => self.appearance_page(cx),
            Page::Sidebar => self.sidebar(cx),
            Page::Scene => self.scene_page(cx),
            Page::Notifications => self.notifications(cx),
            Page::Remote => self.remote_page(cx),
            Page::Sessions => self.sessions(cx),
            Page::Transcript => self.transcript(cx),
            Page::Archive => self.archive(cx),
            Page::Providers => self.providers(cx),
            Page::Usage => self.usage_page(cx),
        };
        let compact = self.panel_width < 672.;
        let padding = if self.panel_width < 896. { 16. } else { 24. };
        let heading = if compact {
            let options = NAVIGATION
                .iter()
                .flat_map(|(_, pages)| pages.iter())
                .map(|&p| (p, p.label().to_string(), true))
                .collect();
            self.select_control(
                "Settings page",
                224.,
                self.page,
                options,
                cx,
                |this, page, cx| this.select(page, cx),
            )
        } else {
            self.heading(self.page.label(), cx).into_any_element()
        };
        let notice = self
            .notice
            .clone()
            .filter(|_| !self.in_dialog())
            .or_else(|| self.notification_refusal(cx));
        let status = matches!(
            self.page,
            Page::General | Page::Appearance | Page::Scene | Page::Sessions | Page::Transcript
        );
        let width = self.panel_width;
        let weak = cx.weak_entity();
        let appearance = self.page == Page::Appearance;
        let scroll_handle = self.look.scroll.clone();
        let pinned = appearance && self.look.pinned;
        let heading_height = if compact {
            28.
        } else {
            Palette::current(cx).ui_size + 14.
        };
        let measure = canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                let next = f32::from(bounds.size.width);
                // Match Appearance's tall-screen sticky picture. Observe the actual
                // offset so keyboard- and focus-driven scrolls pin it as well.
                let pin = appearance
                    && window.viewport_size().height >= px(720.)
                    && scroll_handle.offset().y <= -px(32. + heading_height + 24.);
                if next > 0. && ((next - width).abs() > 0.5 || pin != pinned) {
                    window.defer(cx, move |_, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.panel_width = next;
                            if this.page == Page::Appearance && appearance {
                                this.look.pinned = pin;
                            }
                            cx.notify();
                        });
                    });
                }
            },
        )
        .absolute()
        .inset_0()
        .size_full();
        let scroll = div()
            .id(("preferences-page", self.page as usize))
            .flex_1()
            .min_h_0()
            .min_w_0()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .mx_auto()
                    .w_full()
                    .max_w(px(784.))
                    .px(px(padding))
                    .pt_8()
                    .pb_12()
                    .gap_6()
                    .child(heading)
                    .child(content),
            );
        let scroll = if let Some(models) = self.models.as_ref().filter(|_| !self.onboarding) {
            div()
                .relative()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(scroll.overflow_y_scroll().track_scroll(&models.scroll))
                .vertical_scrollbar(&models.scroll)
                .into_any_element()
        } else if appearance {
            div()
                .relative()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(scroll.overflow_y_scroll().track_scroll(&self.look.scroll))
                .vertical_scrollbar(&self.look.scroll)
                .into_any_element()
        } else {
            // Each page keeps its own place.
            scroll
                .overflow_y_scrollbar()
                .id(("preferences-page", self.page as usize))
                .into_any_element()
        };
        let pane = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .relative()
            .child(scroll)
            .when(pinned, |pane| {
                pane.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .w_full()
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .w(px(self.content_width() + 16.))
                                .px_2()
                                .bg(Palette::current(cx).panel)
                                .block_mouse_except_scroll()
                                .child(self.app_picture(cx)),
                        ),
                )
            })
            .when(
                notice.is_some()
                    || self.transcript_error().is_some()
                    || self.unattended_error()
                    || self.choice_error(),
                |pane| {
                    pane.child(
                        div()
                            .id("settings-feedback")
                            .flex_shrink_0()
                            .max_h(px(160.))
                            .overflow_y_scrollbar()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_shrink_0()
                                    .when_some(notice.clone(), |pane, message| {
                                        pane.child(self.error(message, cx).px(px(padding)).py_2())
                                    })
                                    .when_some(self.transcript_error(), |pane, error| {
                                        pane.child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_2()
                                                .px(px(padding))
                                                .py_2()
                                                .child(
                                                    self.error(format!("Transcript: {error}"), cx)
                                                        .flex_1(),
                                                )
                                                .child(controls::button(
                                                    "retry-transcript",
                                                    self.transcript_retry_label(),
                                                    cx,
                                                    |this, _, cx| {
                                                        this.retry_transcript(cx);
                                                    },
                                                )),
                                        )
                                    })
                                    .when(self.unattended_error(), |pane| {
                                        pane.child(self.unattended_feedback(padding, cx))
                                    })
                                    .when(self.choice_error(), |footer| {
                                        footer.child(self.choice_feedback(padding, cx))
                                    }),
                            ),
                    )
                },
            )
            .when(
                status
                    && (self.general_state.saving_settings()
                        || self.saving_preferences()
                        || (notice.is_none()
                            && self.transcript_error().is_none()
                            && !self.unattended_error()
                            && !self.choice_error())),
                |pane| {
                    pane.child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .justify_center()
                            .h(px(41.))
                            .border_t_1()
                            .border_color(Palette::current(cx).border)
                            .child(div().w(px(self.content_width())).child(self.note(
                                if self.general_state.saving_settings() || self.saving_preferences()
                                {
                                    "Saving…"
                                } else {
                                    "All changes saved"
                                },
                                cx,
                            ))),
                    )
                },
            );
        div()
            .size_full()
            .relative()
            .flex()
            .child(measure)
            .when(!compact, |root| root.child(self.navigation(cx)))
            .child(pane)
    }
}

impl Render for Preferences {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.account_visible() {
            self.account.ensure_field(window, cx);
        }
        if self.page == Page::Appearance
            && !self.onboarding
            && self.look.needs_fields(&self.appearance, window)
        {
            self.sync_fields(window, cx);
        }
        if self.page == Page::Scene && !self.onboarding {
            self.ensure_stills(cx);
        }
        self.sync_dialog(window, cx);
        let p = Palette::current(cx);
        let body = if self.onboarding {
            self.first_run(cx)
        } else {
            self.settings_page(cx)
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .bg(if self.onboarding {
                p.panel
            } else {
                crate::appearance::page(cx)
            })
            .when(self.onboarding, |panel| panel.rounded(px(16.)))
            .text_color(p.foreground)
            .text_size(px(p.ui_size))
            .line_height(px(p.ui_size + 6.))
            .font_weight(FontWeight::NORMAL)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && !this.onboarding && this.can_close() {
                    cx.stop_propagation();
                    if this.dismiss_general(window, cx)
                        || this.profile_form.take().is_some()
                        || this.close_models(window, cx)
                    {
                        cx.notify();
                    } else {
                        cx.emit(PreferencesEvent::Close);
                    }
                }
            }))
            .child(div().flex_1().min_h_0().child(body))
    }
}
